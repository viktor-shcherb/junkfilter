//! The benchmark driver, run by `cargo xtask bench`, `cargo xtask gate`
//! and `cargo xtask throughput`.
//!
//! ```text
//! junkfilter-bench list   <dir>                        file, call, documents and bytes per line
//! junkfilter-bench time   <dir>                        best time of one pass per file and call
//! junkfilter-bench count  <dir> <file> <call> <passes> runs the call on the file `passes` times
//! junkfilter-bench digest <dir> <file> <call>          one digest of the result per document
//! ```
//!
//! The calls are `check` and `explain` of the default filter with the
//! threshold of the file's family, and `measure` of a [`Measurer`]. Each
//! runs on one thread with a reused workspace.
//!
//! The digest of `check` and `explain` covers the rules that fire, the
//! bits of the model's score, the leaves the trees reach and the
//! decision; the digest of `measure` covers the name and the bits of
//! every signal. Two engines that print the same digests for a document
//! do the same work on it.
//!
//! All output goes to standard output as tab-separated lines. `count` is
//! the program Cachegrind runs: the instructions of one pass are the
//! difference between a run of two passes and a run of one.

use std::hint::black_box;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use junkfilter::{DEFAULT_CONFIG, Filter, Measurer, Signal, Workspace};
use junkfilter_bench::{DocumentFile, load};

/// Timed runs per file and call; the best one is reported.
const RUNS: u32 = 9;
/// A timed run lasts at least this long, so that the clock resolution
/// does not matter.
const RUN_TIME: Duration = Duration::from_millis(10);
/// The calls, in the order of the reports.
const CALLS: [&str; 3] = ["check", "explain", "measure"];

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["list", directory] => cells(directory, |file, call| {
            print_line(&format!(
                "{}\t{}\t{}\t{}",
                file.name,
                call.name(),
                file.documents.len(),
                file.bytes()
            ));
        }),
        ["time", directory] => cells(directory, |file, call| {
            let seconds = time(file, call);
            print_line(&format!(
                "{}\t{}\t{}\t{}\t{seconds:e}",
                file.name,
                call.name(),
                file.documents.len(),
                file.bytes()
            ));
        }),
        ["count", directory, file, call, passes] => count(directory, file, call, passes),
        ["digest", directory, file, call] => digest(directory, file, call),
        _ => Err(
            "usage: junkfilter-bench list|time <dir>, count <dir> <file> <call> <passes>, \
             or digest <dir> <file> <call>"
                .to_owned(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            #[allow(clippy::print_stderr, reason = "errors go to standard error")]
            {
                eprintln!("junkfilter-bench: {error}");
            }
            ExitCode::FAILURE
        }
    }
}

fn print_line(line: &str) {
    #[allow(clippy::print_stdout, reason = "the measurements are the output")]
    {
        println!("{line}");
    }
}

/// One call of the engine, ready to run on the documents of one file.
enum Call {
    Check(Filter),
    Explain(Filter),
    Measure(Measurer),
}

impl Call {
    /// The call named `name`, for the documents of `file`.
    fn new(name: &str, file: &DocumentFile) -> Result<Call, String> {
        let filter = || {
            Filter::new(DEFAULT_CONFIG)
                .and_then(|filter| filter.with_family(&file.family))
                .map_err(|error| format!("{}: {error}", file.name))
        };
        match name {
            "check" => Ok(Call::Check(filter()?)),
            "explain" => Ok(Call::Explain(filter()?)),
            "measure" => Ok(Call::Measure(Measurer::new())),
            _ => Err(format!(
                "no call {name}; the calls are {}",
                CALLS.join(", ")
            )),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Call::Check(_) => "check",
            Call::Explain(_) => "explain",
            Call::Measure(_) => "measure",
        }
    }

    /// Runs the call on every document of the file once.
    #[inline(never)]
    fn pass(&self, file: &DocumentFile, workspace: &mut Workspace) {
        for text in &file.documents {
            let text = black_box(text.as_str());
            match self {
                Call::Check(filter) => {
                    black_box(filter.check(text, workspace));
                }
                Call::Explain(filter) => {
                    black_box(filter.explain(text, workspace));
                }
                Call::Measure(measurer) => {
                    black_box(measurer.measure(text, workspace));
                }
            }
        }
    }

    /// The digest of the result of the call for one document.
    fn digest(&self, text: &str, workspace: &mut Workspace) -> u64 {
        let mut hash = Fnv::new();
        match self {
            Call::Check(filter) | Call::Explain(filter) => {
                let explanation = filter.explain(text, workspace);
                for index in &explanation.rules {
                    let name = filter.rules().get(*index).map_or("", |rule| &rule.name);
                    hash.add(name.as_bytes());
                }
                let score = explanation.score.map_or(u64::MAX, f64::to_bits);
                hash.add(&score.to_le_bytes());
                for leaf in &explanation.leaves {
                    hash.add(&leaf.to_le_bytes());
                }
                hash.add(&[u8::from(explanation.junk)]);
            }
            Call::Measure(measurer) => {
                let signals = measurer.measure(text, workspace);
                for signal in Signal::ALL {
                    hash.add(signal.name().as_bytes());
                    hash.add(&signals.get(*signal).to_bits().to_le_bytes());
                }
            }
        }
        hash.finish()
    }
}

/// Calls `each` for every file and call, files in name order.
fn cells(directory: &str, mut each: impl FnMut(&DocumentFile, &Call)) -> Result<(), String> {
    for file in load(Path::new(directory))? {
        for name in CALLS {
            each(&file, &Call::new(name, &file)?);
        }
    }
    Ok(())
}

/// The best time in seconds of one pass.
fn time(file: &DocumentFile, call: &Call) -> f64 {
    let mut workspace = Workspace::new();
    // The first pass grows the workspace, and its time tells how many
    // passes make a run.
    let start = Instant::now();
    call.pass(file, &mut workspace);
    let first = start.elapsed();
    let passes = u32::try_from(RUN_TIME.as_nanos() / first.as_nanos().max(1) + 1).unwrap_or(1);
    let mut best = f64::INFINITY;
    for _ in 0..RUNS {
        let start = Instant::now();
        for _ in 0..passes {
            call.pass(file, &mut workspace);
        }
        best = best.min(start.elapsed().as_secs_f64() / f64::from(passes));
    }
    best
}

/// The named file of a directory and the named call for it.
fn select(directory: &str, file: &str, call: &str) -> Result<(DocumentFile, Call), String> {
    let file = load(Path::new(directory))?
        .into_iter()
        .find(|candidate| candidate.name == file)
        .ok_or_else(|| format!("no benchmark file {file}"))?;
    let call = Call::new(call, &file)?;
    Ok((file, call))
}

fn count(directory: &str, file: &str, call: &str, passes: &str) -> Result<(), String> {
    let passes: u32 = passes
        .parse()
        .map_err(|_| format!("bad pass count {passes}"))?;
    let (file, call) = select(directory, file, call)?;
    let mut workspace = Workspace::new();
    for _ in 0..passes {
        call.pass(&file, &mut workspace);
    }
    print_line(&format!(
        "{}\t{}\t{}",
        file.name,
        call.name(),
        file.documents.len()
    ));
    Ok(())
}

/// Prints one digest per document of the file.
fn digest(directory: &str, file: &str, call: &str) -> Result<(), String> {
    let (file, call) = select(directory, file, call)?;
    let mut workspace = Workspace::new();
    for text in &file.documents {
        print_line(&format!("{:016x}", call.digest(text, &mut workspace)));
    }
    Ok(())
}

/// The FNV-1a hash. Each added part is followed by a separator byte, so
/// that moving a byte between parts changes the hash.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn add(&mut self, bytes: &[u8]) {
        for byte in bytes.iter().chain(&[0xff]) {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
