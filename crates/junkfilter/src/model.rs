//! A boosted-tree model of junk: a score from signals, read from TOML.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::rule::ConfigError;
use crate::signal::{Signal, Signals, Tier};

/// One node of a tree, laid out so that a split's right child follows its
/// left child. A split sends a document left when its signal is at most
/// `split`. A leaf is its own left child with an infinite split, so a walk
/// that reaches it stays there.
#[derive(Clone, Copy, Debug)]
struct Node {
    split: f64,
    /// The index in the model's signal list of the signal a split tests.
    signal: u32,
    left: u32,
}

/// How many trees one walk advances together, so that their memory loads
/// overlap.
const LANES: usize = 8;

/// Gradient-boosted trees over signals, and the score thresholds at which a
/// document counts as junk, one per source family.
///
/// The score of a document is the logistic function of the model's
/// baseline plus the value of the leaf each tree reaches.
#[derive(Clone, Debug)]
pub struct Model {
    signals: Vec<Signal>,
    nodes: Vec<Node>,
    /// The value of each node that is a leaf, by index in `nodes`.
    values: Vec<f64>,
    /// The index of each node within its tree in the configuration.
    numbers: Vec<u32>,
    /// The index in `nodes` of each tree's root.
    roots: Vec<u32>,
    /// The longest root-to-leaf path of each group of [`LANES`] trees.
    depths: Vec<u32>,
    baseline: f64,
    thresholds: BTreeMap<String, f64>,
    family: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawModel {
    signals: Vec<String>,
    baseline: f64,
    family: String,
    thresholds: BTreeMap<String, f64>,
    trees: Vec<RawTree>,
}

/// A tree as parallel arrays, one entry per node; node 0 is the root and a
/// split's children come after it. `signal` indexes the model's signal
/// list, or is -1 at a leaf.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTree {
    signal: Vec<i64>,
    split: Vec<f64>,
    left: Vec<u32>,
    right: Vec<u32>,
    value: Vec<f64>,
}

impl Model {
    pub(crate) fn from_raw(raw: RawModel) -> Result<Model, ConfigError> {
        let fail = |message: String| ConfigError::new(format!("model: {message}"));
        let signals = raw
            .signals
            .iter()
            .map(|name| {
                Signal::from_name(name).ok_or_else(|| fail(format!("unknown signal `{name}`")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !raw.baseline.is_finite() {
            return Err(fail("the baseline is not a finite number".to_owned()));
        }
        for (family, &threshold) in &raw.thresholds {
            if !(threshold > 0.0 && threshold < 1.0) {
                return Err(fail(format!(
                    "threshold of `{family}` is not between 0 and 1"
                )));
            }
        }
        if !raw.thresholds.contains_key(&raw.family) {
            return Err(fail(format!("family `{}` has no threshold", raw.family)));
        }
        if raw.trees.is_empty() {
            return Err(fail("there is no tree".to_owned()));
        }
        for (index, signal) in signals.iter().enumerate() {
            if signals
                .get(..index)
                .is_some_and(|before| before.contains(signal))
            {
                return Err(fail(format!("signal `{}` is listed twice", signal.name())));
            }
        }
        let mut model = Model {
            signals,
            nodes: Vec::new(),
            values: Vec::new(),
            numbers: Vec::new(),
            roots: Vec::new(),
            depths: Vec::new(),
            baseline: raw.baseline,
            thresholds: raw.thresholds,
            family: raw.family,
        };
        let mut depths = Vec::new();
        for (index, tree) in raw.trees.iter().enumerate() {
            depths.push(
                model
                    .add_tree(tree)
                    .map_err(|message| fail(format!("tree {index}: {message}")))?,
            );
        }
        model.depths = depths
            .chunks(LANES)
            .map(|group| group.iter().copied().max().unwrap_or(0))
            .collect();
        Ok(model)
    }

    /// Adds a tree breadth-first, placing each split's children side by
    /// side, and returns its depth.
    fn add_tree(&mut self, tree: &RawTree) -> Result<u32, String> {
        let len = tree.signal.len();
        if len == 0 {
            return Err("it has no node".to_owned());
        }
        if [
            tree.split.len(),
            tree.left.len(),
            tree.right.len(),
            tree.value.len(),
        ]
        .iter()
        .any(|&other| other != len)
        {
            return Err("its arrays differ in length".to_owned());
        }
        let offset = self.nodes.len();
        let index = |position: usize| {
            u32::try_from(offset + position).map_err(|_| "the model is too large".to_owned())
        };
        // The configuration's number and the depth of each node placed.
        let mut order = vec![(0, 0)];
        let mut placed = vec![false; len];
        let mut deepest = 0;
        let mut position = 0;
        while let Some(&(node, depth)) = order.get(position) {
            deepest = deepest.max(depth);
            let signal = tree.signal.get(node).copied().unwrap_or(-1);
            let split = tree.split.get(node).copied().unwrap_or(f64::NAN);
            let value = tree.value.get(node).copied().unwrap_or(f64::NAN);
            if signal < 0 {
                if !value.is_finite() {
                    return Err(format!("leaf {node} has no finite value"));
                }
                self.nodes.push(Node {
                    split: f64::INFINITY,
                    signal: 0,
                    left: index(position)?,
                });
                self.values.push(value);
            } else {
                let children = [&tree.left, &tree.right]
                    .map(|child| child.get(node).map_or(0, |&child| child as usize));
                for child in children {
                    if child <= node || child >= len {
                        return Err(format!("split {node} has a child out of order"));
                    }
                    match placed.get_mut(child) {
                        Some(placed) if !*placed => *placed = true,
                        _ => return Err(format!("split {node} shares a child")),
                    }
                }
                if split.is_nan() {
                    return Err(format!("split {node} has no threshold"));
                }
                let signal = usize::try_from(signal)
                    .ok()
                    .filter(|&signal| signal < self.signals.len())
                    .and_then(|signal| u32::try_from(signal).ok())
                    .ok_or_else(|| format!("split {node} names no signal"))?;
                self.nodes.push(Node {
                    split,
                    signal,
                    left: index(order.len())?,
                });
                self.values.push(0.0);
                order.extend(children.map(|child| (child, depth + 1)));
            }
            self.numbers
                .push(u32::try_from(node).map_err(|_| "the tree is too large".to_owned())?);
            position += 1;
        }
        self.roots.push(index(0)?);
        Ok(deepest)
    }

    /// The source families the model has thresholds for.
    pub fn families(&self) -> impl Iterator<Item = &str> {
        self.thresholds.keys().map(String::as_str)
    }

    /// The source family whose threshold decides.
    pub fn family(&self) -> &str {
        &self.family
    }

    /// The score at or above which a document is junk.
    pub fn threshold(&self) -> f64 {
        self.thresholds.get(&self.family).copied().unwrap_or(1.0)
    }

    /// The model deciding with the threshold of `family`.
    pub(crate) fn with_family(mut self, family: &str) -> Result<Model, ConfigError> {
        if !self.thresholds.contains_key(family) {
            let known = self.families().collect::<Vec<_>>().join(", ");
            return Err(ConfigError::new(format!(
                "model: no threshold for family `{family}`; it has {known}"
            )));
        }
        family.clone_into(&mut self.family);
        Ok(self)
    }

    /// The signals the model reads, in the order of its configuration.
    pub fn signals(&self) -> &[Signal] {
        &self.signals
    }

    /// The costliest tier among the signals the model reads.
    pub(crate) fn tier(&self) -> Tier {
        self.signals
            .iter()
            .map(|signal| signal.tier())
            .max()
            .unwrap_or(Tier::First)
    }

    /// The lowest and highest score a document with these signals can
    /// have, whatever the signals of tiers above `tier` are.
    pub(crate) fn bounds(&self, signals: &Signals, tier: Tier) -> (f64, f64) {
        let values = self.values_of(signals);
        let mut known = [false; Signal::ALL.len()];
        for (known, &signal) in known.iter_mut().zip(&self.signals) {
            *known = signal.tier() <= tier;
        }
        let (mut low, mut high) = (self.baseline, self.baseline);
        for &root in &self.roots {
            let (tree_low, tree_high) = self.range(root, &values, &known);
            low += tree_low;
            high += tree_high;
        }
        (logistic(low), logistic(high))
    }

    /// The lowest and highest leaf value reachable from node `at`.
    fn range(&self, at: u32, values: &[f64], known: &[bool]) -> (f64, f64) {
        let Some(node) = self.nodes.get(at as usize) else {
            return (0.0, 0.0);
        };
        if node.left == at {
            let value = self.values.get(at as usize).copied().unwrap_or(0.0);
            return (value, value);
        }
        let signal = node.signal as usize;
        if known.get(signal).copied().unwrap_or(false) {
            let value = values.get(signal).copied().unwrap_or(0.0);
            return self.range(node.left + u32::from(value > node.split), values, known);
        }
        let (left_low, left_high) = self.range(node.left, values, known);
        let (right_low, right_high) = self.range(node.left + 1, values, known);
        (left_low.min(right_low), left_high.max(right_high))
    }

    fn values_of(&self, signals: &Signals) -> [f64; Signal::ALL.len()] {
        let mut values = [0.0; Signal::ALL.len()];
        for (value, &signal) in values.iter_mut().zip(&self.signals) {
            *value = signals.get(signal);
        }
        values
    }

    /// The score of a document with these signals. When `leaves` is
    /// given, it receives the index within its tree of the leaf each tree
    /// reaches.
    pub(crate) fn score(&self, signals: &Signals, mut leaves: Option<&mut Vec<u32>>) -> f64 {
        let values = self.values_of(signals);
        let mut sum = self.baseline;
        for (roots, &depth) in self.roots.chunks(LANES).zip(&self.depths) {
            let mut at = [0; LANES];
            for (at, &root) in at.iter_mut().zip(roots) {
                *at = root;
            }
            for _ in 0..depth {
                for at in &mut at {
                    if let Some(node) = self.nodes.get(*at as usize) {
                        let value = values.get(node.signal as usize).copied().unwrap_or(0.0);
                        *at = node.left + u32::from(value > node.split);
                    }
                }
            }
            for &at in at.iter().take(roots.len()) {
                sum += self.values.get(at as usize).copied().unwrap_or(0.0);
                if let (Some(leaves), Some(&number)) =
                    (leaves.as_deref_mut(), self.numbers.get(at as usize))
                {
                    leaves.push(number);
                }
            }
        }
        logistic(sum)
    }
}

fn logistic(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(config: &str) -> Result<Model, ConfigError> {
        #[derive(Deserialize)]
        struct Wrapper {
            model: RawModel,
        }
        let raw: Wrapper =
            toml::from_str(config).map_err(|error| ConfigError::new(error.to_string()))?;
        Model::from_raw(raw.model)
    }

    const MODEL: &str = r#"
        [model]
        signals = ["letters", "dup_50char_share"]
        baseline = -1.0
        family = "web"
        thresholds = { web = 0.5, pdf = 0.9 }

        [[model.trees]]
        signal = [0, -1, -1]
        split = [10.0, 0.0, 0.0]
        left = [1, 0, 0]
        right = [2, 0, 0]
        value = [0.0, 2.0, -1.0]

        [[model.trees]]
        signal = [1, -1, -1]
        split = [0.5, 0.0, 0.0]
        left = [1, 0, 0]
        right = [2, 0, 0]
        value = [0.0, 0.0, 3.0]
    "#;

    fn signals(letters: f64, dup: f64) -> Signals {
        let mut signals = Signals::default();
        signals.set(Signal::letters, letters);
        signals.set(Signal::dup_50char_share, dup);
        signals
    }

    #[test]
    fn scores_by_the_leaves_reached() {
        let model = model(MODEL).unwrap();
        let mut leaves = Vec::new();
        let score = model.score(&signals(4.0, 0.0), Some(&mut leaves));
        assert!((score - 1.0 / (1.0 + (-1.0f64).exp())).abs() < 1e-12);
        assert_eq!(leaves, [1, 1]);
        let score = model.score(&signals(400.0, 0.9), None);
        assert!((score - 1.0 / (1.0 + (-1.0f64).exp())).abs() < 1e-12);
    }

    #[test]
    fn bounds_the_score_by_the_known_tiers() {
        let model = model(MODEL).unwrap();
        // The first tree tests a first-tier signal and the second a
        // second-tier one, whose leaves are worth 0 or 3.
        let (low, high) = model.bounds(&signals(4.0, 0.9), Tier::First);
        assert!((low - logistic(1.0)).abs() < 1e-12);
        assert!((high - logistic(4.0)).abs() < 1e-12);
        let (low, high) = model.bounds(&signals(4.0, 0.9), Tier::Second);
        let score = model.score(&signals(4.0, 0.9), None);
        assert!((low - score).abs() < 1e-12 && (high - score).abs() < 1e-12);
    }

    #[test]
    fn reports_leaves_by_their_number_in_the_configuration() {
        // The root's children are nodes 1 and 4, so the layout reorders
        // the nodes.
        let deep = MODEL.replacen(
            r"signal = [0, -1, -1]
        split = [10.0, 0.0, 0.0]
        left = [1, 0, 0]
        right = [2, 0, 0]
        value = [0.0, 2.0, -1.0]",
            r"signal = [0, 1, -1, -1, -1]
        split = [10.0, 0.5, 0.0, 0.0, 0.0]
        left = [1, 2, 0, 0, 0]
        right = [4, 3, 0, 0, 0]
        value = [0.0, 0.0, 2.0, 5.0, -1.0]",
            1,
        );
        let model = model(&deep).unwrap();
        for (letters, dup, leaf) in [(4.0, 0.0, 2), (4.0, 0.9, 3), (400.0, 0.0, 4)] {
            let mut leaves = Vec::new();
            model.score(&signals(letters, dup), Some(&mut leaves));
            assert_eq!(leaves.first(), Some(&leaf));
        }
    }

    #[test]
    fn switches_family() {
        let model = model(MODEL).unwrap();
        assert!((model.threshold() - 0.5).abs() < f64::EPSILON);
        let pdf = model.clone().with_family("pdf").unwrap();
        assert!((pdf.threshold() - 0.9).abs() < f64::EPSILON);
        assert!(
            model
                .with_family("news")
                .unwrap_err()
                .to_string()
                .contains("it has pdf, web")
        );
    }

    #[test]
    fn reports_bad_models() {
        let error =
            |from: &str, to: &str| model(&MODEL.replacen(from, to, 1)).unwrap_err().to_string();
        assert!(error("\"letters\"", "\"lettres\"").contains("unknown signal `lettres`"));
        assert!(error("web = 0.5", "web = 1.5").contains("between 0 and 1"));
        assert!(error("family = \"web\"", "family = \"news\"").contains("no threshold"));
        assert!(error("left = [1, 0, 0]", "left = [0, 0, 0]").contains("out of order"));
        assert!(error("signal = [0, -1, -1]", "signal = [5, -1, -1]").contains("names no signal"));
        assert!(error("right = [2, 0, 0]", "right = [1, 0, 0]").contains("shares a child"));
        assert!(
            error("\"dup_50char_share\"]", "\"letters\"]").contains("`letters` is listed twice")
        );
        assert!(
            error("value = [0.0, 2.0, -1.0]", "value = [0.0, 2.0]").contains("differ in length")
        );
    }
}
