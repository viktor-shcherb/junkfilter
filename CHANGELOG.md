# Changelog

Release notes for every version of junkfilter, newest first. Unreleased
changes are described by the fragments in [`changes/`](changes).

## 0.1.0a2 (2026-12-18)

### Added

- A filter configuration can hold a model of boosted trees with a score
  threshold per source family; `Filter(config, family=...)` picks the
  family, and `Filter.score` and `Filter.leaves` report the score and the
  leaves reached.

### Changed

- The default configuration is a boosted-tree model with thresholds for
  the `web`, `pdf` and `math` source families, in place of the default
  rule set; `DEFAULT_RULES` is `DEFAULT_CONFIG`. The model measures the
  costlier second tier only for documents near its threshold.
- The first argument of `Filter` is named `config`, and the Rust
  `Filter::explain` returns an `Explanation` with the fired rules, the
  model score and the leaves reached.

### Fixed

- `listing_line_share` counts only file names with a common extension;
  abbreviations such as `D.Lgs` and host names are not files.
  `base64_share` counts only words that mix upper and lower case letters
  with digits; separator rules, slugs and long words are not encoded
  data.

## 0.1.0a1 (2026-12-15)

### Added

- Filters built from TOML rule sets over document signals, with batch
  `check`, `explain` and `measure` calls that release the GIL.
- A default rule set, `DEFAULT_RULES`, tuned for high precision on web
  text in many languages; `Filter()` without rules uses it.
- Signals that mean the same in every script: letter and sentence counts
  from Unicode sentence terminals, with Han, kana and Hangul weighted by
  content; line shapes; and repetition of character spans.
- Signals for file listings, records, menus and title pages:
  `listing_line_share`, `field_line_share`, `separator_line_share`,
  `uppercase_share` and `longest_line_letters`.
- Signals for boilerplate lines in any language, `boilerplate_line_share`
  and `boilerplate_char_share`, from a table of lines found on many
  unrelated sites.
- Web-address signals, `url_share` and `url_line_share`, that count
  addresses with a scheme, `www.` in any case and bare host names such as
  `example.com`.
