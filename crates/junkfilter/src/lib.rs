//! junkfilter removes junk documents from text extracted from web pages.
//!
//! Junk is a document with nothing worth keeping in any context: an empty
//! page, a directory listing, a login form full of tokens, a page that only
//! names something. junkfilter aims at high precision: a rule removes a
//! document only when it is almost certainly junk, and low-quality but real
//! text is kept.
//!
//! A [`Filter`] measures a document once, as a set of named [`Signal`]s,
//! and evaluates rules on them. A rule is a conjunction of conditions
//! such as `words < 5`; a document is junk when any rule fires. Rules come
//! from a TOML rule set, so their thresholds can be tuned for a target
//! precision without code changes:
//!
//! ```
//! use junkfilter::{Filter, Workspace};
//!
//! let filter = Filter::new(r#"
//!     [[rules]]
//!     name = "file-index"
//!     when = ["phrase_index_of >= 1"]
//! "#)?;
//! let mut workspace = Workspace::new();
//! assert!(filter.check("Index of /pub\n../\ndata.csv", &mut workspace));
//! assert!(!filter.check("The survey ran from May to July.", &mut workspace));
//! # Ok::<(), junkfilter::ConfigError>(())
//! ```
//!
//! [`Filter::check`] stops at the first rule that fires.
//! [`Filter::explain`] evaluates every rule and reports all that fire,
//! for tuning and for understanding a decision. [`Measurer`] returns every
//! signal of a document.

mod boilerplate;
mod filter;
mod measure;
mod model;
mod phrase;
mod rule;
mod sentence_terminal;
mod signal;

pub use filter::{Explanation, Filter, Measurer};

/// The default rule set, in the TOML format of [`Filter::new`]. Its
/// thresholds were tuned on judge-labelled web text in many languages for
/// high precision.
pub const DEFAULT_RULES: &str = include_str!("../data/rules.toml");
pub use measure::Workspace;
pub use model::Model;
pub use rule::{Condition, ConfigError, Op, Rule};
pub use signal::{Signal, Signals, Tier};

/// The version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
