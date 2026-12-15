//! Measures the engine's single-core throughput on a file of documents.
//!
//! Usage: `throughput DOCUMENTS.jsonl [RULES.toml]`
//!
//! Each line of the documents file is a JSON object with a `text` field.
//! The documents are loaded into memory first, so the timings cover the
//! engine only. The tool times `measure` (every signal), and with a rule
//! set also `check` and `explain`, each over the whole file on one thread,
//! and prints documents and megabytes per second and the share of
//! documents found junk.

use std::process::ExitCode;
use std::time::Instant;

use junkfilter::{Filter, Measurer, Workspace};

fn main() -> ExitCode {
    match run() {
        Ok(report) => {
            #[allow(clippy::print_stdout, reason = "the report is the tool's output")]
            {
                print!("{report}");
            }
            ExitCode::SUCCESS
        }
        Err(message) => {
            #[allow(clippy::print_stderr, reason = "errors go to standard error")]
            {
                eprintln!("throughput: {message}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<String, String> {
    let mut args = std::env::args().skip(1);
    let documents = args
        .next()
        .ok_or("usage: throughput DOCUMENTS.jsonl [RULES.toml]")?;
    let texts = load(&documents)?;
    let bytes: usize = texts.iter().map(String::len).sum();
    let mut report = format!("{} documents, {:.1} MB\n", texts.len(), megabytes(bytes));
    let mut workspace = Workspace::new();

    let measurer = Measurer::new();
    let seconds = time(|| {
        for text in &texts {
            std::hint::black_box(measurer.measure(text, &mut workspace));
        }
    });
    report += &line("measure", texts.len(), bytes, seconds, None);

    if let Some(rules) = args.next() {
        let config =
            std::fs::read_to_string(&rules).map_err(|error| format!("{rules}: {error}"))?;
        let filter = Filter::new(&config).map_err(|error| format!("{rules}: {error}"))?;
        let mut junk = 0;
        let seconds = time(|| {
            junk = texts
                .iter()
                .filter(|text| filter.check(text, &mut workspace))
                .count();
        });
        report += &line("check", texts.len(), bytes, seconds, Some(junk));
        let mut junk = 0;
        let seconds = time(|| {
            junk = texts
                .iter()
                .filter(|text| !filter.explain(text, &mut workspace).is_empty())
                .count();
        });
        report += &line("explain", texts.len(), bytes, seconds, Some(junk));
    }
    Ok(report)
}

fn load(path: &str) -> Result<Vec<String>, String> {
    let content = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    content
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(number, line)| {
            let value: serde_json::Value = serde_json::from_str(line)
                .map_err(|error| format!("{path}:{}: {error}", number + 1))?;
            value
                .get("text")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("{path}:{}: no string field `text`", number + 1))
        })
        .collect()
}

fn time(work: impl FnOnce()) -> f64 {
    let start = Instant::now();
    work();
    start.elapsed().as_secs_f64()
}

#[allow(clippy::cast_precision_loss)]
fn megabytes(bytes: usize) -> f64 {
    bytes as f64 / 1e6
}

#[allow(clippy::cast_precision_loss)]
fn line(name: &str, documents: usize, bytes: usize, seconds: f64, junk: Option<usize>) -> String {
    let junk = junk.map_or(String::new(), |junk| {
        format!(
            ", {:.2}% junk",
            100.0 * junk as f64 / documents.max(1) as f64
        )
    });
    format!(
        "{name:8} {:>10.0} docs/s {:>8.1} MB/s{junk}\n",
        documents as f64 / seconds,
        megabytes(bytes) / seconds
    )
}
