# Data

`boilerplate.txt` lists boilerplate lines: interface text such as
`skip to content`, `leave a reply` or `お問い合わせ` that recurs on many
unrelated sites. Each line was found on at least 10 distinct registered
domains of a multilingual web sample, after normalising it: lower case,
every run of decimal digits written as `0`, whitespace collapsed to single
spaces, trimmed. Lines with an e-mail address or a URL are left out.

`rules.toml` is the default rule set. Its thresholds were tuned on web
text labelled by a language-model judge: crawled pages and samples of
filtered and unfiltered web datasets in many languages. The tuner picks
the union of rules with the most junk at a value-weighted precision of
0.95, and a rule must also hold its precision within every script.
