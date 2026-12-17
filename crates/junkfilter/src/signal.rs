//! The measurements taken from a document, by name.

/// Declares the signals: the `Signal` enum, its names and tiers, and the
/// `Signals` record with one field per signal.
macro_rules! signals {
    ($($tier:ident { $($(#[doc = $doc:literal])* $name:ident,)* })*) => {
        /// One measurement of a document.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[allow(non_camel_case_types)]
        pub enum Signal {
            $($($(#[doc = $doc])* $name,)*)*
        }

        impl Signal {
            /// Every signal, in declaration order.
            pub const ALL: &'static [Signal] = &[$($(Signal::$name,)*)*];

            /// The stable name of the signal, as rules and results use it.
            pub fn name(self) -> &'static str {
                match self {
                    $($(Signal::$name => stringify!($name),)*)*
                }
            }

            /// The signal with this name.
            pub fn from_name(name: &str) -> Option<Signal> {
                match name {
                    $($(stringify!($name) => Some(Signal::$name),)*)*
                    _ => None,
                }
            }

            /// The tier that computes the signal.
            pub fn tier(self) -> Tier {
                match self {
                    $($(Signal::$name => Tier::$tier,)*)*
                }
            }
        }

        /// The value of every signal of one document.
        ///
        /// Second-tier values are zero until the second tier has run.
        #[derive(Clone, Debug, Default, PartialEq)]
        #[allow(non_snake_case)]
        pub struct Signals {
            $($($name: f64,)*)*
        }

        impl Signals {
            /// The value of one signal.
            pub fn get(&self, signal: Signal) -> f64 {
                match signal {
                    $($(Signal::$name => self.$name,)*)*
                }
            }

            pub(crate) fn set(&mut self, signal: Signal, value: f64) {
                match signal {
                    $($(Signal::$name => self.$name = value,)*)*
                }
            }
        }
    };
}

/// How much work a signal costs. The first tier comes from one pass over
/// the text; the second tier hashes every span of the text and runs only
/// when a rule or the model needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    /// Computed in the single pass over the text.
    First,
    /// Computed in a second pass, when a rule or the model needs it.
    Second,
}

signals! {
    First {
        /// Characters (Unicode scalar values).
        chars,
        /// Bytes of UTF-8.
        bytes,
        /// Words: runs of characters between whitespace. Scripts written
        /// without spaces, such as Chinese, Japanese and Thai, have few
        /// and long words; size rules use `letters`.
        words,
        /// Lines, counting an empty last line.
        lines,
        /// Lines with a character other than whitespace.
        nonblank_lines,
        /// Letters, characters of Unicode categories `L*`, weighted by
        /// content: a Han ideograph counts 3 and a kana or Hangul syllable
        /// 2, about the Latin letters that carry as much. The measure of
        /// size that means the same in every script. Line widths are
        /// weighted the same way.
        letters,
        /// Weighted letters in sentences: spans of at least 15 within a
        /// line that end at a Unicode sentence terminal, such as `.`,
        /// `?`, `。`, `।` or `۔`.
        sentence_letters,
        /// Share of letters that are in sentences.
        sentence_letter_share,
        /// Weighted letters in the line with the most of them.
        longest_line_letters,
        /// Share of cased letters that are upper case.
        uppercase_share,
        /// Share of characters that are letters, each counting one.
        letter_share,
        /// Share of characters that are digits or other numbers.
        digit_share,
        /// Share of characters that are punctuation.
        punct_share,
        /// Share of characters that are symbols.
        symbol_share,
        /// Share of characters that are whitespace.
        space_share,
        /// Share of characters that are control characters other than
        /// line feed, carriage return and tab.
        control_share,
        /// Share of characters that are private-use or surrogate code
        /// points.
        private_use_share,
        /// Share of characters that are U+FFFD, the replacement character.
        replacement_share,
        /// Characters in the longest word.
        longest_word,
        /// Mean characters per word.
        mean_word_len,
        /// Share of characters in words of 40 or more characters.
        long_word_share,
        /// Share of characters in words of 40 or more characters that read
        /// as encoded data: only base64 or base64url characters, mixing
        /// upper and lower case letters with digits, with at most one `-`
        /// or `_` in ten characters.
        base64_share,
        /// Share of characters in web addresses: words that start with
        /// `http://`, `https://` or `www.` in any case, or host names such
        /// as `example.com`.
        url_share,
        /// Distinct words, ignoring case, per word.
        unique_word_ratio,
        /// Share of words that contain a letter.
        alpha_word_ratio,
        /// Mean width of nonblank lines, without surrounding whitespace.
        mean_line_len,
        /// Share of nonblank lines of width 20 or less.
        short_line_share,
        /// Share of nonblank-line width in lines of width 20 or less.
        short_line_char_share,
        /// Share of nonblank lines that end at a Unicode sentence
        /// terminal, possibly followed by closing quotes or brackets.
        terminal_punct_line_share,
        /// Share of nonblank lines that are more than half digits.
        numeric_line_share,
        /// Share of nonblank lines that start with a bullet or quote mark.
        bullet_line_share,
        /// Share of nonblank lines with two or more `|` characters.
        pipe_line_share,
        /// Share of nonblank lines that are a single web address.
        url_line_share,
        /// Share of nonblank lines that list a file: a file name with a
        /// common extension or a directory name, such as `data.csv` or
        /// `docs/`, and a date such as
        /// `2019-03-04` or `04-Mar-2019`.
        listing_line_share,
        /// Share of nonblank lines that are known boilerplate: interface
        /// text found on many unrelated sites, in any language, such as
        /// `skip to content` or `お問い合わせ`.
        boilerplate_line_share,
        /// Share of nonblank-line width in known boilerplate lines.
        boilerplate_char_share,
        /// Share of nonblank lines shaped `label: value`: a label of at
        /// most 40 characters with a letter, a colon (`:` or `：`) and a
        /// value. Records and data sheets are made of them.
        field_line_share,
        /// Share of nonblank lines with two or more separator words, such
        /// as the `›` of `Home › Docs › Install` or the `|` of a menu.
        separator_line_share,
        /// Share of nonblank-line width in repeats of an earlier line.
        dup_line_char_share,
        /// Share of nonblank-line width in the most frequent line,
        /// counting every occurrence.
        top_line_char_share,
        /// Distinct nonblank lines per nonblank line.
        distinct_line_ratio,
        /// Lines in the head that start with `Index of /`.
        phrase_index_of,
        /// "Not found" phrases in the head, such as `404` and
        /// `page not found`.
        phrase_not_found,
        /// Access-denied phrases in the head, such as `403 forbidden`.
        phrase_forbidden,
        /// Phrases in the head that ask to enable JavaScript.
        phrase_javascript,
        /// Mentions of cookies in the head.
        phrase_cookies,
        /// Login words in the head: `log in`, `sign in`, `username`,
        /// `password`.
        phrase_login,
        /// `lorem ipsum` in the head.
        phrase_lorem,
        /// Domain-sale and parking phrases in the head.
        phrase_for_sale,
        /// Captcha and bot-check phrases in the head.
        phrase_captcha,
    }
    Second {
        /// Share of characters covered by 20-character spans that occur
        /// more than once, after folding case and collapsing whitespace.
        dup_20char_share,
        /// Share of characters covered by 50-character spans that occur
        /// more than once, after folding case and collapsing whitespace.
        dup_50char_share,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for &signal in Signal::ALL {
            assert_eq!(Signal::from_name(signal.name()), Some(signal));
        }
        assert_eq!(Signal::from_name("no_such_signal"), None);
    }

    #[test]
    fn set_and_get_address_the_same_field() {
        let mut signals = Signals::default();
        for (i, &signal) in Signal::ALL.iter().enumerate() {
            signals.set(signal, f64::from(u32::try_from(i).unwrap()) + 0.5);
        }
        for (i, &signal) in Signal::ALL.iter().enumerate() {
            assert!(
                (signals.get(signal) - f64::from(u32::try_from(i).unwrap()) - 0.5).abs() < 1e-9
            );
        }
    }
}
