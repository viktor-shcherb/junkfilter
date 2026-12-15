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

## License

junkfilter is released under the [MIT License](LICENSE).
