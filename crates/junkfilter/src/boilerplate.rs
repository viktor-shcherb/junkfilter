//! Boilerplate lines: interface text that recurs on many unrelated sites,
//! such as `skip to content`, `leave a reply` or `お問い合わせ`.
//!
//! The table in `data/boilerplate.tsv` holds normalised lines, each with
//! its site share: the share of the sites of a multilingual web sample of
//! 1.5 million sites that have the line. It lists every line on at least
//! ten of those sites, and lines of specialised pages, such as academic
//! sites and directory listings, that recur across sites outside the
//! sample, with share 0 when fewer than three of its sites have them. A
//! line is normalised by lower-casing it, writing every run of decimal
//! digits as `0`, collapsing whitespace to single spaces and trimming.

use std::hash::Hasher;
use std::sync::OnceLock;

use rustc_hash::{FxHashMap, FxHasher};
use unicode_general_category::{GeneralCategory, get_general_category};

const TABLE: &str = include_str!("../data/boilerplate.tsv");

/// The boilerplate lines whose site share reaches a setting. Every
/// `Boilerplate` reads one table, built the first time one is made.
pub(crate) struct Boilerplate {
    /// The site share of each table line, by the hash of the line.
    shares: &'static FxHashMap<u64, f64>,
    min_site_share: f64,
}

impl Boilerplate {
    /// The lines of the table whose site share is at least `min_site_share`.
    pub(crate) fn new(min_site_share: f64) -> Boilerplate {
        static SHARES: OnceLock<FxHashMap<u64, f64>> = OnceLock::new();
        let shares = SHARES.get_or_init(|| {
            TABLE
                .lines()
                .filter_map(|row| row.split_once('\t'))
                .filter_map(|(share, line)| {
                    let mut hash = LineHash::default();
                    line.chars().for_each(|ch| hash.push(ch));
                    Some((hash.finish(), share.parse().ok()?))
                })
                .collect()
        });
        Boilerplate {
            shares,
            min_site_share,
        }
    }

    /// Whether the line with this [`LineHash`] is boilerplate.
    pub(crate) fn contains(&self, hash: u64) -> bool {
        self.shares
            .get(&hash)
            .is_some_and(|&share| share >= self.min_site_share)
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
    fn keeps_the_lines_at_or_above_the_site_share() {
        let common = hash("abstract");
        let rare = hash("찾아오시는 길");
        let all = Boilerplate::new(0.0);
        assert!(all.contains(common) && all.contains(rare));
        let frequent = Boilerplate::new(0.001);
        assert!(frequent.contains(common) && !frequent.contains(rare));
        assert!(!Boilerplate::new(1.0).contains(common));
    }

    #[test]
    fn every_row_has_a_share_and_a_line() {
        for row in TABLE.lines() {
            let (share, line) = row.split_once('\t').unwrap_or_default();
            assert!(
                share
                    .parse::<f64>()
                    .is_ok_and(|share| (0.0..=1.0).contains(&share)),
                "{row}"
            );
            assert!(!line.is_empty(), "{row}");
        }
    }

    #[test]
    fn finds_boilerplate_in_several_scripts() {
        let table = Boilerplate::new(0.0);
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
