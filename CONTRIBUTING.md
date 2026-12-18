# Contributing to junkfilter

Bug reports, examples of wrong decisions and code changes are all
welcome. This guide covers reporting problems, setting up a development
environment and what maintainers look for in a change.

## Ways to contribute

### Reporting a wrong decision

Open an issue with the
[wrong-decision form](https://github.com/viktor-shcherb/junkfilter/issues/new/choose)
when junkfilter removes a document worth keeping (a false positive) or
keeps one that is clearly junk (a false negative). A report is most
useful when it includes the document text, the rules that fired, the
junkfilter version and the settings you used. False positives matter
most, because junkfilter is built for high precision.

### Reporting a security problem

Crashes, hangs and excessive memory use that an input can trigger are
reported privately, as the [security policy](SECURITY.md) describes.

### Proposing a change

For a new rule or a change in what a rule removes, open an issue first
with examples of the documents it affects. A rule is accepted on
measured precision, recall and cost, so the issue is the place to agree
on how to measure it.

## Development setup

You need a stable Rust toolchain and Python 3.11 or later.

```sh
python -m venv .venv
. .venv/bin/activate
pip install maturin pytest ruff mypy
maturin develop
```

## Checks

A change passes the same checks as continuous integration. In the
activated environment,

```sh
cargo xtask check
```

runs them all: `cargo fmt`, `cargo clippy`, `cargo test`, `ruff`,
`mypy`, and the Python tests against the package that `maturin develop`
builds. Continuous integration also runs the benchmark gate,
`cargo xtask gate`, and the CodSpeed benchmarks, which
[Benchmarks](docs/benchmarks.md) describes.

## What a change needs

- **Tests** for the behaviour it adds or changes.
- **Throughput.** A change on the document path reports its effect on
  documents per second on the benchmark set, measured with
  `cargo xtask bench`, and passes the benchmark gate. The gate fails a
  change whose unchanged documents run more instructions than before;
  [Benchmarks](docs/benchmarks.md) explains the limits.
- **A change fragment** when users of the library would notice it.

### Change fragments

Add one file to [`changes/`](changes) named `<slug>.<category>.md`,
where the category is `added`, `changed`, `fixed`, `performance` or
`removed`. Write one or two plain sentences that describe the change as
a user sees it.

## Branches

Work happens on `dev`; pull requests target `dev`. `main` moves only at
releases, as [Releasing](RELEASING.md) describes.
