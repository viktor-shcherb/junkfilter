//! Benchmarks of the engine on the benchmark set, run continuously.
//!
//! Each file of the set is checked with the threshold of its source
//! family, explained and measured as a whole, with a workspace that
//! earlier documents have grown, as callers reuse one across a batch.
//! Single documents measure the fixed cost of one call.

use std::sync::LazyLock;

use divan::{Bencher, black_box};
use junkfilter::{DEFAULT_CONFIG, Filter, Measurer, Workspace};
use junkfilter_bench::{DocumentFile, benchmark_set};

fn main() {
    divan::main();
}

/// Rules over first-tier signals and one second-tier signal, the shape of
/// a hand-written configuration without a model.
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

#[allow(
    clippy::expect_used,
    reason = "the benchmark set is part of the repository"
)]
static SET: LazyLock<Vec<DocumentFile>> =
    LazyLock::new(|| benchmark_set().expect("the benchmark set reads"));

/// The default configuration deciding with each family's threshold.
static FILTERS: LazyLock<Vec<(String, Filter)>> = LazyLock::new(|| {
    let mut families: Vec<String> = SET.iter().map(|file| file.family.clone()).collect();
    families.sort();
    families.dedup();
    families
        .into_iter()
        .map(|family| {
            #[allow(
                clippy::expect_used,
                reason = "the default model has every family of the set"
            )]
            let filter = filter(DEFAULT_CONFIG)
                .with_family(&family)
                .expect("a threshold for the family");
            (family, filter)
        })
        .collect()
});

static RULES_FILTER: LazyLock<Filter> = LazyLock::new(|| filter(RULES));

fn filter(config: &str) -> Filter {
    #[allow(clippy::expect_used, reason = "the benchmark configurations are valid")]
    Filter::new(config).expect("valid configuration")
}

/// The names of the files of the set, such as `web/typical.jsonl`.
fn files() -> Vec<&'static str> {
    SET.iter().map(|file| file.name.as_str()).collect()
}

fn file(name: &str) -> &'static DocumentFile {
    #[allow(clippy::expect_used, reason = "names come from the set")]
    SET.iter()
        .find(|file| file.name == name)
        .expect("a file of the set")
}

fn family_filter(family: &str) -> &'static Filter {
    #[allow(clippy::expect_used, reason = "every family of the set has a filter")]
    FILTERS
        .iter()
        .find(|(name, _)| name == family)
        .map(|(_, filter)| filter)
        .expect("a filter for the family")
}

/// The first document of a file: `web/short.jsonl` holds short pages and
/// `web/typical.jsonl` typical ones.
fn first(name: &str) -> &'static str {
    file(name).documents.first().map_or("", String::as_str)
}

/// Parsing the default configuration, which every new `Filter()` pays.
#[divan::bench]
fn parse_default_config() -> Filter {
    filter(black_box(DEFAULT_CONFIG))
}

/// `check` with the default model at the file's family threshold.
#[divan::bench(args = files())]
fn check_file(bencher: Bencher, name: &str) {
    let file = file(name);
    let filter = family_filter(&file.family);
    run_file(bencher, file, |text, workspace| {
        filter.check(text, workspace)
    });
}

/// `explain` with the default model.
#[divan::bench(args = files())]
fn explain_file(bencher: Bencher, name: &str) {
    let file = file(name);
    let filter = family_filter(&file.family);
    run_file(bencher, file, |text, workspace| {
        filter.explain(text, workspace)
    });
}

/// Every signal of every document, as `junkfilter.measure` does.
#[divan::bench(args = files())]
fn measure_file(bencher: Bencher, name: &str) {
    let measurer = Measurer::new();
    run_file(bencher, file(name), |text, workspace| {
        measurer.measure(text, workspace)
    });
}

/// `check` with rules only, which measures the second tier for every
/// document no first-tier rule removes.
#[divan::bench(args = files())]
fn check_rules_file(bencher: Bencher, name: &str) {
    let filter = &*RULES_FILTER;
    run_file(bencher, file(name), |text, workspace| {
        filter.check(text, workspace)
    });
}

/// The fixed cost of one call: `check` on one short page.
#[divan::bench]
fn check_short_page(bencher: Bencher) {
    run_one(bencher, first("web/short.jsonl"), Workspace::new());
}

/// `check` on one typical page.
#[divan::bench]
fn check_typical_page(bencher: Bencher) {
    run_one(bencher, first("web/typical.jsonl"), Workspace::new());
}

/// `check` on one typical page with a new workspace, which grows its
/// buffers.
#[divan::bench]
fn check_typical_page_fresh_workspace(bencher: Bencher) {
    let text = first("web/typical.jsonl");
    let filter = family_filter("web");
    bencher.bench_local(|| filter.check(black_box(text), &mut Workspace::new()));
}

fn run_one(bencher: Bencher, text: &'static str, mut workspace: Workspace) {
    let filter = family_filter("web");
    bencher.bench_local(|| filter.check(black_box(text), &mut workspace));
}

fn run_file<T>(bencher: Bencher, file: &DocumentFile, each: impl Fn(&str, &mut Workspace) -> T) {
    let mut workspace = Workspace::new();
    for text in &file.documents {
        black_box(each(text, &mut workspace));
    }
    bencher.bench_local(|| {
        for text in &file.documents {
            black_box(each(black_box(text), &mut workspace));
        }
    });
}
