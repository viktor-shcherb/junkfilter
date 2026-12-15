//! Phrase families counted in the head of a document.

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};

use crate::signal::Signal;

/// Characters of the head that phrases are counted in.
pub(crate) const HEAD_CHARS: usize = 3000;

/// Where a match must sit to count.
#[derive(Clone, Copy)]
enum Anchor {
    /// Anywhere.
    Anywhere,
    /// Between non-alphanumeric characters or the ends of the text.
    Word,
    /// At the start of a line, after optional whitespace.
    LineStart,
}

/// The phrase families: the signal each counts into, where its matches
/// must sit, and its phrases, matched without regard to ASCII case.
const FAMILIES: &[(Signal, Anchor, &[&str])] = &[
    (Signal::phrase_index_of, Anchor::LineStart, &["index of /"]),
    (
        Signal::phrase_not_found,
        Anchor::Word,
        &[
            "404",
            "not found",
            "page not found",
            "seite nicht gefunden",
            "page introuvable",
        ],
    ),
    (
        Signal::phrase_forbidden,
        Anchor::Word,
        &[
            "403 forbidden",
            "access denied",
            "permission denied",
            "unauthorized",
            "unauthorised",
        ],
    ),
    (
        Signal::phrase_javascript,
        Anchor::Anywhere,
        &[
            "enable javascript",
            "requires javascript",
            "require javascript",
            "javascript is disabled",
            "javascript disabled",
            "javascript is required",
            "javascript required",
        ],
    ),
    (Signal::phrase_cookies, Anchor::Word, &["cookie", "cookies"]),
    (
        Signal::phrase_login,
        Anchor::Word,
        &[
            "login", "log in", "signin", "sign in", "username", "password",
        ],
    ),
    (Signal::phrase_lorem, Anchor::Anywhere, &["lorem ipsum"]),
    (
        Signal::phrase_for_sale,
        Anchor::Anywhere,
        &[
            "domain is for sale",
            "domain for sale",
            "domain name is for sale",
            "domain name for sale",
            "buy this domain",
            "parked",
        ],
    ),
    (
        Signal::phrase_captcha,
        Anchor::Anywhere,
        &[
            "captcha",
            "are you a robot",
            "verify you are human",
            "checking your browser",
        ],
    ),
];

/// Counts phrase families in one search over the head.
pub(crate) struct PhraseCounter {
    /// The automaton over every phrase. Building it from the fixed phrase
    /// list cannot fail; were it to, every count would stay zero.
    automaton: Option<AhoCorasick>,
    /// The family index of each pattern, in pattern order.
    family_of: Vec<usize>,
}

impl PhraseCounter {
    pub(crate) fn new() -> PhraseCounter {
        let mut patterns = Vec::new();
        let mut family_of = Vec::new();
        for (family, (_, _, phrases)) in FAMILIES.iter().enumerate() {
            for phrase in *phrases {
                patterns.push(*phrase);
                family_of.push(family);
            }
        }
        let automaton = AhoCorasickBuilder::new()
            .ascii_case_insensitive(true)
            .match_kind(MatchKind::LeftmostLongest)
            .build(&patterns)
            .ok();
        PhraseCounter {
            automaton,
            family_of,
        }
    }

    /// Adds the count of every family in `head` to `counts`, indexed like
    /// the families.
    pub(crate) fn count(&self, head: &str, counts: &mut [u32; FAMILY_COUNT]) {
        let Some(automaton) = &self.automaton else {
            return;
        };
        let bytes = head.as_bytes();
        for found in automaton.find_iter(head) {
            let Some(&family) = self.family_of.get(found.pattern().as_usize()) else {
                continue;
            };
            let Some(&(_, anchor, _)) = FAMILIES.get(family) else {
                continue;
            };
            let before = bytes.get(..found.start()).unwrap_or_default();
            let after = bytes.get(found.end()..).unwrap_or_default();
            let placed = match anchor {
                Anchor::Anywhere => true,
                Anchor::Word => !ends_in_word(before) && !starts_in_word(after),
                Anchor::LineStart => at_line_start(before),
            };
            if placed && let Some(count) = counts.get_mut(family) {
                *count += 1;
            }
        }
    }

    /// The signal each family counts into, indexed like the families.
    pub(crate) fn signals() -> impl Iterator<Item = (usize, Signal)> {
        FAMILIES.iter().map(|(signal, _, _)| *signal).enumerate()
    }
}

/// The number of phrase families.
pub(crate) const FAMILY_COUNT: usize = FAMILIES.len();

fn ends_in_word(before: &[u8]) -> bool {
    let text = std::str::from_utf8(before).unwrap_or_default();
    text.chars().next_back().is_some_and(char::is_alphanumeric)
}

fn starts_in_word(after: &[u8]) -> bool {
    let text = std::str::from_utf8(after).unwrap_or_default();
    text.chars().next().is_some_and(char::is_alphanumeric)
}

fn at_line_start(before: &[u8]) -> bool {
    before
        .iter()
        .rev()
        .take_while(|&&b| b != b'\n')
        .all(u8::is_ascii_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(text: &str) -> Vec<(Signal, u32)> {
        let mut counts = [0; FAMILY_COUNT];
        PhraseCounter::new().count(text, &mut counts);
        PhraseCounter::signals()
            .filter_map(|(family, signal)| {
                counts.get(family).filter(|&&n| n > 0).map(|&n| (signal, n))
            })
            .collect()
    }

    #[test]
    fn counts_families_case_insensitively() {
        assert_eq!(
            counts("Error 404: Page Not Found. Please LOG IN or enable JavaScript."),
            vec![
                (Signal::phrase_not_found, 2),
                (Signal::phrase_javascript, 1),
                (Signal::phrase_login, 1),
            ]
        );
    }

    #[test]
    fn word_phrases_need_word_boundaries() {
        assert_eq!(
            counts("Order 14040 ships today; the cookiejar is empty."),
            vec![]
        );
        assert_eq!(counts("Accept cookies?"), vec![(Signal::phrase_cookies, 1)]);
    }

    #[test]
    fn index_of_counts_only_at_line_start() {
        assert_eq!(
            counts("  Index of /pub/data\nName"),
            vec![(Signal::phrase_index_of, 1)]
        );
        assert_eq!(counts("See the index of /pub for files"), vec![]);
    }
}
