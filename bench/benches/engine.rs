//! Benchmarks of the engine on a fixed mix of synthetic documents.
//!
//! The documents are generated from a seeded generator, so every run
//! measures the same text. The mix covers the kinds of documents a filter
//! sees on web text: prose in several scripts, short and long, and the junk
//! that rules and the model remove (listings, login pages, encoded blobs,
//! lists of names, error pages, boilerplate). Each benchmark reuses one
//! [`Workspace`], as callers do across a batch.

use std::fmt::Write;
use std::sync::LazyLock;

use divan::{Bencher, black_box};
use junkfilter::{DEFAULT_CONFIG, Filter, Measurer, Workspace};

fn main() {
    divan::main();
}

/// Rules over first-tier signals only, the shape of a hand-written
/// configuration without a model.
const RULES: &str = r#"
[[rules]]
name = "tiny"
when = ["words < 3"]

[[rules]]
name = "file-index"
when = ["phrase_index_of >= 1"]

[[rules]]
name = "encoded-blob"
when = ["base64_share > 0.5"]

[[rules]]
name = "repeated"
when = ["dup_50char_share > 0.8"]
"#;

static DEFAULT_FILTER: LazyLock<Filter> = LazyLock::new(|| filter(DEFAULT_CONFIG));
static PDF_FILTER: LazyLock<Filter> = LazyLock::new(|| {
    #[allow(clippy::expect_used, reason = "the default model has a pdf threshold")]
    filter(DEFAULT_CONFIG)
        .with_family("pdf")
        .expect("pdf family")
});
static RULES_FILTER: LazyLock<Filter> = LazyLock::new(|| filter(RULES));

fn filter(config: &str) -> Filter {
    #[allow(clippy::expect_used, reason = "the benchmark configurations are valid")]
    Filter::new(config).expect("valid configuration")
}

/// The kinds of documents in the mix.
#[derive(Clone, Copy, Debug)]
enum Kind {
    ArticleEn,
    ArticleRu,
    ArticleZh,
    LongArticle,
    PdfText,
    Forum,
    DirectoryListing,
    LoginPage,
    Base64Blob,
    DomainList,
    NotFound,
}

const KINDS: [Kind; 11] = [
    Kind::ArticleEn,
    Kind::ArticleRu,
    Kind::ArticleZh,
    Kind::LongArticle,
    Kind::PdfText,
    Kind::Forum,
    Kind::DirectoryListing,
    Kind::LoginPage,
    Kind::Base64Blob,
    Kind::DomainList,
    Kind::NotFound,
];

/// Documents of each kind in the mix: prose outnumbers junk, as on the
/// web after cheap deduplication.
fn copies(kind: Kind) -> u64 {
    match kind {
        Kind::ArticleEn => 8,
        Kind::ArticleRu | Kind::ArticleZh | Kind::Forum | Kind::PdfText => 3,
        Kind::LongArticle => 1,
        _ => 2,
    }
}

/// The whole mix, about 150 KB.
static CORPUS: LazyLock<Vec<String>> = LazyLock::new(|| {
    KINDS
        .iter()
        .flat_map(|&kind| (0..copies(kind)).map(move |seed| document(kind, seed)))
        .collect()
});

/// The first document of each kind, for the per-kind benchmarks.
static SAMPLES: LazyLock<Vec<String>> =
    LazyLock::new(|| KINDS.iter().map(|&kind| document(kind, 0)).collect());

fn sample(kind: Kind) -> &'static str {
    let index = KINDS
        .iter()
        .position(|&other| std::mem::discriminant(&other) == std::mem::discriminant(&kind))
        .unwrap_or(0);
    SAMPLES.get(index).map_or("", String::as_str)
}

/// Parsing the default configuration, which every new `Filter()` pays.
#[divan::bench]
fn new_default_filter() -> Filter {
    filter(black_box(DEFAULT_CONFIG))
}

/// `check` with the default model over the whole mix.
#[divan::bench]
fn check_default(bencher: Bencher) {
    run_corpus(bencher, |text, workspace| {
        DEFAULT_FILTER.check(text, workspace)
    });
}

/// `check` with the default model at the `pdf` threshold over the whole mix.
#[divan::bench]
fn check_default_pdf(bencher: Bencher) {
    run_corpus(bencher, |text, workspace| PDF_FILTER.check(text, workspace));
}

/// `check` with rules only over the whole mix.
#[divan::bench]
fn check_rules(bencher: Bencher) {
    run_corpus(bencher, |text, workspace| {
        RULES_FILTER.check(text, workspace)
    });
}

/// `explain` with the default model over the whole mix.
#[divan::bench]
fn explain_default(bencher: Bencher) {
    run_corpus(bencher, |text, workspace| {
        DEFAULT_FILTER.explain(text, workspace)
    });
}

/// Every signal of every document of the mix, as `junkfilter.measure` does.
#[divan::bench]
fn measure_all(bencher: Bencher) {
    let measurer = Measurer::new();
    run_corpus(bencher, |text, workspace| measurer.measure(text, workspace));
}

/// `check` with the default model on one document of each kind.
#[divan::bench(args = KINDS)]
fn check_document(bencher: Bencher, kind: Kind) {
    let text = sample(kind);
    let filter = &*DEFAULT_FILTER;
    let mut workspace = Workspace::new();
    bencher.bench_local(|| filter.check(black_box(text), &mut workspace));
}

fn run_corpus<T>(bencher: Bencher, each: impl Fn(&str, &mut Workspace) -> T) {
    let corpus = &*CORPUS;
    LazyLock::force(&DEFAULT_FILTER);
    LazyLock::force(&PDF_FILTER);
    LazyLock::force(&RULES_FILTER);
    let mut workspace = Workspace::new();
    bencher.bench_local(|| {
        for text in corpus {
            black_box(each(black_box(text), &mut workspace));
        }
    });
}

/// A small seeded generator (xorshift64*), so documents are the same on
/// every run and platform.
struct Rng(u64);

impl Rng {
    fn new(kind: Kind, seed: u64) -> Rng {
        Rng((kind as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((seed + 1) * 0x2545_F491))
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).unwrap_or(0)
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items.get(self.below(items.len())).copied().unwrap_or("")
    }
}

const EN_WORDS: &[&str] = &[
    "the",
    "of",
    "and",
    "to",
    "in",
    "a",
    "is",
    "that",
    "for",
    "it",
    "was",
    "on",
    "with",
    "as",
    "by",
    "at",
    "from",
    "this",
    "which",
    "be",
    "were",
    "are",
    "have",
    "has",
    "not",
    "their",
    "council",
    "river",
    "budget",
    "school",
    "library",
    "research",
    "village",
    "season",
    "report",
    "students",
    "farmers",
    "museum",
    "bridge",
    "election",
    "harvest",
    "engine",
    "network",
    "doctors",
    "weather",
    "market",
    "history",
    "station",
    "community",
    "project",
    "families",
    "approved",
    "described",
    "opened",
    "studied",
    "reported",
    "measured",
    "built",
    "visited",
    "remained",
    "local",
    "annual",
    "public",
    "northern",
    "early",
    "several",
    "small",
    "new",
];

const RU_WORDS: &[&str] = &[
    "и",
    "в",
    "на",
    "с",
    "по",
    "что",
    "для",
    "это",
    "был",
    "года",
    "город",
    "школа",
    "река",
    "совет",
    "бюджет",
    "жители",
    "музей",
    "мост",
    "урожай",
    "история",
    "станция",
    "проект",
    "исследование",
    "библиотека",
    "открыли",
    "описали",
    "построили",
    "изучали",
    "местные",
    "новый",
    "северный",
    "ежегодный",
    "несколько",
    "крупный",
    "весной",
    "осенью",
];

const ZH_PHRASES: &[&str] = &[
    "市政府",
    "今年",
    "图书馆",
    "学校",
    "研究人员",
    "河流",
    "预算",
    "村民",
    "博物馆",
    "桥梁",
    "选举",
    "收成",
    "发动机",
    "网络",
    "医生",
    "天气",
    "市场",
    "历史",
    "车站",
    "社区",
    "项目",
    "家庭",
    "批准了",
    "描述了",
    "开放了",
    "研究了",
    "报告了",
    "测量了",
    "建造了",
    "访问了",
    "当地的",
    "每年的",
    "公共",
    "北方",
    "早期",
    "几个",
    "小型",
    "新的",
    "的",
    "在",
    "和",
];

const FILE_EXTENSIONS: &[&str] = &["tar.gz", "zip", "txt", "csv", "pdf", "iso", "deb", "json"];

const BOILERPLATE: &[&str] = &[
    "Skip to content",
    "Leave a Reply",
    "Share this:",
    "Like this:",
    "Related",
    "Posted in Uncategorized",
    "Search for:",
    "Recent Posts",
    "Archives",
    "Categories",
    "Meta",
    "Log in",
    "Proudly powered by WordPress",
];

fn document(kind: Kind, seed: u64) -> String {
    let mut rng = Rng::new(kind, seed);
    match kind {
        Kind::ArticleEn => article(&mut rng, EN_WORDS, " ", ". ", 6),
        Kind::ArticleRu => article(&mut rng, RU_WORDS, " ", ". ", 5),
        Kind::ArticleZh => article(&mut rng, ZH_PHRASES, "", "。", 5),
        Kind::LongArticle => article(&mut rng, EN_WORDS, " ", ". ", 90),
        Kind::PdfText => pdf_text(&mut rng),
        Kind::Forum => forum(&mut rng),
        Kind::DirectoryListing => directory_listing(&mut rng),
        Kind::LoginPage => login_page(&mut rng),
        Kind::Base64Blob => base64_blob(&mut rng),
        Kind::DomainList => domain_list(&mut rng),
        Kind::NotFound => not_found(&mut rng),
    }
}

fn sentence(rng: &mut Rng, words: &[&str], space: &str, stop: &str, out: &mut String) {
    let count = 6 + rng.below(18);
    for index in 0..count {
        let word = rng.pick(words);
        if index == 0 {
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                out.extend(first.to_uppercase());
                out.push_str(chars.as_str());
            }
        } else {
            out.push_str(space);
            if rng.below(40) == 0 {
                let _ = write!(out, "{}{space}", 1900 + rng.below(125));
            }
            out.push_str(word);
        }
        if index + 1 < count && rng.below(12) == 0 {
            out.push(if stop == "。" { '，' } else { ',' });
        }
    }
    out.push_str(stop);
}

fn article(rng: &mut Rng, words: &[&str], space: &str, stop: &str, paragraphs: usize) -> String {
    let mut out = String::new();
    for _ in 0..5 {
        out.push_str(rng.pick(words));
        out.push_str(space);
    }
    out.push('\n');
    for _ in 0..paragraphs {
        out.push('\n');
        for _ in 0..3 + rng.below(5) {
            sentence(rng, words, space, stop, &mut out);
        }
        out.push('\n');
    }
    out
}

fn pdf_text(rng: &mut Rng) -> String {
    let mut out = String::new();
    for page in 1..=3 {
        for _ in 0..25 {
            let mut line = String::new();
            while line.len() < 70 {
                line.push_str(rng.pick(EN_WORDS));
                line.push(' ');
            }
            if rng.below(6) == 0 {
                line.push_str("analy-");
            } else if rng.below(5) == 0 {
                line.pop();
                line.push('.');
            }
            out.push_str(line.trim_end());
            out.push('\n');
        }
        for _ in 0..4 {
            let _ = writeln!(
                out,
                "{:<12} {:>5}.{:02} {:>5}.{:02} {:>6}",
                rng.pick(EN_WORDS),
                rng.below(100),
                rng.below(100),
                rng.below(100),
                rng.below(100),
                rng.below(999)
            );
        }
        let _ = writeln!(out, "\n{page}\n");
    }
    out
}

fn forum(rng: &mut Rng) -> String {
    let mut out = String::new();
    for line in BOILERPLATE.iter().take(4) {
        out.push_str(line);
        out.push('\n');
    }
    for _ in 0..4 {
        let _ = writeln!(
            out,
            "\n{} on March {}, 2023 at {}:{:02} pm said:",
            rng.pick(EN_WORDS),
            1 + rng.below(28),
            1 + rng.below(12),
            rng.below(60)
        );
        for _ in 0..=rng.below(3) {
            sentence(rng, EN_WORDS, " ", ". ", &mut out);
        }
        out.push_str("\nReply\n");
    }
    for line in BOILERPLATE.iter().skip(4) {
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn directory_listing(rng: &mut Rng) -> String {
    let mut out = String::from("Index of /pub/releases\n\nName Last modified Size Description\n");
    out.push_str("Parent Directory -\n");
    for _ in 0..60 {
        let _ = writeln!(
            out,
            "{}-{}.{}.{}.{} 20{:02}-{:02}-{:02} {:02}:{:02} {}K",
            rng.pick(EN_WORDS),
            rng.below(4),
            rng.below(20),
            rng.below(10),
            rng.pick(FILE_EXTENSIONS),
            10 + rng.below(15),
            1 + rng.below(12),
            1 + rng.below(28),
            rng.below(24),
            rng.below(60),
            rng.below(90_000)
        );
    }
    out
}

fn token(rng: &mut Rng, len: usize) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    (0..len)
        .map(|_| {
            char::from(
                ALPHABET
                    .get(rng.below(ALPHABET.len()))
                    .copied()
                    .unwrap_or(b'a'),
            )
        })
        .collect()
}

fn login_page(rng: &mut Rng) -> String {
    let mut out = String::from("Sign in\nUsername\nPassword\nRemember me\nForgot your password?\n");
    for _ in 0..12 {
        let name = token(rng, 8);
        let len = 40 + rng.below(40);
        let value = token(rng, len);
        let _ = writeln!(out, "{name}={value}");
    }
    out.push_str("Log in\nCreate an account\nPrivacy Policy | Terms of Use | Cookies\n");
    out
}

fn base64_blob(rng: &mut Rng) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::from("data:image/png;base64,");
    for _ in 0..40 {
        out.extend((0..76).map(|_| {
            char::from(
                ALPHABET
                    .get(rng.below(ALPHABET.len()))
                    .copied()
                    .unwrap_or(b'A'),
            )
        }));
        out.push('\n');
    }
    out.push_str("==\n");
    out
}

fn domain_list(rng: &mut Rng) -> String {
    let mut out = String::new();
    for _ in 0..150 {
        let _ = writeln!(
            out,
            "WWW.{}{}{}.COM",
            rng.pick(EN_WORDS).to_uppercase(),
            rng.below(1000),
            rng.pick(EN_WORDS).to_uppercase()
        );
    }
    out
}

fn not_found(rng: &mut Rng) -> String {
    format!(
        "404 Not Found\nThe requested URL /{}/{}.html was not found on this server.\n",
        rng.pick(EN_WORDS),
        token(rng, 12)
    )
}
