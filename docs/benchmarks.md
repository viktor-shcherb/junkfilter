# Benchmarks

How the speed of junkfilter is measured and guarded: the benchmark set
and the instruction-count gate.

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
