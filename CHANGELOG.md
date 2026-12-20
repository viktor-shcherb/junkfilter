# Changelog

Release notes for every version of junkfilter, newest first. Unreleased
changes are described by the fragments in [`changes/`](changes).

## 0.1.0a3 (2026-12-20)

### Added

- Each line of the boilerplate table carries its site share, and a
  `[boilerplate]` table with `min_site_share` sets the share a line needs
  to count; `measure` takes the same setting.

### Changed

- The default model is retrained on the boilerplate table with site
  shares and removes about a tenth more junk on web pages at the same
  precision target; the `math` threshold is the highest a configuration
  takes, since no lower one keeps that precision.

### Fixed

- `junkfilter.__version__` is the package version in its Python form,
  such as `0.1.0a2`.

### Performance

- A filter measures only the signals its rules and model read and skips
  the work for the rest, so the default configuration checks about 13%
  more documents per second.
- Filters share one boilerplate table, built when the first filter or
  measurer is made, so making further filters skips it.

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
