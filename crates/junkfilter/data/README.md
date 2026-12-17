# Data

`boilerplate.txt` lists boilerplate lines: interface text such as
`skip to content`, `leave a reply` or `お問い合わせ` that recurs on many
unrelated sites. Each line was found on at least 10 distinct registered
domains of a multilingual web sample, after normalising it: lower case,
every run of decimal digits written as `0`, whitespace collapsed to single
spaces, trimmed. Lines with an e-mail address or a URL are left out.

`default.toml` is the default configuration: gradient-boosted trees over
the script-neutral signals, trained on text labelled by a language-model
judge (crawled pages and samples of web, PDF and math datasets in many
languages) and written by `tools/export_trees.py`. Each source family's
threshold keeps a value-weighted precision of about 0.95 on held-out
labels of that family and of each of its datasets.
