//! junkfilter removes junk documents from text extracted from web pages.
//!
//! Junk is a document with nothing worth keeping in any context: an empty
//! page, a directory listing, a login form full of tokens, a page that only
//! names something. junkfilter aims at high precision: a rule removes a
//! document only when it is almost certainly junk, and low-quality but real
//! text is kept.
//!
//! A [`Filter`] measures a document once, as a set of named [`Signal`]s,
//! and evaluates rules and a model on them. A rule is a conjunction of
//! conditions such as `words < 5`; a model is a set of boosted trees whose
//! score is compared with the threshold of a source family. A document is
//! junk when any rule fires or the score reaches the threshold. Both come
//! from a TOML configuration, [`DEFAULT_CONFIG`] by default:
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
//! [`Filter::check`] stops as soon as the document is junk.
//! [`Filter::explain`] reports every rule that fires, the model's score and
//! the leaves it reached, for tuning and for understanding a decision. [`Measurer`] returns every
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

/// The default configuration, in the TOML format of [`Filter::new`]: a
/// model trained on judge-labelled web, PDF and math text in many
/// languages, with thresholds for high precision per source family
/// (`web`, `pdf`, `math`).
pub const DEFAULT_CONFIG: &str = include_str!("../data/default.toml");
pub use measure::Workspace;
pub use model::Model;
pub use rule::{Condition, ConfigError, Op, Rule};
pub use signal::{Signal, Signals, Tier};

/// The version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
