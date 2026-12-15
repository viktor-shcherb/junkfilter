//! junkfilter removes junk documents from text extracted from web pages.
//!
//! Junk is a document with nothing worth keeping in any context: an empty
//! page, a directory listing, a login form full of tokens, a page that only
//! names something. junkfilter aims at high precision: a rule removes a
//! document only when it is almost certainly junk, and low-quality but real
//! text is kept.

/// The version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
