//! Measuring a document: the single first-tier pass and the second tier.

use std::hash::Hasher;

use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use unicode_general_category::{GeneralCategory, get_general_category};

use crate::phrase::{FAMILY_COUNT, HEAD_CHARS, PhraseCounter};
use crate::signal::{Signal, Signals};

/// Words of at least this many characters are long.
const LONG_WORD: usize = 40;
/// Nonblank lines of at most this many characters are short.
const SHORT_LINE: usize = 20;

/// Reusable buffers for measuring documents.
///
/// One workspace serves any number of documents in turn; it keeps its
/// buffers between documents so that measuring allocates only while the
/// buffers grow. A workspace is not shared between threads.
#[derive(Default)]
pub struct Workspace {
    /// Hashes of the case-folded words, in text order.
    word_hashes: Vec<u64>,
    /// Characters of each word, in text order.
    word_lens: Vec<u32>,
    distinct_words: FxHashSet<u64>,
    /// Occurrences and characters of each distinct trimmed nonblank line,
    /// by hash.
    line_counts: FxHashMap<u64, LineCount>,
    gram_counts: FxHashMap<u64, u32>,
    covered: Vec<bool>,
}

impl Workspace {
    /// An empty workspace.
    pub fn new() -> Workspace {
        Workspace::default()
    }
}

/// How often a distinct line occurs, and its characters.
#[derive(Clone, Copy, Default)]
struct LineCount {
    occurrences: u32,
    chars: u32,
}

/// Measures documents.
pub(crate) struct Meter {
    phrases: PhraseCounter,
}

impl Meter {
    pub(crate) fn new() -> Meter {
        Meter {
            phrases: PhraseCounter::new(),
        }
    }

    /// Measures the first tier of `text` into `signals`, leaving the words
    /// in `workspace` for the second tier.
    pub(crate) fn first_tier(&self, text: &str, workspace: &mut Workspace, signals: &mut Signals) {
        *signals = Signals::default();
        let mut pass = Pass::new(workspace);
        for line in text.split('\n') {
            pass.line(line);
        }
        pass.finish(signals);
        signals.set(Signal::bytes, count(text.len()));
        let mut counts = [0; FAMILY_COUNT];
        self.phrases.count(head(text), &mut counts);
        for (family, signal) in PhraseCounter::signals() {
            signals.set(signal, f64::from(counts.get(family).copied().unwrap_or(0)));
        }
    }

    /// Measures the second tier from the words the first tier left in
    /// `workspace`.
    pub(crate) fn second_tier(workspace: &mut Workspace, signals: &mut Signals) {
        let total: u64 = workspace.word_lens.iter().map(|&len| u64::from(len)).sum();
        for (n, signal) in [
            (2, Signal::top_2gram_char_share),
            (3, Signal::top_3gram_char_share),
        ] {
            signals.set(signal, top_gram_share(workspace, n, total));
        }
        for (n, signal) in [
            (5, Signal::dup_5gram_char_share),
            (10, Signal::dup_10gram_char_share),
        ] {
            signals.set(signal, dup_gram_share(workspace, n, total));
        }
    }
}

/// The head of `text` that phrases are counted in.
fn head(text: &str) -> &str {
    match text.char_indices().nth(HEAD_CHARS) {
        Some((end, _)) => text.get(..end).unwrap_or(text),
        None => text,
    }
}

/// The running counts of the first-tier pass.
struct Pass<'w> {
    workspace: &'w mut Workspace,
    chars: usize,
    lines: usize,
    letters: usize,
    digits: usize,
    punct: usize,
    symbols: usize,
    spaces: usize,
    controls: usize,
    private_use: usize,
    replacements: usize,
    longest_word: usize,
    word_chars: usize,
    long_word_chars: usize,
    base64_chars: usize,
    url_chars: usize,
    alpha_words: usize,
    nonblank: usize,
    nonblank_chars: usize,
    short_lines: usize,
    short_line_chars: usize,
    terminal_lines: usize,
    numeric_lines: usize,
    bullet_lines: usize,
    pipe_lines: usize,
    url_lines: usize,
    dup_line_chars: usize,
}

impl<'w> Pass<'w> {
    fn new(workspace: &'w mut Workspace) -> Pass<'w> {
        workspace.word_hashes.clear();
        workspace.word_lens.clear();
        workspace.distinct_words.clear();
        workspace.line_counts.clear();
        Pass {
            workspace,
            chars: 0,
            lines: 0,
            letters: 0,
            digits: 0,
            punct: 0,
            symbols: 0,
            spaces: 0,
            controls: 0,
            private_use: 0,
            replacements: 0,
            longest_word: 0,
            word_chars: 0,
            long_word_chars: 0,
            base64_chars: 0,
            url_chars: 0,
            alpha_words: 0,
            nonblank: 0,
            nonblank_chars: 0,
            short_lines: 0,
            short_line_chars: 0,
            terminal_lines: 0,
            numeric_lines: 0,
            bullet_lines: 0,
            pipe_lines: 0,
            url_lines: 0,
            dup_line_chars: 0,
        }
    }

    /// Counts one line, without its line feed.
    fn line(&mut self, line: &str) {
        self.lines += 1;
        // The line feed that ended the previous line is a space character.
        if self.lines > 1 {
            self.chars += 1;
            self.spaces += 1;
        }
        let mut line_chars = 0;
        let mut line_digits = 0;
        let mut pipes = 0;
        let mut word = Word::default();
        let mut words_in_line = 0;
        let mut first_word_is_url = false;
        for (at, ch) in line.char_indices() {
            line_chars += 1;
            self.classify(ch);
            if ch.is_numeric() {
                line_digits += 1;
            }
            if ch == '|' {
                pipes += 1;
            }
            if ch.is_whitespace() {
                if word.chars > 0 {
                    let is_url = self.end_word(&word, line);
                    words_in_line += 1;
                    if words_in_line == 1 {
                        first_word_is_url = is_url;
                    }
                    word = Word::default();
                }
            } else {
                word.add(at, ch);
            }
        }
        if word.chars > 0 {
            let is_url = self.end_word(&word, line);
            words_in_line += 1;
            if words_in_line == 1 {
                first_word_is_url = is_url;
            }
        }
        self.chars += line_chars;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        let len = trimmed.chars().count();
        self.nonblank += 1;
        self.nonblank_chars += len;
        if len <= SHORT_LINE {
            self.short_lines += 1;
            self.short_line_chars += len;
        }
        if trimmed.ends_with([
            '.', '!', '?', '…', '。', '！', '？', ':', ';', '"', '\'', ')', ']', '»',
        ]) {
            self.terminal_lines += 1;
        }
        if 2 * line_digits > len {
            self.numeric_lines += 1;
        }
        if trimmed.starts_with(['-', '*', '•', '·', '|', '>', '›', '»']) {
            self.bullet_lines += 1;
        }
        if pipes >= 2 {
            self.pipe_lines += 1;
        }
        if words_in_line == 1 && first_word_is_url {
            self.url_lines += 1;
        }
        let seen = self
            .workspace
            .line_counts
            .entry(hash_str(trimmed))
            .or_default();
        seen.occurrences += 1;
        seen.chars = u32::try_from(len).unwrap_or(u32::MAX);
        if seen.occurrences > 1 {
            self.dup_line_chars += len;
        }
    }

    fn classify(&mut self, ch: char) {
        if ch.is_ascii() {
            match ch {
                'a'..='z' | 'A'..='Z' => self.letters += 1,
                '0'..='9' => self.digits += 1,
                ' ' | '\t' | '\r' => self.spaces += 1,
                '\0'..='\x1f' | '\x7f' => self.controls += 1,
                '$' | '+' | '<' | '=' | '>' | '^' | '`' | '|' | '~' => self.symbols += 1,
                _ => self.punct += 1,
            }
            return;
        }
        if ch == '\u{fffd}' {
            self.replacements += 1;
        }
        match get_general_category(ch) {
            GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter => self.letters += 1,
            GeneralCategory::DecimalNumber
            | GeneralCategory::LetterNumber
            | GeneralCategory::OtherNumber => {
                self.digits += 1;
            }
            GeneralCategory::ConnectorPunctuation
            | GeneralCategory::DashPunctuation
            | GeneralCategory::OpenPunctuation
            | GeneralCategory::ClosePunctuation
            | GeneralCategory::InitialPunctuation
            | GeneralCategory::FinalPunctuation
            | GeneralCategory::OtherPunctuation => self.punct += 1,
            GeneralCategory::MathSymbol
            | GeneralCategory::CurrencySymbol
            | GeneralCategory::ModifierSymbol
            | GeneralCategory::OtherSymbol => self.symbols += 1,
            GeneralCategory::SpaceSeparator
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator => self.spaces += 1,
            GeneralCategory::Control => self.controls += 1,
            GeneralCategory::PrivateUse | GeneralCategory::Surrogate => self.private_use += 1,
            _ => {}
        }
    }

    /// Records a finished word of `line` and says whether it is a URL.
    fn end_word(&mut self, word: &Word, line: &str) -> bool {
        let text = line.get(word.start..word.end).unwrap_or_default();
        self.word_chars += word.chars;
        self.longest_word = self.longest_word.max(word.chars);
        if word.chars >= LONG_WORD {
            self.long_word_chars += word.chars;
            if word.base64 {
                self.base64_chars += word.chars;
            }
        }
        if word.letters > 0 {
            self.alpha_words += 1;
        }
        let is_url =
            text.starts_with("http://") || text.starts_with("https://") || text.starts_with("www.");
        if is_url {
            self.url_chars += word.chars;
        }
        let hash = hash_folded(text);
        self.workspace.distinct_words.insert(hash);
        self.workspace.word_hashes.push(hash);
        self.workspace
            .word_lens
            .push(u32::try_from(word.chars).unwrap_or(u32::MAX));
        is_url
    }

    fn finish(self, signals: &mut Signals) {
        let words = self.workspace.word_hashes.len();
        let chars = self.chars;
        let nonblank = self.nonblank;
        let values = [
            (Signal::chars, count(chars)),
            (Signal::words, count(words)),
            (Signal::lines, count(self.lines)),
            (Signal::nonblank_lines, count(nonblank)),
            (Signal::letter_share, ratio(self.letters, chars)),
            (Signal::digit_share, ratio(self.digits, chars)),
            (Signal::punct_share, ratio(self.punct, chars)),
            (Signal::symbol_share, ratio(self.symbols, chars)),
            (Signal::space_share, ratio(self.spaces, chars)),
            (Signal::control_share, ratio(self.controls, chars)),
            (Signal::private_use_share, ratio(self.private_use, chars)),
            (Signal::replacement_share, ratio(self.replacements, chars)),
            (Signal::longest_word, count(self.longest_word)),
            (Signal::mean_word_len, ratio(self.word_chars, words)),
            (Signal::long_word_share, ratio(self.long_word_chars, chars)),
            (Signal::base64_share, ratio(self.base64_chars, chars)),
            (Signal::url_share, ratio(self.url_chars, chars)),
            (
                Signal::unique_word_ratio,
                ratio(self.workspace.distinct_words.len(), words),
            ),
            (Signal::alpha_word_ratio, ratio(self.alpha_words, words)),
            (Signal::mean_line_len, ratio(self.nonblank_chars, nonblank)),
            (Signal::short_line_share, ratio(self.short_lines, nonblank)),
            (
                Signal::short_line_char_share,
                ratio(self.short_line_chars, self.nonblank_chars),
            ),
            (
                Signal::terminal_punct_line_share,
                ratio(self.terminal_lines, nonblank),
            ),
            (
                Signal::numeric_line_share,
                ratio(self.numeric_lines, nonblank),
            ),
            (
                Signal::bullet_line_share,
                ratio(self.bullet_lines, nonblank),
            ),
            (Signal::pipe_line_share, ratio(self.pipe_lines, nonblank)),
            (Signal::url_line_share, ratio(self.url_lines, nonblank)),
            (
                Signal::dup_line_char_share,
                ratio(self.dup_line_chars, self.nonblank_chars),
            ),
            (
                Signal::distinct_line_ratio,
                ratio(self.workspace.line_counts.len(), nonblank),
            ),
        ];
        for (signal, value) in values {
            signals.set(signal, value);
        }
        signals.set(Signal::top_line_char_share, self.top_line_share());
    }

    /// The share of nonblank-line characters in the most frequent line,
    /// counting every occurrence; among equally frequent lines, the longest.
    fn top_line_share(&self) -> f64 {
        let top = self
            .workspace
            .line_counts
            .values()
            .map(|line| (line.occurrences, line.chars))
            .max()
            .map_or(0, |(occurrences, chars)| {
                u64::from(occurrences) * u64::from(chars)
            });
        share(top, u64::try_from(self.nonblank_chars).unwrap_or(u64::MAX))
    }
}

/// A word being read: its byte span in the line, characters, letters and
/// whether every character so far is in the base64 alphabets.
struct Word {
    start: usize,
    end: usize,
    chars: usize,
    letters: usize,
    base64: bool,
}

impl Default for Word {
    fn default() -> Word {
        Word {
            start: 0,
            end: 0,
            chars: 0,
            letters: 0,
            base64: true,
        }
    }
}

impl Word {
    fn add(&mut self, at: usize, ch: char) {
        if self.chars == 0 {
            self.start = at;
        }
        self.end = at + ch.len_utf8();
        self.chars += 1;
        if ch.is_alphabetic() {
            self.letters += 1;
        }
        self.base64 &= ch.is_ascii_alphanumeric() || matches!(ch, '+' | '/' | '=' | '_' | '-');
    }
}

/// The share of word characters in the most frequent repeated `n`-gram,
/// counting every occurrence.
fn top_gram_share(workspace: &mut Workspace, n: usize, total: u64) -> f64 {
    workspace.gram_counts.clear();
    let mut best: Option<(u32, usize)> = None;
    for (start, window) in workspace.word_hashes.windows(n).enumerate() {
        let seen = workspace.gram_counts.entry(combine(window)).or_insert(0);
        *seen += 1;
        if *seen > 1 && best.is_none_or(|(count, _)| *seen > count) {
            best = Some((*seen, start));
        }
    }
    let Some((count, start)) = best else {
        return 0.0;
    };
    let gram_chars: u64 = workspace
        .word_lens
        .get(start..start + n)
        .unwrap_or_default()
        .iter()
        .map(|&len| u64::from(len))
        .sum();
    share(gram_chars * u64::from(count), total)
}

/// The share of word characters covered by `n`-grams that occur more than
/// once.
fn dup_gram_share(workspace: &mut Workspace, n: usize, total: u64) -> f64 {
    workspace.gram_counts.clear();
    for window in workspace.word_hashes.windows(n) {
        *workspace.gram_counts.entry(combine(window)).or_insert(0) += 1;
    }
    workspace.covered.clear();
    workspace.covered.resize(workspace.word_hashes.len(), false);
    for (start, window) in workspace.word_hashes.windows(n).enumerate() {
        if workspace
            .gram_counts
            .get(&combine(window))
            .is_some_and(|&count| count > 1)
            && let Some(span) = workspace.covered.get_mut(start..start + n)
        {
            span.fill(true);
        }
    }
    let covered: u64 = workspace
        .covered
        .iter()
        .zip(&workspace.word_lens)
        .filter(|(covered, _)| **covered)
        .map(|(_, &len)| u64::from(len))
        .sum();
    share(covered, total)
}

fn combine(words: &[u64]) -> u64 {
    let mut hasher = FxHasher::default();
    for &word in words {
        hasher.write_u64(word);
    }
    hasher.finish()
}

fn hash_str(text: &str) -> u64 {
    let mut hasher = FxHasher::default();
    hasher.write(text.as_bytes());
    hasher.finish()
}

/// The hash of `text` with its letters folded to lower case.
fn hash_folded(text: &str) -> u64 {
    let mut hasher = FxHasher::default();
    for ch in text.chars() {
        if ch.is_ascii() {
            hasher.write_u32(u32::from(ch.to_ascii_lowercase()));
        } else {
            for lower in ch.to_lowercase() {
                hasher.write_u32(u32::from(lower));
            }
        }
    }
    hasher.finish()
}

#[allow(clippy::cast_precision_loss)]
fn count(n: usize) -> f64 {
    n as f64
}

#[allow(clippy::cast_precision_loss)]
fn ratio(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}

#[allow(clippy::cast_precision_loss)]
fn share(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}
