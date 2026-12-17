//! A boosted-tree model of junk: a score from signals, read from TOML.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::rule::ConfigError;
use crate::signal::Signal;

/// One node of a tree. A split sends a document left when its signal is at
/// most `split`; a leaf adds `value` to the score.
#[derive(Clone, Copy, Debug)]
struct Node {
    /// The signal a split tests, or `None` at a leaf.
    signal: Option<Signal>,
    split: f64,
    left: u32,
    right: u32,
    value: f64,
}

/// Gradient-boosted trees over signals, and the score thresholds at which a
/// document counts as junk, one per source family.
///
/// The score of a document is the logistic function of the model's
/// baseline plus the value of the leaf each tree reaches.
#[derive(Clone, Debug)]
pub struct Model {
    nodes: Vec<Node>,
    /// The index in `nodes` of each tree's root.
    roots: Vec<u32>,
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
        let mut nodes = Vec::new();
        let mut roots = Vec::new();
        for (index, tree) in raw.trees.iter().enumerate() {
            let fail = |message: &str| fail(format!("tree {index}: {message}"));
            let len = tree.signal.len();
            if len == 0 {
                return Err(fail("it has no node"));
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
                return Err(fail("its arrays differ in length"));
            }
            let offset = u32::try_from(nodes.len()).map_err(|_| fail("the model is too large"))?;
            roots.push(offset);
            for (node, ((((&signal, &split), &left), &right), &value)) in tree
                .signal
                .iter()
                .zip(&tree.split)
                .zip(&tree.left)
                .zip(&tree.right)
                .zip(&tree.value)
                .enumerate()
            {
                let signal = if signal < 0 {
                    if !value.is_finite() {
                        return Err(fail(&format!("leaf {node} has no finite value")));
                    }
                    None
                } else {
                    let child = |child: u32| (child as usize) > node && (child as usize) < len;
                    if !(child(left) && child(right)) {
                        return Err(fail(&format!("split {node} has a child out of order")));
                    }
                    if split.is_nan() {
                        return Err(fail(&format!("split {node} has no threshold")));
                    }
                    let signal = usize::try_from(signal)
                        .ok()
                        .and_then(|signal| signals.get(signal))
                        .ok_or_else(|| fail(&format!("split {node} names no signal")))?;
                    Some(*signal)
                };
                nodes.push(Node {
                    signal,
                    split,
                    left: offset + left,
                    right: offset + right,
                    value,
                });
            }
        }
        Ok(Model {
            nodes,
            roots,
            baseline: raw.baseline,
            thresholds: raw.thresholds,
            family: raw.family,
        })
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

    /// The score of a document whose signals `value` gives. When `leaves`
    /// is given, it receives the index within its tree of the leaf each
    /// tree reaches.
    pub(crate) fn score(
        &self,
        mut value: impl FnMut(Signal) -> f64,
        mut leaves: Option<&mut Vec<u32>>,
    ) -> f64 {
        let mut sum = self.baseline;
        for &root in &self.roots {
            let mut index = root;
            while let Some(node) = self.nodes.get(index as usize) {
                let Some(signal) = node.signal else {
                    sum += node.value;
                    if let Some(leaves) = leaves.as_deref_mut() {
                        leaves.push(index - root);
                    }
                    break;
                };
                index = if value(signal) <= node.split {
                    node.left
                } else {
                    node.right
                };
            }
        }
        1.0 / (1.0 + (-sum).exp())
    }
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

    #[test]
    fn scores_by_the_leaves_reached() {
        let model = model(MODEL).unwrap();
        let short = |signal| if signal == Signal::letters { 4.0 } else { 0.0 };
        let mut leaves = Vec::new();
        let score = model.score(short, Some(&mut leaves));
        assert!((score - 1.0 / (1.0 + (-1.0f64).exp())).abs() < 1e-12);
        assert_eq!(leaves, [1, 1]);
        let repeated = |signal| {
            if signal == Signal::letters {
                400.0
            } else {
                0.9
            }
        };
        assert!((model.score(repeated, None) - 1.0 / (1.0 + (-1.0f64).exp())).abs() < 1e-12);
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
        assert!(
            error("value = [0.0, 2.0, -1.0]", "value = [0.0, 2.0]").contains("differ in length")
        );
    }
}
