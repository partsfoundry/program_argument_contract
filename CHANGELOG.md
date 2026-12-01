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
- `VERSION` is the pair 2.0 (`2 << 16`): the breaking part in the high half, the additions part
  held at zero. Before, it read as the bare number 2. The page still carries the breaking part as
  the digit that ends `MAGIC`.
- A refused `push` marks the builder: a later `push` and `finish` answer the same refusal, and `finish`
  writes no header. `finish` returns `Result<usize, BuildPageError>`. Before, the builder kept
  going, so a line of `rm`, a refused argument and `--force` read as `rm --force`.
- `PageBuilder::new` takes `&mut [u8; PAGE_BYTES]` and cannot fail, so `WrongPageLength` is gone.
- Added `write_page`, which writes a line whole or refuses it whole in one call, and `line_fits`
  (both names provisional).
- `ArgumentPage::parse` takes `&[u8; PAGE_BYTES]` and returns `Result<ArgumentPage, ParseError>`
  (a provisional name), which names the failed check: a foreign magic, another version's digit, a
  total past the page, a record that overruns, or a count that disagrees. Before, a page that did
  not parse read as no arguments.
- `ArgumentPage::from_virtual_address(u64)` is now `ArgumentPage::from_pointer(*const [u8;
  PAGE_BYTES])` (a provisional name), checked as `parse` checks.

## BUGS

- The template's lag check guards the CI pin, not this file; a change that matters to a user of
  the crate belongs in a release line here.
