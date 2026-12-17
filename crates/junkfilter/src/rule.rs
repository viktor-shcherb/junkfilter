//! Rules: named conjunctions of conditions on signals, read from TOML.

use std::fmt;

use serde::Deserialize;

use crate::model::{Model, RawModel};
use crate::signal::{Signal, Signals, Tier};

/// A comparison of a signal with a threshold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Condition {
    /// The signal compared.
    pub signal: Signal,
    /// The comparison.
    pub op: Op,
    /// The threshold: the knob a tuner sets.
    pub threshold: f64,
}

/// A comparison operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// Less than.
    Lt,
    /// Less than or equal.
    Le,
    /// Greater than.
    Gt,
    /// Greater than or equal.
    Ge,
}

impl Condition {
    /// Whether the condition holds for `signals`.
    pub fn holds(&self, signals: &Signals) -> bool {
        let value = signals.get(self.signal);
        match self.op {
            Op::Lt => value < self.threshold,
            Op::Le => value <= self.threshold,
            Op::Gt => value > self.threshold,
            Op::Ge => value >= self.threshold,
        }
    }

    fn parse(text: &str) -> Result<Condition, String> {
        let mut parts = text.split_whitespace();
        let (Some(name), Some(op), Some(threshold), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(format!("condition `{text}` is not `signal op number`"));
        };
        let signal = Signal::from_name(name).ok_or_else(|| format!("unknown signal `{name}`"))?;
        let op = match op {
            "<" => Op::Lt,
            "<=" => Op::Le,
            ">" => Op::Gt,
            ">=" => Op::Ge,
            _ => return Err(format!("unknown operator `{op}`; use <, <=, > or >=")),
        };
        let threshold = threshold
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| format!("threshold `{threshold}` is not a finite number"))?;
        Ok(Condition {
            signal,
            op,
            threshold,
        })
    }
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let op = match self.op {
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Gt => ">",
            Op::Ge => ">=",
        };
        write!(f, "{} {op} {}", self.signal.name(), self.threshold)
    }
}

/// A rule: it fires when all its conditions hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// The rule's name, unique in its rule set.
    pub name: String,
    /// The conditions, all of which must hold.
    pub conditions: Vec<Condition>,
}

impl Rule {
    /// Whether the rule fires for `signals`.
    pub fn fires(&self, signals: &Signals) -> bool {
        self.conditions
            .iter()
            .all(|condition| condition.holds(signals))
    }

    /// The highest tier among the rule's signals.
    pub fn tier(&self) -> Tier {
        self.conditions
            .iter()
            .map(|condition| condition.signal.tier())
            .max()
            .unwrap_or(Tier::First)
    }
}

/// An invalid rule set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError {
    message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigError {}

impl ConfigError {
    pub(crate) fn new(message: String) -> ConfigError {
        ConfigError { message }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(default)]
    rules: Vec<RawRule>,
    model: Option<RawModel>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    name: String,
    when: Vec<String>,
    #[serde(default = "enabled")]
    enabled: bool,
}

fn enabled() -> bool {
    true
}

/// Reads the enabled rules of a TOML rule set.
/// The enabled rules and the model of a TOML configuration.
pub(crate) fn parse_config(config: &str) -> Result<(Vec<Rule>, Option<Model>), ConfigError> {
    let raw: RawConfig = toml::from_str(config).map_err(|error| ConfigError {
        message: error.to_string(),
    })?;
    let model = raw.model.map(Model::from_raw).transpose()?;
    let rules = rules_of(raw.rules)?;
    if model.is_some() && rules.iter().any(|rule| rule.name == "model") {
        return Err(ConfigError::new(
            "rule `model`: the name is reserved for the model".to_owned(),
        ));
    }
    Ok((rules, model))
}

fn rules_of(raw: Vec<RawRule>) -> Result<Vec<Rule>, ConfigError> {
    let mut rules: Vec<Rule> = Vec::new();
    for rule in raw {
        let fail = |message: String| ConfigError {
            message: format!("rule `{}`: {message}", rule.name),
        };
        if rules.iter().any(|seen| seen.name == rule.name) {
            return Err(fail("the name is used twice".to_owned()));
        }
        if rule.when.is_empty() {
            return Err(fail("`when` lists no condition".to_owned()));
        }
        let conditions = rule
            .when
            .iter()
            .map(|text| Condition::parse(text))
            .collect::<Result<Vec<_>, _>>()
            .map_err(fail)?;
        if rule.enabled {
            rules.push(Rule {
                name: rule.name,
                conditions,
            });
        }
    }
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_rules(config: &str) -> Result<Vec<Rule>, ConfigError> {
        parse_config(config).map(|(rules, _)| rules)
    }

    #[test]
    fn parses_rules_and_skips_disabled_ones() {
        let rules = parse_rules(
            r#"
            [[rules]]
            name = "tiny"
            when = ["words < 5", "phrase_index_of >= 1"]

            [[rules]]
            name = "off"
            when = ["chars > 0"]
            enabled = false
            "#,
        );
        let rules = rules.unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].conditions.len(), 2);
    }

    #[test]
    fn reports_bad_rules() {
        let error = |config: &str| parse_rules(config).unwrap_err().to_string();
        assert!(
            error("[[rules]]\nname = \"a\"\nwhen = [\"wordz < 5\"]")
                .contains("unknown signal `wordz`")
        );
        assert!(
            error("[[rules]]\nname = \"a\"\nwhen = [\"words == 5\"]").contains("unknown operator")
        );
        assert!(
            error("[[rules]]\nname = \"a\"\nwhen = [\"words < five\"]")
                .contains("not a finite number")
        );
        assert!(error("[[rules]]\nname = \"a\"\nwhen = []").contains("no condition"));
        assert!(error("[[rules]]\nname = \"a\"\nwhen = [\"words < 1\"]\n[[rules]]\nname = \"a\"\nwhen = [\"words < 1\"]").contains("twice"));
    }
}
