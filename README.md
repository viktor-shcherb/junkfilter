# junkfilter

[![CodSpeed](https://img.shields.io/endpoint?url=https://codspeed.io/badge.json)](https://app.codspeed.io/viktor-shcherb/junkfilter?utm_source=badge)

junkfilter removes junk documents from text extracted from web pages:
empty pages, directory listings, login forms full of tokens, pages that
only name something, and other text with nothing worth keeping. It is
built for preparing training data for language models, where it runs
on billions of documents before costlier quality filters.

Two properties guide the design:

- **High precision.** A rule removes a document only when it is almost
  certainly junk. Low-quality but real text is kept; judging quality is
  the job of later filters.
- **Throughput.** Every signal comes from one pass over the document,
  rules read those signals without rescanning the text, and the cheap
  rules run first.
  <!-- speed:start -->junkfilter checks about 9,800 typical web pages (39 MB) a second through `Filter.check`, and 10,000 (40 MB) in the Rust core, on one core of a GitHub-hosted runner ([measured](docs/benchmarks.md#throughput) on 2026-12-20).<!-- speed:end -->

Each rule has settings that trade precision for recall, and a debug mode
records every rule that fires on a document, so each rule can be tuned
and evaluated on its own.

junkfilter is a Python package with its core written in Rust. It is
under development and has no release yet.

## Usage

The default filter scores each document with boosted trees over
language-agnostic signals and removes it when the score reaches a
threshold tuned for high precision. The threshold depends on the source
family: `web` (the default) for web pages, `pdf` for text extracted from
PDFs, `math` for math-focused web collections.

```python
import junkfilter

flt = junkfilter.Filter()               # web pages
flt = junkfilter.Filter(family="pdf")   # text extracted from PDFs
flt.check(texts)    # [False, True, ...]: junk or not, per document
flt.score(texts)    # [0.02, 0.97, ...]: the model's score
flt.explain(texts)  # [[], ["model"], ...]: what removed each document
```

`junkfilter.DEFAULT_CONFIG` holds that configuration. A filter can also
be built from your own TOML configuration of rules, a model, or both. A
rule fires when all its conditions on the document's signals hold, and a
document is junk when any rule fires or the model's score reaches the
family's threshold:

```python
import junkfilter

flt = junkfilter.Filter("""
[[rules]]
name = "file-index"
when = ["phrase_index_of >= 1"]

[[rules]]
name = "encoded-blob"
when = ["base64_share > 0.5"]
""")

flt.check(texts)
flt.explain(texts)  # [[], ["file-index"], ...]
```

A model is a `[model]` table of trees with a threshold per family;
`tools/export_trees.py` writes a trained scikit-learn
`HistGradientBoostingClassifier` in this format.

The boilerplate signals count lines of a built-in table of interface
text, such as `skip to content`, that recurs on many sites. Each table
line carries its site share: the share of the sites of a multilingual
web sample that have it. A `[boilerplate]` table sets the share a line
needs to count; without it every table line counts:

```toml
[boilerplate]
min_site_share = 0.0001
```

Every call takes a batch of documents and processes it with the GIL
released, so batches of a few thousand documents give the best
throughput. Calls on several threads run in parallel.

`junkfilter.measure(texts)` returns every signal of every document, as
a dict from signal name to an `array.array` of doubles, for choosing
rules and thresholds; `junkfilter.signal_names()` lists the signals.
`measure(texts, min_site_share=...)` measures with a boilerplate setting,
to choose it.

## License

junkfilter is released under the [MIT License](LICENSE).
