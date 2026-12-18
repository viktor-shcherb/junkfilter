# Benchmarks

How the speed of junkfilter is measured and guarded: the benchmark set,
the instruction-count gate, CodSpeed and the published throughput.

## The benchmark set

The benchmark measures how fast junkfilter decides a fixed set of
documents. The set lives in `bench/documents/`, one directory per source
family and one JSON object with a `text` field per line, and is frozen:
it changes only in a commit that says why. A file is decided with the
threshold of the family its directory names.

| File | Documents | Size | Holds |
|------|----------:|-----:|-------|
| `web/typical.jsonl` | 400 | 1.3 MB | real web pages, drawn at random from a pool of crawled pages before any quality filter |
| `web/multilingual.jsonl` | 250 | 1.3 MB | real web pages in many languages |
| `web/short.jsonl` | 1,000 | 0.6 MB | real web pages of under 1,000 bytes, where most junk is |
| `web/stress.jsonl` | 8 | 2.3 MB | synthetic documents that stress one dimension each: empty, whitespace only, 600 KB of prose, 100,000 short lines, one line of 1 MB, 14 scripts, control and invisible characters, base64 blobs |
| `pdf/typical.jsonl` | 40 | 1.2 MB | real text extracted from PDFs |
| `math/typical.jsonl` | 100 | 0.9 MB | real math web pages |

The real documents come from the public dataset
[junkfilter-labels](https://huggingface.co/datasets/viktor-shcherb/junkfilter-labels),
only from subsets whose sources permit redistribution.
`bench/documents/manifest.toml` names the dataset revision, subset, row
and licence of every real document and describes every synthetic one; a
test checks that every line has exactly one entry.
`bench/documents/ATTRIBUTION.md` credits the sources.

```sh
cargo xtask bench
```

builds the benchmark driver in release mode and prints, for each file,
the documents and megabytes per second on one core with a reused
workspace, the best of several runs, for three calls: `check` and
`explain` of the default filter, and `Measurer::measure`. Where
Cachegrind runs, it also prints the instructions executed by one pass
over each file. The whole command takes under a minute.

Two measurements use the benchmark set, each for its own purpose:

- **The benchmark gate** decides whether a change may land. It counts
  the instructions of the documents whose results a change leaves
  alone, against the commit the change is based on and against the last
  release, so that neither one slow commit nor many small ones go
  unnoticed.
- **The throughput job** measures wall-clock speed on a GitHub-hosted
  runner, through the Rust core and the Python package. Its figures are
  the ones the project publishes.

Times measured on a laptop vary with its load by tens of percent from
one run to the next; they serve to explore a change locally and are
never stated as the speed of junkfilter.

## The benchmark gate

Time measurements on shared machines vary by several percent from run
to run, so the gate counts executed processor instructions instead,
using Valgrind's Cachegrind, which runs on Linux.

```sh
cargo xtask gate
```

builds the driver from the current tree, from the commit the change is
based on and from the last release, runs them on the current tree's
documents, and compares the instructions of one pass of the current tree
with each of the other two, for each file and call. The base is the
merge base with `origin/dev`; for a tree that is already on `dev` or
`main` it is the previous commit; `--base <revision>` names another.
The last release is the newest tag `v*` that the tree's commit reaches.
A tree whose driver lacks a command the gate uses is measured with the
current driver, built against that tree's engine.

A change that makes the engine decide differently, such as a new rule
or a retrained model, may run more instructions without being slower at
the same work, so the gate compares the results of the two trees before
it applies a limit. For every document, the driver computes a digest of
what the call returns: for `check` and `explain` the rules that fire,
the model's score, the leaves its trees reach and the decision; for
`measure` every signal. A document with the same digest in both trees
does the same work; a document whose digest differs has changed
behaviour.

- The documents with unchanged results are held to the limits. Against
  the base commit, the gate fails when they execute more than 1% more
  instructions in total, or more than 3% more in any one file and call.
  Against the last release, the budget is 3% in total and 5% in any one
  file and call: steps below the limits of single commits add up, and
  the second comparison stops them from adding up to a slower release.
  In a file where some documents changed, the unchanged ones are
  measured as a file of their own, so a slowdown on unchanged documents
  still fails.
- The files with changed results are printed in a second group, with
  their change and the number of documents whose result changed, and
  are not subject to the limits.

Because `check` is digested by its explanation, a change that adds a
signal the rules and the model do not read leaves `check` unchanged, and
its cost counts against the limits.

A pass is measured as the difference between a run that goes over the
file twice and one that goes over it once, which leaves out the start of
the program, the reading of the file and the growth of the workspace.
The count is the same on every run of the same code, so the limits
carry no allowance for noise.

Continuous integration runs the gate on every pull request, against the
`dev` commit it is based on, and on every push to `dev` or `main`,
against the commit that the branch pointed to before the push. On
systems other than Linux the command compares wall-clock times instead,
labels the comparison as such, and only warns when the total grows by
more than 5% or a file and call by more than 25%; the authoritative gate
is the one in continuous integration.

## Continuous benchmarking

The gate compares a change with its base commit and keeps no history.
[CodSpeed](https://codspeed.io) keeps one result per commit of `dev` and
`main`, compares each pull request with the branch it targets, and links
every benchmark to a flame graph. The `codspeed` workflow runs
`bench/benches/engine.rs`, a [divan](https://docs.rs/divan) benchmark
through CodSpeed's compatible crate, in CPU simulation and for heap
memory:

| Benchmark | Measures |
|-----------|----------|
| `check_file`, `explain_file`, `measure_file` | each file of the benchmark set with a workspace that earlier documents have grown, `check` and `explain` at the file's family threshold |
| `check_rules_file` | each file with a configuration of rules only, which measures the second tier for every document no first-tier rule removes |
| `check_short_page`, `check_typical_page` | the cost of one call, on the first document of `web/short.jsonl` and of `web/typical.jsonl` |
| `check_typical_page_fresh_workspace` | the same call with a new workspace, which grows its buffers |
| `parse_default_config` | parsing the default configuration, which every `Filter()` pays |

The files come from the loader the driver uses, so a file added to the
set is benchmarked without any other change. The simulation counts the
instructions and cache misses of the whole process and converts them
into a time, so its numbers repeat on every run of the same code; compare
them with their own history, not with the timings of `cargo xtask bench`.
The gate still decides whether a change may land. To run the benchmarks
locally, as ordinary timings:

```sh
cargo bench -p junkfilter-bench
```

## Throughput

The figures that the project publishes come from the `throughput` job
of the `wheels` workflow, which runs on a GitHub-hosted `ubuntu-latest`
runner on every pull request and every push. It runs

```sh
cargo xtask throughput --runs 5 --python <interpreter> --runner <label>
```

which builds the benchmark driver in release mode and, for each file of
the benchmark set, measures six calls: `check`, `explain` and `measure`
of the Rust core, as `cargo xtask bench` does, and the batch calls
`Filter.check`, `Filter.explain` and `junkfilter.measure` of the
installed Linux wheel, each over the whole file. Each run of a
measurement is the best of nine timed passes of at least 10 ms, and
there are five runs. For each file and call, and for the whole set, the
result gives the documents processed per second on one core: the median
of the runs, the slowest run and the fastest, with the documents and
bytes they hold. The job writes the result to `throughput.json`, uploads
it as the artifact `throughput`, and shows it as a table in the job
summary. The file also names the commit, the day and the runner with
its processor.

The figures are wall-clock times on shared virtual machines, so they
vary from run to run by a few percent and from runner to runner by more;
the spread of the runs shows how much. They describe the speed a user
can expect on a similar machine. To tell whether a change is faster,
compare instruction counts with the gate instead.

Without `--python`, the command measures the Rust core only. Run on a
laptop, it is a quick look at the speed of a change and nothing more.

A release commits the measurement of the commit it releases as
`bench/throughput.json`, as [Releasing](../RELEASING.md) describes. The
README states two figures for **typical documents**, those of
`web/typical.jsonl` and `web/multilingual.jsonl`, the real web pages of
which the input of junkfilter is mostly made: the documents and
megabytes per second of `Filter.check`, which is how bulk filtering
runs, and of `check` in the Rust core. Each is all the typical documents
divided by the time that the median rate of each file gives them. The
README sentence sits between the marker comments `<!-- speed:start -->`
and `<!-- speed:end -->` and is never edited by hand: `cargo xtask
throughput --readme` writes it from the committed file, and `cargo
xtask check` fails when the two differ. Until a release commits a
measurement, the markers enclose nothing.
