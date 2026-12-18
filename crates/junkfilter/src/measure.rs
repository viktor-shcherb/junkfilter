//! Measuring a document: the single first-tier pass and the second tier.

use std::hash::Hasher;

use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use unicode_general_category::{GeneralCategory, get_general_category};

use crate::boilerplate::{Boilerplate, LineHash};
use crate::phrase::{FAMILY_COUNT, HEAD_CHARS, PhraseCounter};
use crate::sentence_terminal::SENTENCE_TERMINALS;
use crate::signal::{Signal, Signals};

/// Words of at least this many characters are long.
const LONG_WORD: usize = 40;
/// Nonblank lines of at most this many characters are short.
const SHORT_LINE: usize = 20;
/// A span ending at a sentence terminal is a sentence when it has at
/// least this many letters.
const SENTENCE_LETTERS: usize = 15;
/// One in this many spans is hashed in the second tier. Which spans are
/// hashed depends only on their content, so every copy of a repeated span
/// is chosen alike.
const SPAN_SAMPLING: u64 = 4;

/// Reusable buffers for measuring documents.
///
/// One workspace serves any number of documents in turn; it keeps its
/// buffers between documents so that measuring allocates only while the
/// buffers grow. A workspace is not shared between threads.
#[derive(Default)]
pub struct Workspace {
    /// Hashes of the distinct case-folded words.
    distinct_words: FxHashSet<u64>,
    /// Occurrences and characters of each distinct trimmed nonblank line,
    /// by hash.
    line_counts: FxHashMap<u64, LineCount>,
    /// The case-folded text with whitespace runs as one space.
    folded: Vec<u32>,
    /// Hashes of the sampled spans, with their start in `folded`.
    spans: Vec<(u64, usize)>,
    span_counts: FxHashMap<u64, u32>,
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
///
/// A meter measures the signals it was made for. The parts of the pass
/// that only other signals read are skipped, and those signals stay zero:
/// the phrase search, the boilerplate table and the set of distinct words.
pub(crate) struct Meter {
    /// Counts phrases, when a phrase signal is measured.
    phrases: Option<PhraseCounter>,
    /// Recognises boilerplate lines, when a boilerplate signal is measured.
    boilerplate: Option<Boilerplate>,
    /// Whether `unique_word_ratio` is measured.
    distinct_words: bool,
}

impl Meter {
    /// A meter of `signals`, counting as boilerplate the table lines whose
    /// site share is at least `min_site_share`.
    pub(crate) fn new(signals: impl IntoIterator<Item = Signal>, min_site_share: f64) -> Meter {
        let mut phrases = false;
        let mut boilerplate = false;
        let mut distinct_words = false;
        for signal in signals {
            phrases |= PhraseCounter::signals().any(|(_, phrase)| phrase == signal);
            boilerplate |= matches!(
                signal,
                Signal::boilerplate_line_share | Signal::boilerplate_char_share
            );
            distinct_words |= signal == Signal::unique_word_ratio;
        }
        Meter {
            phrases: phrases.then(PhraseCounter::new),
            boilerplate: boilerplate.then(|| Boilerplate::new(min_site_share)),
            distinct_words,
        }
    }

    /// Measures the first tier of `text` into `signals`.
    pub(crate) fn first_tier(&self, text: &str, workspace: &mut Workspace, signals: &mut Signals) {
        *signals = Signals::default();
        let mut pass = Pass::new(workspace, self.boilerplate.as_ref(), self.distinct_words);
        for line in text.split('\n') {
            pass.line(line);
        }
        pass.finish(signals);
        signals.set(Signal::bytes, count(text.len()));
        if let Some(phrases) = &self.phrases {
            let mut counts = [0; FAMILY_COUNT];
            phrases.count(head(text), &mut counts);
            for (family, signal) in PhraseCounter::signals() {
                signals.set(signal, f64::from(counts.get(family).copied().unwrap_or(0)));
            }
        }
    }

    /// Measures the second tier of `text` into `signals`.
    pub(crate) fn second_tier(text: &str, workspace: &mut Workspace, signals: &mut Signals) {
        fold(text, &mut workspace.folded);
        signals.set(Signal::dup_20char_share, dup_span_share(workspace, 20));
        signals.set(Signal::dup_50char_share, dup_span_share(workspace, 50));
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
    boilerplate: Option<&'w Boilerplate>,
    distinct_words: bool,
    chars: usize,
    lines: usize,
    /// Letters, weighted by [`content_weight`].
    letters: usize,
    /// Letters, each counting one.
    letter_chars: usize,
    upper: usize,
    lower: usize,
    sentence_letters: usize,
    longest_line_letters: usize,
    digits: usize,
    punct: usize,
    symbols: usize,
    spaces: usize,
    controls: usize,
    private_use: usize,
    replacements: usize,
    words: usize,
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
    listing_lines: usize,
    field_lines: usize,
    separator_lines: usize,
    dup_line_chars: usize,
    boilerplate_lines: usize,
    boilerplate_chars: usize,
}

impl<'w> Pass<'w> {
    fn new(
        workspace: &'w mut Workspace,
        boilerplate: Option<&'w Boilerplate>,
        distinct_words: bool,
    ) -> Pass<'w> {
        workspace.distinct_words.clear();
        workspace.line_counts.clear();
        Pass {
            workspace,
            boilerplate,
            distinct_words,
            chars: 0,
            lines: 0,
            letters: 0,
            letter_chars: 0,
            upper: 0,
            lower: 0,
            sentence_letters: 0,
            longest_line_letters: 0,
            digits: 0,
            punct: 0,
            symbols: 0,
            spaces: 0,
            controls: 0,
            private_use: 0,
            replacements: 0,
            words: 0,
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
            listing_lines: 0,
            field_lines: 0,
            separator_lines: 0,
            dup_line_chars: 0,
            boilerplate_lines: 0,
            boilerplate_chars: 0,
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
        let mut facts = LineFacts::default();
        let mut line_hash = LineHash::default();
        let mut word = Word::default();
        // Letters since the last sentence terminal, and whether a full
        // stop waits for the next character to tell whether it ends a
        // sentence.
        let mut span_letters = 0;
        let mut pending_stop = false;
        for (at, ch) in line.char_indices() {
            line_hash.push(ch);
            line_chars += 1;
            let is_letter = self.classify(ch);
            if pending_stop {
                pending_stop = false;
                // A full stop before a letter or digit is part of a name
                // or number, such as `U.S.` or `3.5`.
                if !ch.is_alphanumeric() {
                    self.end_sentence(&mut span_letters);
                }
            }
            if is_letter {
                let weight = content_weight(ch);
                self.letters += weight;
                facts.letters += weight;
                span_letters += weight;
            } else if ch == '.' {
                pending_stop = true;
            } else if is_sentence_terminal(ch) {
                self.end_sentence(&mut span_letters);
            }
            if ch.is_numeric() {
                facts.digits += 1;
            }
            if ch == '|' {
                facts.pipes += 1;
            }
            if ch.is_whitespace() {
                if word.chars > 0 {
                    self.end_word(&word, line, &mut facts);
                    word = Word::default();
                }
            } else {
                word.add(at, ch);
            }
        }
        if pending_stop {
            self.end_sentence(&mut span_letters);
        }
        if word.chars > 0 {
            self.end_word(&word, line, &mut facts);
        }
        self.chars += line_chars;
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            let boilerplate = self
                .boilerplate
                .is_some_and(|table| table.contains(line_hash.finish()));
            self.nonblank_line(trimmed, &facts, boilerplate);
        }
    }

    /// Counts the shape of a nonblank line, trimmed, with the facts its
    /// characters gave and whether it is known boilerplate.
    fn nonblank_line(&mut self, trimmed: &str, facts: &LineFacts, boilerplate: bool) {
        let len: usize = trimmed.chars().map(content_weight).sum();
        if boilerplate {
            self.boilerplate_lines += 1;
            self.boilerplate_chars += len;
        }
        self.nonblank += 1;
        self.nonblank_chars += len;
        if len <= SHORT_LINE {
            self.short_lines += 1;
            self.short_line_chars += len;
        }
        if trimmed
            .trim_end_matches(is_closing)
            .chars()
            .next_back()
            .is_some_and(is_sentence_terminal)
        {
            self.terminal_lines += 1;
        }
        if 2 * facts.digits > len {
            self.numeric_lines += 1;
        }
        if trimmed.starts_with(['-', '*', '•', '·', '|', '>', '›', '»']) {
            self.bullet_lines += 1;
        }
        if facts.pipes >= 2 {
            self.pipe_lines += 1;
        }
        if facts.words == 1 && facts.first_word_is_url {
            self.url_lines += 1;
        }
        if facts.file && facts.date {
            self.listing_lines += 1;
        }
        if is_field_line(trimmed) {
            self.field_lines += 1;
        }
        if facts.separators >= 2 {
            self.separator_lines += 1;
        }
        self.longest_line_letters = self.longest_line_letters.max(facts.letters);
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

    /// Counts the class of `ch` and says whether it is a letter.
    fn classify(&mut self, ch: char) -> bool {
        if ch.is_ascii() {
            match ch {
                'a'..='z' => {
                    self.letter_chars += 1;
                    self.lower += 1;
                    return true;
                }
                'A'..='Z' => {
                    self.letter_chars += 1;
                    self.upper += 1;
                    return true;
                }
                '0'..='9' => self.digits += 1,
                ' ' | '\t' | '\r' => self.spaces += 1,
                '\0'..='\x1f' | '\x7f' => self.controls += 1,
                '$' | '+' | '<' | '=' | '>' | '^' | '`' | '|' | '~' => self.symbols += 1,
                _ => self.punct += 1,
            }
            return false;
        }
        if ch == '\u{fffd}' {
            self.replacements += 1;
        }
        match get_general_category(ch) {
            GeneralCategory::UppercaseLetter | GeneralCategory::TitlecaseLetter => {
                self.letter_chars += 1;
                self.upper += 1;
                return true;
            }
            GeneralCategory::LowercaseLetter => {
                self.letter_chars += 1;
                self.lower += 1;
                return true;
            }
            GeneralCategory::ModifierLetter | GeneralCategory::OtherLetter => {
                self.letter_chars += 1;
                return true;
            }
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
        false
    }

    /// Ends a span at a sentence terminal, counting it when it is long
    /// enough to be a sentence.
    fn end_sentence(&mut self, span_letters: &mut usize) {
        if *span_letters >= SENTENCE_LETTERS {
            self.sentence_letters += *span_letters;
        }
        *span_letters = 0;
    }

    /// Records a finished word of `line` and what it tells of the line.
    fn end_word(&mut self, word: &Word, line: &str, facts: &mut LineFacts) {
        let text = line.get(word.start..word.end).unwrap_or_default();
        self.words += 1;
        self.word_chars += word.chars;
        self.longest_word = self.longest_word.max(word.chars);
        if word.chars >= LONG_WORD {
            self.long_word_chars += word.chars;
            if word.is_encoded() {
                self.base64_chars += word.chars;
            }
        }
        if word.letters > 0 {
            self.alpha_words += 1;
        }
        let is_url = is_url(text);
        if is_url {
            self.url_chars += word.chars;
        } else {
            facts.file |= is_file_name(text);
            facts.date |= is_date(text);
        }
        facts.words += 1;
        if word.chars == 1
            && text.starts_with(['|', '>', '›', '»', '/', '·', '•', '→', '–', '—', '\\'])
        {
            facts.separators += 1;
        }
        if facts.words == 1 {
            facts.first_word_is_url = is_url;
        }
        if self.distinct_words {
            self.workspace.distinct_words.insert(hash_folded(text));
        }
    }

    fn finish(self, signals: &mut Signals) {
        let words = self.words;
        let chars = self.chars;
        let nonblank = self.nonblank;
        let values = [
            (Signal::chars, count(chars)),
            (Signal::words, count(words)),
            (Signal::lines, count(self.lines)),
            (Signal::nonblank_lines, count(nonblank)),
            (Signal::letters, count(self.letters)),
            (Signal::sentence_letters, count(self.sentence_letters)),
            (
                Signal::longest_line_letters,
                count(self.longest_line_letters),
            ),
            (
                Signal::uppercase_share,
                ratio(self.upper, self.upper + self.lower),
            ),
            (
                Signal::sentence_letter_share,
                ratio(self.sentence_letters, self.letters),
            ),
            (Signal::letter_share, ratio(self.letter_chars, chars)),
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
                Signal::listing_line_share,
                ratio(self.listing_lines, nonblank),
            ),
            (Signal::field_line_share, ratio(self.field_lines, nonblank)),
            (
                Signal::separator_line_share,
                ratio(self.separator_lines, nonblank),
            ),
            (
                Signal::boilerplate_line_share,
                ratio(self.boilerplate_lines, nonblank),
            ),
            (
                Signal::boilerplate_char_share,
                ratio(self.boilerplate_chars, self.nonblank_chars),
            ),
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

/// A word being read: its byte span in the line, characters, letters,
/// whether every character so far is in the base64 alphabets, and its
/// counts of ASCII upper case letters, lower case letters, digits and the
/// separators `-` and `_`.
struct Word {
    start: usize,
    end: usize,
    chars: usize,
    letters: usize,
    base64: bool,
    upper: usize,
    lower: usize,
    digits: usize,
    separators: usize,
}

impl Default for Word {
    fn default() -> Word {
        Word {
            start: 0,
            end: 0,
            chars: 0,
            letters: 0,
            base64: true,
            upper: 0,
            lower: 0,
            digits: 0,
            separators: 0,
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
        match ch {
            'A'..='Z' => self.upper += 1,
            'a'..='z' => self.lower += 1,
            '0'..='9' => self.digits += 1,
            '-' | '_' => self.separators += 1,
            _ => {}
        }
    }

    /// Whether the word reads as encoded data: only base64 characters,
    /// mixing upper and lower case letters with digits, and at most one
    /// `-` or `_` in ten characters. Separator rules, slugs, identifiers
    /// and long words do not.
    fn is_encoded(&self) -> bool {
        self.base64
            && self.upper > 0
            && self.lower > 0
            && self.digits > 0
            && 10 * self.separators <= self.chars
    }
}

/// How many Latin letters carry about as much content as `ch`: 3 for a Han
/// ideograph, 2 for a kana or a Hangul syllable, 1 for anything else.
/// Weighted letters and line widths make size thresholds mean the same in
/// scripts that pack more into a character.
fn content_weight(ch: char) -> usize {
    match u32::from(ch) {
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x2_0000..=0x3_FFFF => 3,
        0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9D | 0xAC00..=0xD7A3 => 2,
        _ => 1,
    }
}

/// What the characters and words of a line tell of it.
#[derive(Default)]
struct LineFacts {
    letters: usize,
    /// Words that are a single separator character.
    separators: usize,
    digits: usize,
    pipes: usize,
    words: usize,
    first_word_is_url: bool,
    /// Whether a word is a file or directory name.
    file: bool,
    /// Whether a word is a date.
    date: bool,
}

/// Whether a trimmed line is shaped `label: value`: a label of at most
/// 40 characters with a letter, a colon and a value. A colon that starts
/// `://` belongs to a URL, and one after a digit to a time or ratio.
fn is_field_line(line: &str) -> bool {
    let Some((label, value)) = line.split_once([':', '：']) else {
        return false;
    };
    label.chars().count() <= 40
        && label.chars().any(char::is_alphabetic)
        && !label.ends_with(|c: char| c.is_ascii_digit())
        && !value.starts_with("//")
        && !value.trim().is_empty()
}

/// Whether `word` is a web address: it starts with `http://`, `https://`
/// or `www.` in any case, or is a host name such as `example.com`.
fn is_url(word: &str) -> bool {
    let starts = |prefix: &str| {
        word.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    };
    word.contains('.')
        && (starts("http://") || starts("https://") || starts("www.") || is_host(word))
}

/// Common top-level domains, lower case.
const TOP_LEVEL_DOMAINS: &[&str] = &[
    "app", "asia", "au", "bet", "biz", "br", "ca", "cc", "cf", "club", "cn", "co", "com", "de",
    "es", "eu", "fr", "ga", "gq", "in", "info", "io", "it", "jp", "kr", "me", "ml", "mobi", "name",
    "net", "nl", "online", "org", "pl", "pro", "ru", "shop", "site", "tk", "top", "tv", "uk", "us",
    "vip", "win", "xyz",
];

/// Whether `word`, up to a path and without trailing punctuation, is a host
/// name: two or more labels of ASCII letters, digits and `-` that end in a
/// common top-level domain, such as `example.com` or `NEWS.SITE.CN/a`.
fn is_host(word: &str) -> bool {
    let host = word
        .split('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
    let Some((name, top)) = host.rsplit_once('.') else {
        return false;
    };
    !name.is_empty()
        && name.split('.').all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && TOP_LEVEL_DOMAINS
            .iter()
            .any(|domain| domain.eq_ignore_ascii_case(top))
}

/// Common file extensions, lower case.
const FILE_EXTENSIONS: &[&str] = &[
    "7z", "apk", "asp", "aspx", "avi", "bak", "bin", "bmp", "bz2", "c", "cfg", "conf", "cpp",
    "css", "csv", "dat", "db", "deb", "dll", "dmg", "doc", "docx", "eps", "epub", "exe", "flac",
    "flv", "gif", "gz", "h", "htm", "html", "img", "ini", "iso", "jar", "java", "jpeg", "jpg",
    "js", "json", "jsp", "log", "m4a", "md", "mkv", "mov", "mp3", "mp4", "mpg", "msi", "odp",
    "ods", "odt", "ogg", "pdf", "php", "pl", "png", "ppt", "pptx", "ps", "psd", "py", "rar", "rb",
    "rpm", "rtf", "sh", "sql", "svg", "swf", "tar", "tex", "tgz", "tif", "tiff", "tmp", "torrent",
    "txt", "wav", "webm", "webp", "wma", "wmv", "xls", "xlsx", "xml", "xz", "yaml", "yml", "zip",
];

/// Whether `word` looks like a bare file name with a common extension, such
/// as `data.csv`, or a directory name, such as `docs/`. Abbreviations such
/// as `D.Lgs` and host names such as `example.org` are not.
fn is_file_name(word: &str) -> bool {
    if let Some(name) = word.strip_suffix('/') {
        return name.chars().count() >= 2
            && name
                .chars()
                .all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.'))
            && name.chars().any(char::is_alphabetic);
    }
    let Some((name, extension)) = word.rsplit_once('.') else {
        return false;
    };
    // A path, DOI, address or query, such as `doi.org/10.1016/j.cell`, is
    // not a listed file.
    name.chars().any(char::is_alphanumeric)
        && !name.contains(['/', ':', '=', '?', '@'])
        && FILE_EXTENSIONS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(extension))
}

/// Whether `word` looks like a date: digits, and maybe a month name,
/// in at least three groups split by `-`, `/` or `.`, with a four-digit
/// year, such as `2019-03-04`, `04.03.2019` or `04-Mar-2019`.
fn is_date(word: &str) -> bool {
    let groups = word.split(['-', '/', '.']);
    let mut count = 0;
    let mut year = false;
    for group in groups {
        count += 1;
        if group.is_empty() || group.len() > 4 || !group.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return false;
        }
        year |= group.len() == 4 && group.bytes().all(|b| b.is_ascii_digit());
    }
    count == 3 && year
}

/// Whether `ch` has the Unicode `Sentence_Terminal` property.
fn is_sentence_terminal(ch: char) -> bool {
    if ch.is_ascii() {
        return matches!(ch, '.' | '!' | '?');
    }
    SENTENCE_TERMINALS
        .binary_search_by(|&(first, last)| {
            if last < ch {
                std::cmp::Ordering::Less
            } else if first > ch {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// Whether `ch` closes a quotation or bracket.
fn is_closing(ch: char) -> bool {
    if ch.is_ascii() {
        return matches!(ch, '"' | '\'' | ')' | ']' | '}');
    }
    matches!(
        get_general_category(ch),
        GeneralCategory::ClosePunctuation | GeneralCategory::FinalPunctuation
    )
}

/// Writes `text` into `folded` as code points, folded to lower case, with
/// each run of whitespace as one space.
fn fold(text: &str, folded: &mut Vec<u32>) {
    folded.clear();
    let mut space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            space = true;
            continue;
        }
        if space && !folded.is_empty() {
            folded.push(u32::from(' '));
        }
        space = false;
        if ch.is_ascii() {
            folded.push(u32::from(ch.to_ascii_lowercase()));
        } else {
            folded.extend(ch.to_lowercase().map(u32::from));
        }
    }
}

/// The share of the folded text covered by `length`-character spans that
/// occur more than once. Spans are hashed with a rolling hash, and one in
/// [`SPAN_SAMPLING`] is kept, chosen by its hash.
fn dup_span_share(workspace: &mut Workspace, length: usize) -> f64 {
    const BASE: u64 = 0x100_0000_01b3;
    let Workspace {
        folded,
        spans,
        span_counts,
        ..
    } = workspace;
    spans.clear();
    span_counts.clear();
    if folded.len() < length {
        return 0.0;
    }
    let mut top = 1u64;
    for _ in 1..length {
        top = top.wrapping_mul(BASE);
    }
    let mut hash = 0u64;
    for (end, &ch) in folded.iter().enumerate() {
        if end >= length {
            let gone = folded.get(end - length).copied().unwrap_or(0);
            hash = hash.wrapping_sub(u64::from(gone).wrapping_mul(top));
        }
        hash = hash.wrapping_mul(BASE).wrapping_add(u64::from(ch));
        if end + 1 >= length {
            let mixed = hash.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            if (mixed >> 32).is_multiple_of(SPAN_SAMPLING) {
                spans.push((mixed, end + 1 - length));
                *span_counts.entry(mixed).or_insert(0) += 1;
            }
        }
    }
    // The spans are in order of their start, so the covered characters
    // are counted as a union of intervals.
    let mut covered = 0;
    let mut covered_to = 0;
    for &(hash, start) in spans.iter() {
        if span_counts.get(&hash).is_some_and(|&count| count > 1) {
            let end = start + length;
            covered += end - covered_to.max(start);
            covered_to = end;
        }
    }
    ratio(covered, folded.len())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(text: &str) -> Signals {
        let meter = Meter::new(Signal::ALL.iter().copied(), 0.0);
        let mut workspace = Workspace::new();
        let mut signals = Signals::default();
        meter.first_tier(text, &mut workspace, &mut signals);
        Meter::second_tier(text, &mut workspace, &mut signals);
        signals
    }

    #[test]
    fn skips_the_parts_no_measured_signal_reads() {
        let text = "Index of /pub\nSkip to content\nlogin login";
        let full = measure(text);
        assert_eq!(full.get(Signal::phrase_index_of), 1.0);
        assert!(full.get(Signal::boilerplate_line_share) > 0.0);
        assert!(full.get(Signal::unique_word_ratio) > 0.0);

        let meter = Meter::new([Signal::letters, Signal::lines], 0.0);
        let mut workspace = Workspace::new();
        let mut signals = Signals::default();
        meter.first_tier(text, &mut workspace, &mut signals);
        assert_eq!(signals.get(Signal::phrase_index_of), 0.0);
        assert_eq!(signals.get(Signal::boilerplate_line_share), 0.0);
        assert_eq!(signals.get(Signal::unique_word_ratio), 0.0);
        assert_eq!(signals.get(Signal::letters), full.get(Signal::letters));
        assert_eq!(signals.get(Signal::lines), full.get(Signal::lines));
    }

    #[test]
    fn finds_sentences_in_every_script() {
        for text in [
            "The committee approved the budget.",
            "委員会は本日の会合で来年度の予算案を全会一致で承認した。",
            "समिति ने आज की बैठक में अगले वर्ष का बजट स्वीकार किया।",
            "کمیٹی نے آج کے اجلاس میں اگلے سال کا بجٹ منظور کیا۔",
        ] {
            let signals = measure(text);
            assert!(signals.get(Signal::sentence_letters) >= 15.0, "{text}");
            assert!(
                (signals.get(Signal::terminal_punct_line_share) - 1.0).abs() < 1e-9,
                "{text}"
            );
        }
    }

    #[test]
    fn titles_and_short_items_are_not_sentences() {
        for text in [
            "Home\nAbout us\nContact",
            "Annual Report 2019",
            "Login.",
            "Version 3.5 of U.S. law",
        ] {
            assert!(measure(text).get(Signal::sentence_letters) < 1.0, "{text}");
        }
    }

    #[test]
    fn a_full_stop_inside_a_number_does_not_end_a_sentence() {
        // One span: the full stop of `3.5` does not split it.
        let signals = measure("The new release raises the limit to 3.5 megabytes.");
        assert!((signals.get(Signal::sentence_letter_share) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_closing_quote_after_the_terminal_still_ends_the_line() {
        assert!(
            (measure("He said “we are done.”").get(Signal::terminal_punct_line_share) - 1.0).abs()
                < 1e-9
        );
    }

    #[test]
    fn finds_listing_lines() {
        let listing = "Name Last modified Size\nreadme.txt 2019-03-04 12:10 1.2K\ndocs/ 04-Mar-2019 08:00 -\nIndex";
        assert!((measure(listing).get(Signal::listing_line_share) - 0.5).abs() < 1e-9);
        assert!(measure("Version 1.2.3 shipped on 2019.").get(Signal::listing_line_share) < 1e-9);
        let reference = "Smith J. Cells. doi.org/10.1016/j.cell 2019-03-04\nJones K. https://x.org/a.pdf 2020-01-02";
        assert!(measure(reference).get(Signal::listing_line_share) < 1e-9);
    }

    #[test]
    fn abbreviations_and_hosts_are_not_listed_files() {
        let court = "Sentenza dott.ssa Rossi 28.08.1997 D.LGS 165\nSb.NS 3/1998 14.05.1998 P.IVA\nwww.comune.it 2019-03-04 C/ 1/";
        assert!(measure(court).get(Signal::listing_line_share) < 1e-9);
        let files = "IMG_0042.JPG 2019-03-04\nreport-2020.pdf 2020-01-02";
        assert!((measure(files).get(Signal::listing_line_share) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn only_mixed_base64_words_read_as_encoded() {
        let blob = "iQEVAwUBNcXksFtyvjBngdwTAQEWvwgAro4MSqSpYU1I7doTLWtk1G8e+W6tpyZV";
        assert!(measure(blob).get(Signal::base64_share) > 0.99);
        for word in [
            "------------------------------------------------------------",
            "Sweetheart-Long-Gold-Sequin-Celebrity-Dresses-with-Train-2895-b-1-1378820180",
            "HKEY_LOCAL_MACHINESYSTEMCurrentControlSetControlStorageDevicePolicies",
            "Taumatawhakatangihangakoauauotamateaturipukakapikimaungahoronukupokaiwhenuakitanatahu",
        ] {
            assert!(measure(word).get(Signal::base64_share) < 1e-9, "{word}");
        }
    }

    #[test]
    fn repeated_spans_in_any_script() {
        let unique = measure(
            "Every sentence here is different from the one that came before it, word by word.",
        );
        assert!(unique.get(Signal::dup_20char_share) < 1e-9);
        let english = measure(&"cheap flights to paris today ".repeat(10));
        assert!(english.get(Signal::dup_20char_share) > 0.8);
        let japanese = measure(&"格安航空券を今すぐ予約してください。".repeat(10));
        assert!(japanese.get(Signal::dup_20char_share) > 0.8);
    }

    #[test]
    fn finds_field_lines_in_any_script() {
        let record = "Thông tin điểm mỏ\nTên mỏ: Khe Mây\nQuy mô: Đ\n著者：山田太郎\nSee https://example.org\nAt 12:10";
        assert!((measure(record).get(Signal::field_line_share) - 3.0 / 6.0).abs() < 1e-9);
    }

    #[test]
    fn finds_separator_lines() {
        let text =
            "Home › Docs › Install\nHome | About | Contact\nA well-known – and long – story.";
        assert!((measure(text).get(Signal::separator_line_share) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn measures_case_and_the_longest_line() {
        let signals = measure("ANNUAL REPORT\nshort one\n委員会");
        assert!((signals.get(Signal::uppercase_share) - 12.0 / 20.0).abs() < 1e-9);
        assert!((signals.get(Signal::longest_line_letters) - 12.0).abs() < 1e-9);
    }

    #[test]
    fn weights_letters_by_content() {
        // Five Han ideographs carry about as much as fifteen Latin letters.
        let chinese = measure("委员会批准。");
        assert!((chinese.get(Signal::letters) - 15.0).abs() < 1e-9);
        assert!((chinese.get(Signal::sentence_letters) - 15.0).abs() < 1e-9);
        assert!((chinese.get(Signal::letter_share) - 5.0 / 6.0).abs() < 1e-9);
        let korean = measure("위원회");
        assert!((korean.get(Signal::letters) - 6.0).abs() < 1e-9);
    }

    #[test]
    fn finds_web_addresses_in_any_case() {
        let hosts = measure("WWW.1234AB.COM\n5678cd.net\nexample.org/page\nNode.js");
        assert!((hosts.get(Signal::url_line_share) - 0.75).abs() < 1e-9);
        let prose = measure("Built with Node.js, it ran on 3.5 GHz.");
        assert!(prose.get(Signal::url_share) < 1e-9);
    }
}
