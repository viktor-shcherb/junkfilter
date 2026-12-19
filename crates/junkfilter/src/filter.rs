//! The filter: rules and a model evaluated on measured signals.

use crate::measure::{Meter, Workspace};
use crate::model::Model;
use crate::rule::{ConfigError, Rule, check_site_share, parse_config};
use crate::signal::{Signal, Signals, Tier};

/// A junk filter: rules, a model, and the means to measure documents.
///
/// A document is junk when any rule fires or the model's score reaches the
/// threshold of the filter's source family. Filters are immutable and can
/// be shared between threads; each thread brings its own [`Workspace`].
pub struct Filter {
    meter: Meter,
    rules: Vec<Rule>,
    model: Option<Model>,
}

/// Why a filter decided as it did for one document.
#[derive(Clone, Debug, PartialEq)]
pub struct Explanation {
    /// The indexes, in [`Filter::rules`], of every rule that fires.
    pub rules: Vec<usize>,
    /// The model's score, when the filter has a model.
    pub score: Option<f64>,
    /// The index within its tree of the leaf each tree of the model reaches.
    pub leaves: Vec<u32>,
    /// Whether the document is junk.
    pub junk: bool,
}

/// The signals of one document, measuring the second tier on first use.
struct Lazy<'a> {
    text: &'a str,
    workspace: &'a mut Workspace,
    signals: Signals,
    second_done: bool,
}

impl Lazy<'_> {
    fn ensure(&mut self, tier: Tier) -> &Signals {
        if tier == Tier::Second && !self.second_done {
            Meter::second_tier(self.text, self.workspace, &mut self.signals);
            self.second_done = true;
        }
        &self.signals
    }
}

impl Filter {
    /// A filter with the enabled rules and the model of a TOML
    /// configuration, deciding with the model's default family.
    ///
    /// # Errors
    ///
    /// When the TOML is invalid, a rule names an unknown signal or
    /// operator, a threshold is not a finite number, a rule has no
    /// condition, two rules share a name, or the model is malformed.
    pub fn new(config: &str) -> Result<Filter, ConfigError> {
        let config = parse_config(config)?;
        let (mut rules, model) = (config.rules, config.model);
        // First-tier rules come first, so that `check` can stop before the
        // second tier runs.
        rules.sort_by_key(Rule::tier);
        let read = rules
            .iter()
            .flat_map(|rule| rule.conditions.iter().map(|condition| condition.signal))
            .chain(
                model
                    .iter()
                    .flat_map(|model| model.signals().iter().copied()),
            );
        Ok(Filter {
            meter: Meter::new(read, config.min_site_share),
            rules,
            model,
        })
    }

    /// The filter deciding with the model's threshold for `family`.
    ///
    /// # Errors
    ///
    /// When the filter has no model or the model has no threshold for
    /// `family`.
    pub fn with_family(mut self, family: &str) -> Result<Filter, ConfigError> {
        let model = self
            .model
            .take()
            .ok_or_else(|| ConfigError::new("the filter has no model".to_owned()))?;
        self.model = Some(model.with_family(family)?);
        Ok(self)
    }

    /// The enabled rules, in evaluation order.
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// The model, if the configuration has one.
    pub fn model(&self) -> Option<&Model> {
        self.model.as_ref()
    }

    /// Whether `text` is junk. Evaluates first-tier rules, then the model,
    /// then second-tier rules, stopping at the first that fires; measures
    /// the second tier only when the model or a rule needs it.
    pub fn check(&self, text: &str, workspace: &mut Workspace) -> bool {
        let mut lazy = self.lazy(text, workspace);
        let (first, second) = self.rules.split_at(
            self.rules
                .partition_point(|rule| rule.tier() == Tier::First),
        );
        if first.iter().any(|rule| rule.fires(&lazy.signals)) {
            return true;
        }
        if let Some(model) = &self.model
            && model_fires(model, &mut lazy)
        {
            return true;
        }
        second
            .iter()
            .any(|rule| rule.fires(lazy.ensure(Tier::Second)))
    }

    /// Every rule that fires for `text`, the model's score and the leaves
    /// it reached. Measures every tier a rule or the model needs.
    pub fn explain(&self, text: &str, workspace: &mut Workspace) -> Explanation {
        let mut lazy = self.lazy(text, workspace);
        let mut leaves = Vec::new();
        let score = self
            .model
            .as_ref()
            .map(|model| model.score(lazy.ensure(model.tier()), Some(&mut leaves)));
        let tier = self
            .rules
            .iter()
            .map(Rule::tier)
            .max()
            .unwrap_or(Tier::First);
        let signals = lazy.ensure(tier);
        let rules: Vec<usize> = self
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.fires(signals))
            .map(|(index, _)| index)
            .collect();
        let model_fires = match (&self.model, score) {
            (Some(model), Some(score)) => score >= model.threshold(),
            _ => false,
        };
        Explanation {
            junk: model_fires || !rules.is_empty(),
            rules,
            score,
            leaves,
        }
    }

    fn lazy<'a>(&self, text: &'a str, workspace: &'a mut Workspace) -> Lazy<'a> {
        let mut signals = Signals::default();
        self.meter.first_tier(text, workspace, &mut signals);
        Lazy {
            text,
            workspace,
            signals,
            second_done: false,
        }
    }
}

/// Whether the model's score reaches its threshold. Bounds on the score from
/// the first tier settle most documents, so the second tier is measured
/// only for those near the threshold.
fn model_fires(model: &Model, lazy: &mut Lazy) -> bool {
    let threshold = model.threshold();
    if model.tier() == Tier::Second && !lazy.second_done {
        let (low, high) = model.bounds(&lazy.signals, Tier::First);
        if high < threshold {
            return false;
        }
        if low >= threshold {
            return true;
        }
    }
    model.score(lazy.ensure(model.tier()), None) >= threshold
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
    /// A measurer that counts every line of the boilerplate table.
    pub fn new() -> Measurer {
        Measurer {
            meter: Meter::new(Signal::ALL.iter().copied(), 0.0),
        }
    }

    /// A measurer that counts as boilerplate the table lines found on at
    /// least `min_site_share` of the sites of the sample the table was
    /// mined from, as the `[boilerplate]` setting of a configuration does.
    ///
    /// # Errors
    ///
    /// When `min_site_share` is not a number from 0 to 1.
    pub fn with_min_site_share(min_site_share: f64) -> Result<Measurer, ConfigError> {
        Ok(Measurer {
            meter: Meter::new(
                Signal::ALL.iter().copied(),
                check_site_share(min_site_share)?,
            ),
        })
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
        assert_eq!(
            filter.explain(text, &mut workspace).rules,
            Vec::<usize>::new()
        );
    }

    #[test]
    fn explain_reports_every_firing_rule() {
        let filter = filter();
        let mut workspace = Workspace::new();
        let text = "Index of /pub\n../\na.txt\nb.txt";
        assert!(filter.check(text, &mut workspace));
        assert_eq!(
            names(&filter, &filter.explain(text, &mut workspace).rules),
            vec!["index"]
        );
        let repeated = "buy cheap shoes online now ".repeat(20);
        assert_eq!(
            names(&filter, &filter.explain(&repeated, &mut workspace).rules),
            vec!["repeated"]
        );
        assert_eq!(
            names(&filter, &filter.explain("hello", &mut workspace).rules),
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

    const MODEL: &str = r#"
        [model]
        signals = ["letters", "dup_50char_share"]
        baseline = -2.0
        family = "web"
        thresholds = { web = 0.5, pdf = 0.95 }

        [[model.trees]]
        signal = [1, -1, -1]
        split = [0.5, 0.0, 0.0]
        left = [1, 0, 0]
        right = [2, 0, 0]
        value = [0.0, 0.0, 3.0]
    "#;

    #[test]
    fn the_model_decides_by_its_family_threshold() {
        let filter = Filter::new(MODEL).unwrap();
        let mut workspace = Workspace::new();
        let repeated = "buy cheap shoes online now ".repeat(20);
        let explanation = filter.explain(&repeated, &mut workspace);
        assert!(explanation.junk && explanation.rules.is_empty());
        assert_eq!(explanation.leaves, [2]);
        assert!((explanation.score.unwrap() - 1.0 / (1.0 + (-1.0f64).exp())).abs() < 1e-12);
        assert!(filter.check(&repeated, &mut workspace));
        let pdf = Filter::new(MODEL).unwrap().with_family("pdf").unwrap();
        assert!(!pdf.check(&repeated, &mut workspace));
        assert!(!pdf.explain(&repeated, &mut workspace).junk);
        assert!(Filter::new(RULES).unwrap().with_family("pdf").is_err());
    }

    #[test]
    fn check_agrees_with_explain_on_rules_and_model() {
        let filter = Filter::new(&format!("{RULES}\n{MODEL}")).unwrap();
        let mut workspace = Workspace::new();
        for text in [
            "",
            "hello",
            "Index of /pub\n../\na.txt\nb.txt",
            "The committee met on Tuesday to review the budget.\nIt approved two of the three proposals.",
            &"buy cheap shoes online now ".repeat(20),
        ] {
            let explanation = filter.explain(text, &mut workspace);
            assert_eq!(
                filter.check(text, &mut workspace),
                explanation.junk,
                "{text}"
            );
            assert_eq!(explanation.leaves.len(), 1);
        }
    }

    #[test]
    fn every_signal_is_finite() {
        let measurer = Measurer::new();
        let mut workspace = Workspace::new();
        for text in [
            "",
            " ",
            "\n\n",
            "a",
            "\u{0}",
            "😀😀",
            "http://x.y",
            "----\n----",
            "\u{FFFD}",
        ] {
            let signals = measurer.measure(text, &mut workspace);
            for &signal in Signal::ALL {
                assert!(
                    signals.get(signal).is_finite(),
                    "{} of {text:?}",
                    signal.name()
                );
            }
        }
    }

    #[test]
    fn scores_from_the_signals_it_reads_as_from_every_signal() {
        let filter = Filter::new(crate::DEFAULT_CONFIG).unwrap();
        let model = filter.model().unwrap();
        let measurer = Measurer::new();
        let mut workspace = Workspace::new();
        for text in [
            "Skip to content\nHome\nAbout\nContact\nLeave a reply",
            "Index of /pub\n../\ndata.csv 2024-01-01 12:00",
            "The committee met on Tuesday to review the budget.",
        ] {
            let all = measurer.measure(text, &mut workspace);
            assert_eq!(
                filter.explain(text, &mut workspace).score,
                Some(model.score(&all, None)),
                "{text:?}"
            );
        }
    }

    #[test]
    fn default_config_removes_domain_lists_and_keeps_prose() {
        let filter = Filter::new(crate::DEFAULT_CONFIG).unwrap();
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
        assert!(!filter.explain(prose, &mut workspace).junk);
    }
}
