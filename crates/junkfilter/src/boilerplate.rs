//! Boilerplate lines: interface text that recurs on many unrelated sites,
//! such as `skip to content`, `leave a reply` or `お問い合わせ`.
//!
//! The table in `data/boilerplate.txt` holds normalised lines found on at
//! least 10 distinct sites of a multilingual web sample. A line is
//! normalised by lower-casing it, writing every run of decimal digits as
//! `0`, collapsing whitespace to single spaces and trimming.

use std::hash::Hasher;

use rustc_hash::{FxHashSet, FxHasher};
use unicode_general_category::{GeneralCategory, get_general_category};

const TABLE: &str = include_str!("../data/boilerplate.txt");

/// The set of boilerplate lines, by the hash of their normalised form.
pub(crate) struct Boilerplate {
    hashes: FxHashSet<u64>,
}

impl Boilerplate {
    pub(crate) fn new() -> Boilerplate {
        Boilerplate {
            hashes: TABLE
                .lines()
                .filter(|line| !line.is_empty())
                .map(|line| {
                    let mut hash = LineHash::default();
                    line.chars().for_each(|ch| hash.push(ch));
                    hash.finish()
                })
                .collect(),
        }
    }

    /// Whether the line with this [`LineHash`] is boilerplate.
    pub(crate) fn contains(&self, hash: u64) -> bool {
        self.hashes.contains(&hash)
    }
}

/// The hash of a line's normalised form, built one character at a time
/// while the line is read, without writing the normalised line out.
#[derive(Default)]
pub(crate) struct LineHash {
    hasher: FxHasher,
    /// Whether a character other than whitespace has been seen.
    started: bool,
    /// Whether whitespace is waiting to be written as one space.
    space: bool,
    /// Whether the last character written was a digit run's `0`.
    digit: bool,
}

impl LineHash {
    pub(crate) fn push(&mut self, ch: char) {
        if ch.is_whitespace() {
            self.space = self.started;
            self.digit = false;
            return;
        }
        if self.space {
            self.hasher.write_u32(u32::from(' '));
            self.space = false;
        }
        self.started = true;
        let is_digit = ch.is_ascii_digit()
            || (!ch.is_ascii() && get_general_category(ch) == GeneralCategory::DecimalNumber);
        if is_digit {
            if !self.digit {
                self.hasher.write_u32(u32::from('0'));
            }
        } else if ch.is_ascii() {
            self.hasher.write_u32(u32::from(ch.to_ascii_lowercase()));
        } else {
            for lower in ch.to_lowercase() {
                self.hasher.write_u32(u32::from(lower));
            }
        }
        self.digit = is_digit;
    }

    pub(crate) fn finish(&self) -> u64 {
        self.hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(line: &str) -> u64 {
        let mut hash = LineHash::default();
        line.chars().for_each(|ch| hash.push(ch));
        hash.finish()
    }

    #[test]
    fn normalises_case_digits_and_spaces() {
        assert_eq!(
            hash("  Posted   on May 12, 2019 "),
            hash("posted on may 0, 0")
        );
        assert_eq!(
            hash("更新日：２０２３年４月１日"),
            hash("更新日：0年0月0日")
        );
        assert_ne!(hash("posted on may"), hash("posted onmay"));
    }

    #[test]
    fn finds_boilerplate_in_several_scripts() {
        let table = Boilerplate::new();
        for line in [
            "Skip to content",
            "Leave a Reply",
            "お問い合わせ",
            "로그인",
            "Posted on November 3, 2021",
        ] {
            assert!(table.contains(hash(line)), "{line}");
        }
        assert!(!table.contains(hash("The committee approved the budget.")));
    }
}
