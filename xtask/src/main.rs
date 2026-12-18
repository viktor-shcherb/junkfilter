//! Project commands, run as `cargo xtask <command>`.

mod bench;
mod check;
mod throughput;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

type Error = Box<dyn std::error::Error>;

const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  check            run every check a change must pass
  bench            measure the speed of the engine on the benchmark set
  gate [--base <rev>]
                   fail if the tree runs more instructions than its base commit,
                   or, since the last release, than that release
  throughput [--runs <n>] [--python <interpreter>] [--runner <label>]
             [--output <file>] [--summary <file>]
                   measure the documents per second of the Rust core, and
                   with --python of the wheel installed for that
                   interpreter; writes a JSON file (default
                   target/throughput.json) and appends a Markdown table to
                   the summary file
  throughput --readme
                   write the speed sentence of the README from
                   bench/throughput.json";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = match arguments.split_first() {
        Some((command, rest)) => match (command.as_str(), rest) {
            ("check", []) => check::run(),
            ("bench", []) => bench::report(),
            ("gate", []) => bench::gate(None),
            ("gate", [flag, revision]) if flag == "--base" => bench::gate(Some(revision)),
            ("throughput", arguments) => throughput::run(arguments),
            _ => Err(USAGE.into()),
        },
        None => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// The root of the repository.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Runs a command in the repository root and fails unless it succeeds.
fn run(program: &str, arguments: &[&str]) -> Result<(), Error> {
    let status = Command::new(program)
        .args(arguments)
        .current_dir(root())
        .status()
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{program} {}` failed", arguments.join(" ")).into())
    }
}
