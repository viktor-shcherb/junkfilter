//! `cargo xtask check`: every check a change must pass, one step each.
//!
//! The Python steps use the tools of the active environment: `ruff`,
//! `mypy`, `maturin` and `pytest`, as the development setup of
//! CONTRIBUTING.md installs them.

use crate::{Error, run as run_command, throughput};

type Step = fn() -> Result<(), Error>;

/// Python sources the formatter, linter and type checker cover.
const PYTHON_SOURCES: [&str; 4] = ["python", "tests", "tools", "bench/python"];

/// The checks, in the order they run. A check is one entry here.
const STEPS: &[(&str, Step)] = &[
    ("format", format),
    ("lints", lints),
    ("tests", tests),
    ("python tests", python_tests),
    ("python lints", python_lints),
    ("speed", throughput::check_readme),
];

/// Runs every step and reports each failure; fails if any step failed.
pub fn run() -> Result<(), Error> {
    let mut failed = Vec::new();
    for (name, step) in STEPS {
        eprintln!("check: {name}");
        if let Err(error) = step() {
            eprintln!("check: {name} failed: {error}");
            failed.push(*name);
        }
    }
    if failed.is_empty() {
        eprintln!("check: all passed");
        Ok(())
    } else {
        Err(format!("failed checks: {}", failed.join(", ")).into())
    }
}

fn format() -> Result<(), Error> {
    run_command("cargo", &["fmt", "--all", "--check"])
}

fn lints() -> Result<(), Error> {
    run_command(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--quiet",
            "--",
            "--deny",
            "warnings",
        ],
    )
}

fn tests() -> Result<(), Error> {
    run_command("cargo", &["test", "--workspace", "--locked", "--quiet"])
}

fn python_lints() -> Result<(), Error> {
    let with_sources = |command: &[&'static str]| {
        let mut arguments = command.to_vec();
        arguments.extend(PYTHON_SOURCES);
        arguments
    };
    run_command("ruff", &with_sources(&["check", "--quiet"]))?;
    run_command("ruff", &with_sources(&["format", "--check", "--quiet"]))?;
    // The type check of the benchmark scripts reads the package that the
    // Python tests installed.
    run_command("mypy", &["python", "tools", "bench/python"])
}

/// Builds the package into the active environment and runs its tests.
fn python_tests() -> Result<(), Error> {
    run_command("maturin", &["develop", "--locked", "--quiet"])?;
    run_command("python", &["-I", "-m", "pytest", "--quiet", "tests/python"])
}
