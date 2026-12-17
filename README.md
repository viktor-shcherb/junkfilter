# junkfilter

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

Each rule has settings that trade precision for recall, and a debug mode
records every rule that fires on a document, so each rule can be tuned
and evaluated on its own.

junkfilter is a Python package with its core written in Rust. It is
under development and has no release yet.

## Usage

The default filter applies a rule set tuned for high precision on web
text in many languages:

```python
import junkfilter

flt = junkfilter.Filter()
flt.check(texts)    # [False, True, ...]: junk or not, per document
flt.explain(texts)  # [[], ["web-address-lines"], ...]: every rule that fires
```

`junkfilter.DEFAULT_RULES` holds that rule set. A filter can also be
built from your own rule set in TOML. A rule fires when all its
conditions on the document's signals hold, and a document is junk when
any rule fires:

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

A configuration can also hold a `[model]` table: boosted trees over the
signals, with a score threshold for each source family. A document is
then junk when a rule fires or its score reaches the threshold of the
filter's family. `tools/export_trees.py` writes a trained scikit-learn
`HistGradientBoostingClassifier` in this format.

```python
flt = junkfilter.Filter(config, family="pdf")
flt.score(texts)    # [0.02, 0.97, ...]
flt.explain(texts)  # [[], ["model"], ...]
```

Every call takes a batch of documents and processes it with the GIL
released, so batches of a few thousand documents give the best
throughput. Calls on several threads run in parallel.

`junkfilter.measure(texts)` returns every signal of every document, as
a dict from signal name to an `array.array` of doubles, for choosing
rules and thresholds; `junkfilter.signal_names()` lists the signals.

## License

junkfilter is released under the [MIT License](LICENSE).
