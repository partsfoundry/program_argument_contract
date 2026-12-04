# program_argument_contract

[![check](https://github.com/partsfoundry/program_argument_contract/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/partsfoundry/program_argument_contract/actions/workflows/ci.yml?query=branch%3Amain)
[![proofs](https://github.com/partsfoundry/program_argument_contract/actions/workflows/proofs.yml/badge.svg?branch=main)](https://github.com/partsfoundry/program_argument_contract/actions/workflows/proofs.yml?query=branch%3Amain)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/partsfoundry/program_argument_contract#license)
[![minimum Rust version](https://img.shields.io/badge/rust-1.88%2B-blue.svg)](https://github.com/partsfoundry/program_argument_contract/blob/main/Cargo.toml)

> This crate moved to the module `moho_abi::program_argument` in [nifeos/moho_abi](https://github.com/nifeos/moho_abi).
> This repository is archived, and no change lands here.

One read-only 4 KiB page that carries a program's argv as length-prefixed bytes. Whoever spawns the
program writes it with `PageBuilder`, and the program's runtime reads it with `ArgumentPage`. `no_std`,
no dependencies, so the writer and the reader share one definition and cannot drift on the layout.

The bytes carry no authority. The access a program holds decides what it may read or write, never
what its arguments say, so nothing checks the page's bytes for meaning.

## The contract

- The page is `PAGE_BYTES` (4096) bytes: a header of `HEADER_BYTES` (16) and then records. The header is
  `MAGIC` (eight bytes), a little-endian `u32` count of arguments and a little-endian `u32` total
  of record bytes. Each record is a little-endian `u32` length and then that many bytes. Any byte
  may appear in an argument, which is why the layout is length-prefixed and not delimited.
- The first argument is `argv[0]`, because programs such as `ripgrep` skip it and `clap` treats it
  as the program's name. A page may still hold no arguments: `finish` with no `push` writes a valid
  page of zero arguments, so a reader must expect an empty argv, with no `argv[0]`.
- The records have room for `MAXIMUM_RECORDS_BYTES` (4,080) bytes, each argument's `record_bytes`
  (its four-byte prefix and its bytes) included. When an argument does not fit the space left,
  `PageBuilder::push` refuses it with `BuildPageError::TooLong`, which names the bytes its record
  needs and the bytes left, and truncates nothing. The refusal marks the builder: every later
  `push` and `finish` answer it, and `finish` writes no header, so the builder refuses the
  whole line. `write_page` writes a line in one call on the same terms, and `line_fits` says
  whether a line fits before there is a page.
- `PageBuilder::new` takes a `&mut [u8; PAGE_BYTES]`, so a buffer of another length does not
  compile.
- The reader refuses a page that does not parse with a `ParseError` that names the failed
  check. The checks catch a foreign magic or a zeroed frame, a page of another version, a total
  past the page, a record that overruns the total, and a count that disagrees with the records.
  The reader never returns a partial argv, because a program that sees half its arguments would
  act on a line nobody typed.
- `ArgumentPage::parse` takes a `&[u8; PAGE_BYTES]` and is the safe reader.
  `ArgumentPage::from_pointer` is `unsafe` and reads the page a `*const [u8; PAGE_BYTES]` points at.
- The identity is `VERSION` 2.0 (`2 << 16`) and `INTERFACE_ID` 18, with the layout above. The page
  carries the version's breaking part as the digit that ends `MAGIC`.

## EXAMPLES

```rust
use program_argument_contract::{ArgumentPage, PAGE_BYTES, PageBuilder};

fn main() -> Result<(), Box<dyn core::error::Error>> {
    let mut page = [0u8; PAGE_BYTES];
    let mut builder = PageBuilder::new(&mut page);
    for argument in [&b"rg"[..], b"ab\xffcd", b"src"] {
        builder.push(argument)?;
    }
    assert_eq!(builder.finish()?, 3);

    let arguments: Vec<&[u8]> = ArgumentPage::parse(&page)?.iter().collect();
    assert_eq!(arguments, [&b"rg"[..], b"ab\xffcd", b"src"]);
    Ok(())
}
```

`cargo test` runs this example as a doctest.

## What is proven

Kani harnesses cover the parser and the builder, and each has a falsification patch in
`falsifications/` that turns it red. Two run the parser's checks over a symbolic 48-byte page that
carries the magic. `parse_never_panics_and_iterates_len_items` proves that the parser never panics
and that the iterator yields exactly `len()` arguments, with `is_empty` agreeing.
`a_parsed_page_holds_exactly_what_its_header_states` proves that a page which parses holds exactly
`count` arguments whose four-byte prefixes and bytes add up to `total`.
`the_builder_and_the_parser_round_trip_two_arguments` proves that two arguments of three and two
symbolic bytes, written over a 4,096-byte page of stale bytes, read back exactly as `PageBuilder`
wrote them. `finish_zeros_every_byte_past_the_last_record` proves that after `finish` every byte
from the end of the last record to the end of such a page is zero, so a page reused for a shorter
line holds nothing of the longer one. `a_refused_push_fails_the_whole_page` proves that after one
refused argument, a later `push` and `finish` answer the same refusal and the page carries no
magic. Each harness verifies in under a minute. No proof covers the
caller's promise that the pointer names a mapped page, because Kani cannot see a mapping.

## Building and testing

```sh
rustup target add x86_64-unknown-none aarch64-unknown-none-softfloat riscv64imac-unknown-none-elf
cargo test
cargo build --lib --target x86_64-unknown-none   # also aarch64-unknown-none-softfloat, riscv64imac-unknown-none-elf
```

## BUGS

- Damage to two header fields at once can read as a shorter argv. A `count` and a `total` that
  both describe a prefix of the records parse as exactly that prefix, since the layout has no
  checksum. No single-field damage yields a partial argv. The page has one writer and maps
  read-only, so this is a property of the format under corruption and not an attack surface.
- A secret on a command line is plain bytes on this page.
- This crate is one file, `src/lib.rs`, because a standard library port copies it by
  name. A test checks that `src/` holds no other file.
- `PageBuilder::new` takes the whole 4,096-byte page, so a proof over the builder needs all of
  it. With symbolic argument lengths the solver ran past 11 GiB and failed, so the round-trip
  proof fixes the lengths at three and two bytes and leaves the bytes symbolic. The tests cover
  other lengths, the empty argument included.

## Minimum Rust version

Rust 1.88.

## License

Licensed under either of MIT (LICENSE-MIT) or Apache-2.0 (LICENSE-APACHE), at your option.
