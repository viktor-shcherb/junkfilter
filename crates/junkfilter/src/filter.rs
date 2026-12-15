//! The filter: rules evaluated on measured signals.

use crate::measure::{Meter, Workspace};
use crate::rule::{ConfigError, Rule, parse_rules};
use crate::signal::{Signals, Tier};

/// A junk filter: a rule set and the means to measure documents.
///
/// A document is junk when any rule fires. Filters are immutable and can
/// be shared between threads; each thread brings its own [`Workspace`].
pub struct Filter {
    meter: Meter,
    rules: Vec<Rule>,
    /// Whether any rule needs the second tier.
    second_tier: bool,
}

impl Filter {
    /// A filter with the enabled rules of a TOML rule set.
    ///
    /// # Errors
    ///
    /// When the TOML is invalid, a rule names an unknown signal or
    /// operator, a threshold is not a finite number, a rule has no
    /// condition, or two rules share a name.
    pub fn new(config: &str) -> Result<Filter, ConfigError> {
        let mut rules = parse_rules(config)?;
        // First-tier rules come first, so that `check` can stop before the
        // second tier runs.
        rules.sort_by_key(Rule::tier);
        let second_tier = rules.iter().any(|rule| rule.tier() == Tier::Second);
        Ok(Filter {
            meter: Meter::new(),
            rules,
            second_tier,
        })
    }

    /// The enabled rules, in evaluation order.
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// Whether `text` is junk. Stops at the first rule that fires, and
    /// measures the second tier only when no first-tier rule fires.
    pub fn check(&self, text: &str, workspace: &mut Workspace) -> bool {
        let mut signals = Signals::default();
        self.meter.first_tier(text, workspace, &mut signals);
        let mut second_done = false;
        for rule in &self.rules {
            if rule.tier() == Tier::Second && !second_done {
                Meter::second_tier(text, workspace, &mut signals);
                second_done = true;
            }
            if rule.fires(&signals) {
                return true;
            }
        }
        false
    }

    /// The indexes, in [`Filter::rules`], of every rule that fires for
    /// `text`, in order. Measures every tier a rule needs.
    pub fn explain(&self, text: &str, workspace: &mut Workspace) -> Vec<usize> {
        let mut signals = Signals::default();
        self.meter.first_tier(text, workspace, &mut signals);
        if self.second_tier {
            Meter::second_tier(text, workspace, &mut signals);
        }
        self.rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.fires(&signals))
            .map(|(index, _)| index)
            .collect()
    }
}

/// Measures every signal of documents, for tuning and analysis.
pub struct Measurer {
    meter: Meter,
}

impl Default for Measurer {
    fn default() -> Measurer {
        Measurer::new()
    }
}

impl Measurer {
    /// A measurer.
    pub fn new() -> Measurer {
        Measurer {
            meter: Meter::new(),
        }
    }

    /// Every signal of `text`, both tiers.
    pub fn measure(&self, text: &str, workspace: &mut Workspace) -> Signals {
        let mut signals = Signals::default();
        self.meter.first_tier(text, workspace, &mut signals);
        Meter::second_tier(text, workspace, &mut signals);
        signals
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Signal;

    const RULES: &str = r#"
        [[rules]]
        name = "tiny"
        when = ["words < 3"]

        [[rules]]
        name = "repeated"
        when = ["dup_50char_share > 0.8"]

        [[rules]]
        name = "index"
        when = ["phrase_index_of >= 1", "short_line_share > 0.0"]
    "#;

    fn filter() -> Filter {
        Filter::new(RULES).unwrap()
    }

    fn names(filter: &Filter, fired: &[usize]) -> Vec<String> {
        fired
            .iter()
            .filter_map(|&i| filter.rules().get(i))
            .map(|rule| rule.name.clone())
            .collect()
    }

    #[test]
    fn keeps_ordinary_prose() {
        let filter = filter();
        let mut workspace = Workspace::new();
        let text = "The committee met on Tuesday to review the budget.\nIt approved two of the three proposals.";
        assert!(!filter.check(text, &mut workspace));
        assert_eq!(filter.explain(text, &mut workspace), Vec::<usize>::new());
    }

    #[test]
    fn explain_reports_every_firing_rule() {
        let filter = filter();
        let mut workspace = Workspace::new();
        let text = "Index of /pub\n../\na.txt\nb.txt";
        assert!(filter.check(text, &mut workspace));
        assert_eq!(
            names(&filter, &filter.explain(text, &mut workspace)),
            vec!["index"]
        );
        let repeated = "buy cheap shoes online now ".repeat(20);
        assert_eq!(
            names(&filter, &filter.explain(&repeated, &mut workspace)),
            vec!["repeated"]
        );
        assert_eq!(
            names(&filter, &filter.explain("hello", &mut workspace)),
            vec!["tiny"]
        );
    }

    #[test]
    fn first_tier_rules_come_first() {
        let filter = filter();
        let tiers: Vec<Tier> = filter.rules().iter().map(Rule::tier).collect();
        assert!(tiers.is_sorted());
    }

    #[test]
    fn measures_basic_signals() {
        let measurer = Measurer::new();
        let mut workspace = Workspace::new();
        let signals = measurer.measure("Hello world.\n\nHello world.\n| a | b |", &mut workspace);
        // `|` marks are words too: Hello, world., Hello, world., |, a, |, b, |.
        assert!((signals.get(Signal::words) - 9.0).abs() < 1e-9);
        assert!((signals.get(Signal::lines) - 4.0).abs() < 1e-9);
        assert!((signals.get(Signal::nonblank_lines) - 3.0).abs() < 1e-9);
        assert!((signals.get(Signal::pipe_line_share) - 1.0 / 3.0).abs() < 1e-9);
        assert!((signals.get(Signal::terminal_punct_line_share) - 2.0 / 3.0).abs() < 1e-9);
        assert!((signals.get(Signal::distinct_line_ratio) - 2.0 / 3.0).abs() < 1e-9);
        assert!((signals.get(Signal::chars) - 36.0).abs() < 1e-9);
        // "Hello world." repeats once: 12 of the 33 nonblank-line characters.
        assert!((signals.get(Signal::dup_line_char_share) - 12.0 / 33.0).abs() < 1e-9);
        assert!((signals.get(Signal::top_line_char_share) - 24.0 / 33.0).abs() < 1e-9);
    }

    #[test]
    fn a_workspace_serves_many_documents() {
        let measurer = Measurer::new();
        let mut workspace = Workspace::new();
        let first = measurer.measure("one two three", &mut workspace);
        measurer.measure(
            "a much longer document with other words in it",
            &mut workspace,
        );
        assert_eq!(measurer.measure("one two three", &mut workspace), first);
    }

    #[test]
    fn default_rules_remove_domain_lists_and_keep_prose() {
        let filter = Filter::new(crate::DEFAULT_RULES).unwrap();
        let mut workspace = Workspace::new();
        let domains = (0..200)
            .map(|i| format!("WWW.{}{}AB.COM", i * 37 % 1000, ["X", "QQ", "ZY"][i % 3]))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(filter.check(&domains, &mut workspace));
        let prose = "The committee met on Tuesday to review the budget for the coming year. \
            After a long discussion it approved two proposals, one for the library and one for \
            the school, and asked the treasurer to report on both in the spring.\n\n\
            Members also heard from residents about the new bus timetable, which many said \
            had made their journeys to work longer since it began in March.";
        assert_eq!(filter.explain(prose, &mut workspace), Vec::<usize>::new());
    }
}
