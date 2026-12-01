# Changelog

Dates are UTC. One line per release, what changed and why, so a reader of the diff has the
sentence beside it.

## Unreleased

- First version.
- The builder now clears bytes past the last record, so a reused page holds no earlier
  arguments: `PageBuilder::finish` zeros every byte from the end of the last record to the end of
  the page.
- Removed `PageBuilder::argument_count`. Nothing outside the crate's own tests called it, and a caller that wants the count already has it from `finish`, or reads it from `ArgumentPage::len` after parsing. An item removed before the first release costs no user, while one removed after it would break users.

- `PushRefused` is now `BuildPageError` (a provisional name), marked `#[non_exhaustive]`, and its
  `TooLong` carries the bytes the record needed and the bytes left, so a caller can report the
  shortfall and a later cause does not break a match. `BuildPageError` and `WrongPageLength`
  implement `Display`, `core::error::Error` and `Hash`, and `WrongPageLength` carries
  `#[non_exhaustive]` too.
- `ArgumentPage` implements `PartialEq`, `Eq`, `Hash`, `Default` (the empty page) and
  `IntoIterator` by value and by reference, and its `Debug` lists the arguments as escaped byte
  strings in place of the raw record bytes.
- Added `ArgumentPage::first` and `ArgumentPage::get` (provisional names), which walk the records
  to one argument.
- The package carries only the crate, its falsification patches, the README, the changelog and
  the licenses, and the manifest names its documentation.

## BUGS

- The template's lag check guards the CI pin, not this file; a change that matters to a user of
  the crate belongs in a release line here.
