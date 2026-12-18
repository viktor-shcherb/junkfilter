//! `cargo xtask throughput`: the documents per second that the project
//! publishes, and the speed sentence of the README made from them.
//!
//! The measurement runs in continuous integration on a GitHub-hosted
//! runner: the benchmark driver, built in release mode, runs each call on
//! each file of the benchmark set in several runs, and so does the
//! installed wheel through its batch calls. The result is a small JSON
//! file with the median and the slowest and fastest run of each file and
//! call, and of the whole set, and a Markdown table for the job summary.
//! A release commits the file of the commit it releases as
//! `bench/throughput.json`, and the README states its figures.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::bench::{self, DOCUMENTS, git, grouped, megabytes, short};
use crate::{Error, root};

/// The runs of each measurement, unless `--runs` says otherwise.
const RUNS: usize = 5;
/// The committed measurement that the README states.
const FILE: &str = "bench/throughput.json";
const README: &str = "README.md";
const SPEED_START: &str = "<!-- speed:start -->";
const SPEED_END: &str = "<!-- speed:end -->";
/// The section of the documentation that explains the published figures.
const DOCUMENT: &str = "docs/benchmarks.md#throughput";
/// The file entry of the whole benchmark set.
const WHOLE_SET: &str = "all";
/// The files of typical documents: real web pages drawn at random, of
/// which the input of junkfilter is mostly made.
const TYPICAL: [&str; 2] = ["web/typical.jsonl", "web/multilingual.jsonl"];

const USAGE: &str = "\
usage: cargo xtask throughput [--runs <n>] [--python <interpreter>] [--runner <label>]
                              [--output <file>] [--summary <file>]
       cargo xtask throughput --readme";

/// A measurement of the benchmark set.
#[derive(Debug, Serialize, Deserialize)]
pub struct Throughput {
    /// The commit measured.
    pub commit: String,
    /// The day of the measurement, `YYYY-MM-DD` in UTC.
    pub date: String,
    /// The machine: the kind of runner and its processor.
    pub runner: String,
    pub runs: usize,
    pub measures: Vec<Rate>,
}

/// Documents per second of one call on one file, or on the whole set.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rate {
    /// `rust` for the core, `python` for the installed wheel.
    pub engine: String,
    /// The call: `check`, `explain` or `measure`.
    pub call: String,
    /// The file name, or `all` for the whole benchmark set.
    pub file: String,
    pub documents: u32,
    pub bytes: u64,
    /// The median of the runs.
    pub median: f64,
    /// The slowest run.
    pub low: f64,
    /// The fastest run.
    pub high: f64,
}

/// The time of one pass over a file in each run.
struct Timing {
    engine: &'static str,
    call: String,
    file: String,
    documents: u32,
    bytes: u64,
    seconds: Vec<f64>,
}

pub fn run(arguments: &[String]) -> Result<(), Error> {
    if let [flag] = arguments
        && flag == "--readme"
    {
        return update_readme();
    }
    let mut runs = RUNS;
    let mut python = None;
    let mut runner = String::from("this machine");
    let mut output = root().join("target/throughput.json");
    let mut summary = None;
    let mut rest = arguments.iter();
    while let Some(flag) = rest.next() {
        let value = rest.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--runs" => runs = value.parse().map_err(|_| USAGE)?,
            "--python" => python = Some(value.clone()),
            "--runner" => runner.clone_from(value),
            "--output" => output = value.into(),
            "--summary" => summary = Some(value.clone()),
            _ => return Err(USAGE.into()),
        }
    }
    if runs == 0 {
        return Err(USAGE.into());
    }
    let root = root();
    let documents = root.join(DOCUMENTS);
    let driver = bench::build_driver()?;
    let mut timings = rust_timings(&driver, &documents, runs)?;
    if let Some(python) = &python {
        timings.extend(python_timings(python, &documents, runs)?);
    }
    let throughput = Throughput {
        commit: git(&root, &["rev-parse", "HEAD"])?,
        date: today(),
        runner: with_processor(&runner),
        runs,
        measures: rates(&timings),
    };
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&output, serde_json::to_string_pretty(&throughput)? + "\n")?;
    let table = markdown(&throughput);
    print!("{table}");
    if let Some(summary) = summary {
        let mut text = fs::read_to_string(&summary).unwrap_or_default();
        text.push_str(&table);
        fs::write(summary, text)?;
    }
    Ok(())
}

/// The driver's best time of one pass over each file with each call, in
/// each of `runs` runs of the driver.
fn rust_timings(driver: &Path, documents: &Path, runs: usize) -> Result<Vec<Timing>, Error> {
    let mut timings: Vec<Timing> = Vec::new();
    for _ in 0..runs {
        for (cell, measure) in bench::wall_clock(driver, documents)? {
            match timings
                .iter_mut()
                .find(|timing| timing.file == cell.file && timing.call == cell.call)
            {
                Some(timing) => timing.seconds.push(measure.value),
                None => timings.push(Timing {
                    engine: "rust",
                    call: cell.call,
                    file: cell.file,
                    documents: measure.documents,
                    bytes: measure.bytes,
                    seconds: vec![measure.value],
                }),
            }
        }
    }
    Ok(timings)
}

/// One line of the throughput script of the Python package.
#[derive(Deserialize)]
struct ScriptLine {
    call: String,
    file: String,
    documents: u32,
    bytes: u64,
    seconds: Vec<f64>,
}

/// The times of the installed wheel, measured by `bench/python/throughput.py`.
fn python_timings(python: &str, documents: &Path, runs: usize) -> Result<Vec<Timing>, Error> {
    let result = Command::new(python)
        .arg("-I")
        .arg(root().join("bench/python/throughput.py"))
        .arg(runs.to_string())
        .arg(documents)
        .output()
        .map_err(|error| format!("cannot run {python}: {error}"))?;
    if !result.status.success() {
        return Err(format!(
            "the throughput script of the Python package failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        )
        .into());
    }
    String::from_utf8_lossy(&result.stdout)
        .lines()
        .map(|line| {
            let line: ScriptLine = serde_json::from_str(line)?;
            Ok(Timing {
                engine: "python",
                call: line.call,
                file: line.file,
                documents: line.documents,
                bytes: line.bytes,
                seconds: line.seconds,
            })
        })
        .collect()
}

/// The rates of each timing, and of the whole set for each engine and
/// call. A run of the whole set is the sum of the times of its files in
/// that run.
fn rates(timings: &[Timing]) -> Vec<Rate> {
    let mut rates: Vec<Rate> = timings
        .iter()
        .map(|timing| {
            rate(
                timing,
                &timing.file,
                (timing.documents, timing.bytes),
                &timing.seconds,
            )
        })
        .collect();
    let mut groups: Vec<(&str, &str)> = timings
        .iter()
        .map(|t| (t.engine, t.call.as_str()))
        .collect();
    groups.sort_unstable();
    groups.dedup();
    for (engine, call) in groups {
        let members: Vec<&Timing> = timings
            .iter()
            .filter(|t| t.engine == engine && t.call == call)
            .collect();
        let runs = members.iter().map(|t| t.seconds.len()).min().unwrap_or(0);
        let seconds: Vec<f64> = (0..runs)
            .map(|run| {
                members
                    .iter()
                    .filter_map(|t| t.seconds.get(run))
                    .sum::<f64>()
            })
            .collect();
        let documents = members.iter().map(|t| t.documents).sum();
        let bytes = members.iter().map(|t| t.bytes).sum();
        if let Some(first) = members.first() {
            rates.push(rate(first, WHOLE_SET, (documents, bytes), &seconds));
        }
    }
    rates
}

/// The rate of `documents` documents of `bytes` bytes processed in each of
/// the times given.
fn rate(timing: &Timing, file: &str, (documents, bytes): (u32, u64), seconds: &[f64]) -> Rate {
    let mut per_second: Vec<f64> = seconds
        .iter()
        .map(|seconds| f64::from(documents) / seconds)
        .collect();
    per_second.sort_by(f64::total_cmp);
    let middle = per_second.len() / 2;
    let median = if per_second.len() % 2 == 1 {
        per_second.get(middle).copied().unwrap_or(0.0)
    } else {
        let below = per_second
            .get(middle.wrapping_sub(1))
            .copied()
            .unwrap_or(0.0);
        let above = per_second.get(middle).copied().unwrap_or(0.0);
        f64::midpoint(below, above)
    };
    Rate {
        engine: timing.engine.to_owned(),
        call: timing.call.clone(),
        file: file.to_owned(),
        documents,
        bytes,
        median,
        low: per_second.first().copied().unwrap_or(0.0),
        high: per_second.last().copied().unwrap_or(0.0),
    }
}

/// Today's date in UTC, `YYYY-MM-DD`.
fn today() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The calendar date of a day counted from 1970-01-01, after Howard
/// Hinnant's `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The label of the runner, such as `a GitHub-hosted ubuntu-latest
/// runner`, with the model of its processor where the system names it.
fn with_processor(runner: &str) -> String {
    let model = fs::read_to_string("/proc/cpuinfo").ok().and_then(|info| {
        info.lines()
            .find_map(|line| line.strip_prefix("model name"))
            .and_then(|rest| rest.split_once(':'))
            .map(|(_, model)| model.trim().to_owned())
    });
    match model {
        Some(model) => format!("{runner} ({model})"),
        None => runner.to_owned(),
    }
}

/// The calls, in the order of the table: engine, call and the heading of
/// its column.
const CALLS: [(&str, &str, &str); 6] = [
    ("rust", "check", "Rust `check`"),
    ("rust", "explain", "Rust `explain`"),
    ("rust", "measure", "Rust `measure`"),
    ("python", "check", "`Filter.check`"),
    ("python", "explain", "`Filter.explain`"),
    ("python", "measure", "`junkfilter.measure`"),
];

/// The Markdown table of a measurement, for the job summary.
fn markdown(throughput: &Throughput) -> String {
    let mut files: Vec<(&str, u32, u64)> = throughput
        .measures
        .iter()
        .filter(|m| m.file != WHOLE_SET)
        .map(|m| (m.file.as_str(), m.documents, m.bytes))
        .collect();
    files.sort_unstable();
    files.dedup_by_key(|(file, _, _)| *file);
    let columns: Vec<&(&str, &str, &str)> = CALLS
        .iter()
        .filter(|(engine, call, _)| {
            throughput
                .measures
                .iter()
                .any(|m| m.engine == *engine && m.call == *call)
        })
        .collect();
    let mut table = format!(
        "## Throughput\n\nDocuments per second on one core of {}, at {} on {}: the median of \
         {} runs, with the slowest and the fastest run below it.\n\n",
        throughput.runner,
        short(&throughput.commit),
        throughput.date,
        throughput.runs
    );
    table.push_str("| File | Documents | MB |");
    for (_, _, heading) in &columns {
        let _ = write!(table, " {heading} |");
    }
    table.push_str("\n| --- | ---: | ---: |");
    for _ in &columns {
        table.push_str(" ---: |");
    }
    table.push('\n');
    let documents: u32 = files.iter().map(|(_, documents, _)| documents).sum();
    let bytes: u64 = files.iter().map(|(_, _, bytes)| bytes).sum();
    for (file, documents, bytes) in files.iter().copied().chain([(WHOLE_SET, documents, bytes)]) {
        let name = if file == WHOLE_SET { "whole set" } else { file };
        let _ = write!(
            table,
            "| {name} | {} | {:.1} |",
            grouped(f64::from(documents)),
            megabytes(bytes)
        );
        for (engine, call, _) in &columns {
            let found = throughput
                .measures
                .iter()
                .find(|m| m.engine == *engine && m.call == *call && m.file == file);
            match found {
                Some(m) => {
                    let _ = write!(
                        table,
                        " {} <br> {} to {} |",
                        grouped(m.median),
                        grouped(m.low),
                        grouped(m.high)
                    );
                }
                None => table.push_str(" - |"),
            }
        }
        table.push('\n');
    }
    table
}

/// A rate for a reader: two significant digits.
fn rounded(rate: f64) -> String {
    let mut magnitude = 1.0;
    while rate / magnitude >= 100.0 {
        magnitude *= 10.0;
    }
    grouped((rate / magnitude).round() * magnitude)
}

/// The committed measurement, if there is one.
fn committed() -> Result<Option<Throughput>, Error> {
    let path = root().join(FILE);
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path).map_err(|error| format!("{FILE}: {error}"))?;
    Ok(Some(serde_json::from_str(&text)?))
}

/// The documents and megabytes per second at which `engine` processes the
/// typical documents with `call`: all their documents and bytes divided by
/// the time the median rate of each file gives it.
fn typical_rate(throughput: &Throughput, engine: &str, call: &str) -> Result<(f64, f64), Error> {
    let (documents, bytes, seconds) =
        TYPICAL
            .iter()
            .try_fold((0.0, 0, 0.0), |(documents, bytes, seconds), file| {
                let rate = throughput
                    .measures
                    .iter()
                    .find(|m| m.engine == engine && m.call == call && m.file == *file)
                    .ok_or_else(|| format!("{FILE} has no rate of {engine} {call} for {file}"))?;
                let count = f64::from(rate.documents);
                Ok::<_, String>((
                    documents + count,
                    bytes + rate.bytes,
                    seconds + count / rate.median,
                ))
            })?;
    Ok((documents / seconds, megabytes(bytes) / seconds))
}

/// The speed sentence of the README.
fn readme_sentence(throughput: &Throughput) -> Result<String, Error> {
    let (batch, batch_megabytes) = typical_rate(throughput, "python", "check")?;
    let (core, core_megabytes) = typical_rate(throughput, "rust", "check")?;
    Ok(format!(
        "junkfilter checks about {} typical web pages ({batch_megabytes:.0} MB) a second \
         through `Filter.check`, and {} ({core_megabytes:.0} MB) in the Rust core, on one core \
         of a GitHub-hosted runner ([measured]({DOCUMENT}) on {}).",
        rounded(batch),
        rounded(core),
        throughput.date
    ))
}

/// Replaces the text between the speed markers of the README.
fn replace_marked(text: &str, content: &str) -> Result<String, Error> {
    let from = text
        .find(SPEED_START)
        .ok_or_else(|| format!("{README} has no `{SPEED_START}` marker"))?
        + SPEED_START.len();
    let to = text
        .get(from..)
        .and_then(|rest| rest.find(SPEED_END))
        .ok_or_else(|| format!("{README} has no `{SPEED_END}` marker after `{SPEED_START}`"))?
        + from;
    Ok(format!(
        "{}{content}{}",
        text.get(..from).unwrap_or_default(),
        text.get(to..).unwrap_or_default()
    ))
}

/// Rewrites the speed sentence of the README from the committed
/// measurement.
fn update_readme() -> Result<(), Error> {
    let throughput = committed()?.ok_or_else(|| format!("there is no {FILE} to state"))?;
    let path = root().join(README);
    let text = fs::read_to_string(&path)?;
    fs::write(path, replace_marked(&text, &readme_sentence(&throughput)?)?)?;
    Ok(())
}

/// The check of `cargo xtask check`: the README states the committed
/// measurement, and states no speed while none is committed.
pub fn check_readme() -> Result<(), Error> {
    let text = fs::read_to_string(root().join(README))?;
    let sentence = match committed()? {
        Some(throughput) => readme_sentence(&throughput)?,
        None => String::new(),
    };
    if replace_marked(&text, &sentence)? == text {
        Ok(())
    } else if sentence.is_empty() {
        Err(format!("{README} states a speed, but there is no {FILE}").into())
    } else {
        Err(format!(
            "the speed sentence of {README} differs from {FILE}; run `cargo xtask throughput --readme`"
        )
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timing(file: &str, documents: u32, seconds: &[f64]) -> Timing {
        Timing {
            engine: "rust",
            call: "check".to_owned(),
            file: file.to_owned(),
            documents,
            bytes: u64::from(documents) * 1000,
            seconds: seconds.to_vec(),
        }
    }

    #[test]
    fn rates_take_the_median_and_the_extreme_runs() {
        let rates = rates(&[
            timing("web/a.jsonl", 100, &[1.0, 0.5, 2.0]),
            timing("web/b.jsonl", 100, &[1.0, 1.0, 1.0]),
        ]);
        let a = rates.iter().find(|r| r.file == "web/a.jsonl").unwrap();
        assert_eq!((a.median, a.low, a.high), (100.0, 50.0, 200.0));
        // The whole set adds the times of each run: 2.0, 1.5 and 3.0 s.
        let all = rates.iter().find(|r| r.file == WHOLE_SET).unwrap();
        assert_eq!((all.documents, all.bytes), (200, 200_000));
        assert_eq!(all.median, 100.0);
        assert_eq!(all.high, 200.0 / 1.5);
    }

    #[test]
    fn the_sentence_states_the_typical_rate() {
        let measures = TYPICAL
            .iter()
            .flat_map(|file| {
                ["rust", "python"].map(|engine| Rate {
                    engine: engine.to_owned(),
                    call: "check".to_owned(),
                    file: (*file).to_owned(),
                    documents: 100,
                    bytes: 400_000,
                    median: if engine == "rust" { 12_345.0 } else { 9_876.0 },
                    low: 0.0,
                    high: 0.0,
                })
            })
            .collect();
        let throughput = Throughput {
            commit: "0123456789abcdef".to_owned(),
            date: "2026-12-18".to_owned(),
            runner: "a runner".to_owned(),
            runs: 1,
            measures,
        };
        let sentence = readme_sentence(&throughput).unwrap();
        assert!(
            sentence
                .starts_with("junkfilter checks about 9,900 typical web pages (40 MB) a second")
        );
        assert!(sentence.contains("and 12,000 (49 MB) in the Rust core"));
        assert!(sentence.ends_with("on 2026-12-18)."));
    }

    #[test]
    fn replaces_the_marked_text() {
        let text = "a <!-- speed:start -->old<!-- speed:end --> b";
        assert_eq!(
            replace_marked(text, "fresh").unwrap(),
            "a <!-- speed:start -->fresh<!-- speed:end --> b"
        );
        assert!(replace_marked("no markers", "x").is_err());
    }

    #[test]
    fn rounds_rates_to_two_digits() {
        assert_eq!(rounded(412_345.0), "410,000");
        assert_eq!(rounded(98_765.0), "99,000");
        assert_eq!(rounded(42.0), "42");
    }

    #[test]
    fn dates_count_from_the_epoch() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_805), (2026, 12, 18));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }
}
