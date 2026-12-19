`boilerplate.tsv` lists boilerplate lines: interface text such as
`skip to content`, `leave a reply` or `お問い合わせ` that recurs on many
unrelated sites. Each row holds a line's site share, a tab and the line.
The share is the share of the sites of a multilingual web sample of 1.5
million sites that have the line; the table lists every line on at least
ten of them. Lines are normalised: lower case, every run of decimal digits
written as `0`, whitespace collapsed to single spaces, trimmed.

`default.toml` is the default configuration: gradient-boosted trees over
the script-neutral signals, trained on text labelled by a language-model
judge (crawled pages and samples of web, PDF and math datasets in many
languages) and written by `tools/export_trees.py`. Each source family's
threshold is the lowest that keeps a value-weighted precision of about
0.95 on held-out labels of that family; no threshold reaches it on math
text, so the `math` threshold is the highest a configuration takes.
