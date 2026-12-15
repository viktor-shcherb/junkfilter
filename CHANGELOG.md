# Changelog

Release notes for every version of junkfilter, newest first. Unreleased
changes are described by the fragments in [`changes/`](changes).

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
