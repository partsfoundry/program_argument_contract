//! **The argument page.** One definition of the read-only page that carries a program's argv as
//! plain bytes, shared by whoever assembles it (a shell, a test harness) and the runtime that reads
//! it, so the writer and the reader cannot drift on the layout.
//!
//! **A program written by somebody else hears its arguments as bytes, and the bytes carry no
//! authority.** Whether `rg foo src` may read `src` is decided by the access the line granted and
//! the program's own manifest, so nothing on this page is validated for meaning. The page is
//! length-prefixed, not delimited, so any byte (a zero byte, a newline, `0xff`) may appear in an argument.
//! It holds `argv[0]` too, since programs such as `ripgrep` skip the first element and `clap` treats
//! it as the program's name. It is one page because an argument line that does not fit one frame is
//! refused whole rather than truncated.
//!
//! # The layout
//! ```text
//!   offset  size  field
//!   0       8     MAGIC, b"PROGARG2"
//!   8       4     count, little-endian u32: how many arguments
//!   12      4     total, little-endian u32: how many bytes of records follow
//!   16      ...   count records, each a little-endian u32 length and then that many bytes
//! ```
//! Any byte may appear in a record, nothing past the records is read, and an argument whose record
//! does not fit what is left of [`MAXIMUM_RECORDS_BYTES`] is refused ([`BuildPageError::TooLong`]).
//! The builder then stays refused, and [`PageBuilder::finish`] writes no header, so the line is
//! refused whole and never reaches the program in part.
//!
//! A page may hold no arguments at all: [`PageBuilder::finish`] with no [`PageBuilder::push`]
//! writes a valid page of zero arguments, so a reader must expect an empty argv, with no `argv[0]`.

//! # Examples
//!
//! A spawner writes the page, and the program's runtime reads it back:
//!
//! ```
//! use program_argument_contract::{ArgumentPage, PAGE_BYTES, PageBuilder};
//!
//! # fn main() -> Result<(), Box<dyn core::error::Error>> {
//! let mut page = [0u8; PAGE_BYTES];
//! let mut builder = PageBuilder::new(&mut page);
//! for argument in [&b"rg"[..], b"ab\xffcd", b"src"] {
//!     builder.push(argument)?;
//! }
//! assert_eq!(builder.finish()?, 3);
//!
//! let arguments: Vec<&[u8]> = ArgumentPage::parse(&page)?.iter().collect();
//! assert_eq!(arguments, [&b"rg"[..], b"ab\xffcd", b"src"]);
//! # Ok(())
//! # }
//! ```

//! # A page that does not parse is refused
//!
//! [`MAGIC`] is checked first, and then every length against what is left. A zeroed frame, a page
//! belonging to something else, a page of another version, or a count that disagrees with the
//! records is refused with a [`ParseError`] that names the failed check, never read as a partial
//! argv: a program that sees half its arguments would act on a line nobody typed. That holds for
//! damage to any one field. The layout has no checksum, so a header whose `count` and `total` both
//! describe a prefix of the records is a shorter, consistent argv and reads as one (see BUGS below).

//! # Versions
//!
//! - 2, 2026-11-22 (UTC): the magic became the page's name and the version's digit. The fields
//!   after it did not move. A reader migrates by comparing the new magic. A reader built for
//!   version 1 refuses the new magic and reads no arguments, so the writer and every reader move
//!   in one change.
//! - 1: the layout above, under an unnumbered magic.

//! # BUGS
//!
//! - A secret on a command line is plain bytes on this page. The layout accepts that cost, because
//!   the argument line is what the program was asked to run.
//! - Damage to two header fields at once can read as a shorter argv. A `count` and a `total` that
//!   both describe a prefix of the records parse as exactly that prefix, since nothing in the
//!   layout can tell a consistently shortened line from a typed one. The page has one writer and
//!   maps read-only, so this is a property of the format under corruption and not an attack
//!   surface; a checksum would be a wire-format change.
//! - This crate is one file, `src/lib.rs`: a standard library port copies it by name, so a
//!   module split, or an inner attribute the port cannot carry, breaks that build and not this one.
//!   A test checks that `src/` holds no other file.
//! - The environment does not ride on this page.

#![cfg_attr(not(test), no_std)]

/// The page this layout fills. One frame.
pub const PAGE_BYTES: usize = 4096;

/// The header: [`MAGIC`], the count and the total.
pub const HEADER_BYTES: usize = 16;

/// The bytes of records one page holds, each argument's four-byte length prefix included.
pub const MAXIMUM_RECORDS_BYTES: usize = PAGE_BYTES - HEADER_BYTES;

/// The bytes one argument of `argument_bytes` bytes takes in the records: its four-byte length
/// prefix and then the bytes. A line fits the page when the sum of these over its arguments is at
/// most [`MAXIMUM_RECORDS_BYTES`], so a caller that checks a line before it has a page counts with
/// this function and not with a copy of the prefix width.
///
/// # Examples
///
/// ```
/// use program_argument_contract::{MAXIMUM_RECORDS_BYTES, record_bytes};
///
/// let line = [&b"rg"[..], b"pattern", b"src"];
/// let needed: usize = line.iter().map(|argument| record_bytes(argument.len())).sum();
/// assert_eq!(needed, 6 + 11 + 7);
/// assert!(needed <= MAXIMUM_RECORDS_BYTES);
/// ```
#[must_use]
pub const fn record_bytes(argument_bytes: usize) -> usize {
    LENGTH_PREFIX_BYTES + argument_bytes
}

/// The width of the length that starts each record.
const LENGTH_PREFIX_BYTES: usize = 4;

// The header stores the record total in a `u32`, and every length in one, so the page must be small
// enough that no stored number truncates.
const _: () = assert!(MAXIMUM_RECORDS_BYTES <= u32::MAX as usize);

/// The first eight bytes of an assembled page: the page's name and then the digit of its
/// [`VERSION`], so a reader that meets a later layout refuses it at the first comparison.
pub const MAGIC: [u8; 8] = *b"PROGARG2";

// The magic's last byte is the digit of the version's breaking part, so the two cannot drift apart.
#[allow(clippy::cast_possible_truncation)]
const _: () = assert!(VERSION >> 16 <= 9 && MAGIC[7] == b'0' + (VERSION >> 16) as u8);

/// This interface's version, 2.0: the breaking part in bits 31 to 16, the additions part in bits 15
/// to 0, held at zero, so any change a peer can see raises the breaking part. It covers every number
/// a second party compiles in: [`PAGE_BYTES`], the header's three fields and their order, the
/// record format and [`MAGIC`]. `VERSION` rides on no page, only in the pair a program declares;
/// the page carries the breaking part as the digit that ends [`MAGIC`]. A break raises the
/// breaking part and the digit in one change. The digit has room up to 9, and the assertion beside
/// [`MAGIC`] refuses to compile past it, so a tenth layout re-mints the magic's name as well.
pub const VERSION: u32 = 2 << 16;

/// This interface's identity in a program's `INTERFACES` note: 18, naming the argument page. The
/// number is this interface's for good: no other interface takes it, and a format change is a new
/// version, never a new number. A program declares the pair of this id and [`VERSION`].
pub const INTERFACE_ID: u64 = 18;

/// Why [`PageBuilder`] refused to write a page.
///
/// The name `BuildPageError` and the names of its fields are provisional.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BuildPageError {
    /// The argument does not fit in what is left of the page. The line is too long to run, and
    /// nothing is truncated to make it fit.
    #[non_exhaustive]
    TooLong {
        /// The bytes the argument's record needs: its [`record_bytes`].
        record_bytes: usize,
        /// The bytes of records the page had left: [`PageBuilder::remaining_bytes`].
        remaining_bytes: usize,
    },
}

impl core::fmt::Display for BuildPageError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooLong {
                record_bytes,
                remaining_bytes,
            } => write!(
                formatter,
                "an argument record of {record_bytes} bytes does not fit the {remaining_bytes} \
                 bytes left on the argument page"
            ),
        }
    }
}

impl core::error::Error for BuildPageError {}

/// Why [`ArgumentPage::parse`] refused a page. Each variant names the first check the page failed.
///
/// The name `ParseError` and the names of its variants and fields are provisional.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseError {
    /// The page does not start with this contract's name: a zeroed frame, or a page that belongs
    /// to something else.
    ForeignMagic,
    /// The page starts with this contract's name and another version's digit: a writer built for
    /// another layout.
    #[non_exhaustive]
    OtherVersion {
        /// The digit the page carries where [`MAGIC`] ends in its own.
        digit: u8,
    },
    /// The header's total is more than the page has room for after the header.
    #[non_exhaustive]
    TotalPastPage {
        /// The total of record bytes the header states.
        total: u32,
    },
    /// A record's length runs past the total the header states.
    #[non_exhaustive]
    RecordOverruns {
        /// Where the record starts, in bytes from the start of the page.
        offset: usize,
    },
    /// The records number other than the header's count.
    #[non_exhaustive]
    CountDisagrees {
        /// The count the header states.
        count: u32,
        /// The records the total holds.
        records: u32,
    },
}

impl core::fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ForeignMagic => formatter.write_str("the page is not an argument page"),
            Self::OtherVersion { digit } => write!(
                formatter,
                "the argument page is of version digit {}, not {}",
                digit.escape_ascii(),
                MAGIC[7].escape_ascii()
            ),
            Self::TotalPastPage { total } => write!(
                formatter,
                "the argument page states {total} bytes of records, more than it has room for"
            ),
            Self::RecordOverruns { offset } => write!(
                formatter,
                "the argument record at byte {offset} runs past the stated total"
            ),
            Self::CountDisagrees { count, records } => write!(
                formatter,
                "the argument page states {count} arguments and holds {records}"
            ),
        }
    }
}

impl core::error::Error for ParseError {}

/// Assembles one argument page, in place.
///
/// It writes into a page the caller owns rather than returning one, because the one real caller
/// (the shell) writes straight into the frame it is about to send and has no stack to spare for a
/// second 4 KiB copy. Nothing is valid until [`PageBuilder::finish`] writes the header: a page
/// abandoned half-built reads as no page. Once one argument is refused, the builder is refused:
/// every later [`PageBuilder::push`] and [`PageBuilder::finish`] answer that refusal, and no header
/// is written, so a line that does not fit never reaches the program in part. [`write_page`] does
/// the same in one call. [`PageBuilder::finish`] also zeros every byte from the end of the last
/// record to the end of the page, so a page reused for a shorter line holds nothing of the longer
/// line before it.
///
/// # Examples
///
/// ```
/// use program_argument_contract::{ArgumentPage, PAGE_BYTES, PageBuilder};
///
/// # fn main() -> Result<(), Box<dyn core::error::Error>> {
/// let mut page = [0u8; PAGE_BYTES];
/// let mut b = PageBuilder::new(&mut page);
/// for argument in [&b"rg"[..], b"ab\xffcd", b"src"] {
///     b.push(argument)?;
/// }
/// b.finish()?;
/// let arguments: Vec<&[u8]> = ArgumentPage::parse(&page)?.iter().collect();
/// assert_eq!(arguments, [&b"rg"[..], b"ab\xffcd", b"src"]);
/// # Ok(())
/// # }
/// ```
pub struct PageBuilder<'p> {
    page: &'p mut [u8; PAGE_BYTES],
    count: u32,
    used: usize,
    refused: Option<BuildPageError>,
}

impl core::fmt::Debug for PageBuilder<'_> {
    /// The counts and the refusal only, since the page itself is 4 KiB of bytes.
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("PageBuilder")
            .field("count", &self.count)
            .field("used", &self.used)
            .field("refused", &self.refused)
            .finish_non_exhaustive()
    }
}

impl<'p> PageBuilder<'p> {
    /// An empty argv, written over `page`. The magic is cleared first, so the page is not a valid
    /// argv again until [`Self::finish`].
    #[must_use]
    pub fn new(page: &'p mut [u8; PAGE_BYTES]) -> Self {
        page[..HEADER_BYTES].fill(0);
        PageBuilder {
            page,
            count: 0,
            used: 0,
            refused: None,
        }
    }

    /// Append one argument, or refuse it if the page cannot hold it. A refusal marks the builder,
    /// so the line it was building cannot be finished.
    ///
    /// # Errors
    ///
    /// [`BuildPageError::TooLong`] when the argument's record is longer than
    /// [`Self::remaining_bytes`], with both byte counts. The page and the count are left as they
    /// were. Once the builder has refused one argument, it answers that refusal again and writes
    /// nothing.
    pub fn push(&mut self, argument: &[u8]) -> Result<(), BuildPageError> {
        if let Some(refusal) = self.refused {
            return Err(refusal);
        }
        let need = record_bytes(argument.len());
        if need > self.remaining_bytes() {
            let too_long = BuildPageError::TooLong {
                record_bytes: need,
                remaining_bytes: self.remaining_bytes(),
            };
            self.refused = Some(too_long);
            return Err(too_long);
        }
        // `need` fits the page, which the assertion above keeps inside a `u32`.
        #[allow(clippy::cast_possible_truncation)]
        let length = argument.len() as u32;
        let at = HEADER_BYTES + self.used;
        self.page[at..at + LENGTH_PREFIX_BYTES].copy_from_slice(&length.to_le_bytes());
        self.page[at + LENGTH_PREFIX_BYTES..at + need].copy_from_slice(argument);
        self.used += need;
        self.count += 1;
        Ok(())
    }

    /// How many bytes of records the page still has room for, so an argument fits when its
    /// [`record_bytes`] are no more than this.
    ///
    /// # Examples
    ///
    /// ```
    /// use program_argument_contract::{MAXIMUM_RECORDS_BYTES, PAGE_BYTES, PageBuilder, record_bytes};
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let mut page = [0u8; PAGE_BYTES];
    /// let mut builder = PageBuilder::new(&mut page);
    /// builder.push(b"rg")?;
    /// assert_eq!(builder.remaining_bytes(), MAXIMUM_RECORDS_BYTES - record_bytes(2));
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub const fn remaining_bytes(&self) -> usize {
        MAXIMUM_RECORDS_BYTES - self.used
    }

    /// Write the header, which is what makes the page an argv, and zero every byte from the end of
    /// the last record to the end of the page. Returns the count of arguments.
    ///
    /// # Errors
    ///
    /// The refusal of the first argument [`Self::push`] refused, if any. The header is then not
    /// written, and the page reads as no page.
    // The count is a convenience: a caller that has been counting its own pushes ignores it.
    #[allow(clippy::must_use_candidate)]
    pub fn finish(self) -> Result<usize, BuildPageError> {
        if let Some(refusal) = self.refused {
            return Err(refusal);
        }
        // `used` never passes `MAXIMUM_RECORDS_BYTES`, which the assertion above keeps inside a `u32`.
        #[allow(clippy::cast_possible_truncation)]
        let total = self.used as u32;
        // Past the records, the page holds zeros and nothing of an earlier line.
        self.page[HEADER_BYTES + self.used..].fill(0);
        self.page[8..12].copy_from_slice(&self.count.to_le_bytes());
        self.page[12..16].copy_from_slice(&total.to_le_bytes());
        self.page[..8].copy_from_slice(&MAGIC);
        Ok(self.count as usize)
    }
}

/// Write `arguments` over `page` as one argument page, in one call, and return their count. The
/// line is written whole or refused whole.
///
/// The name is provisional.
///
/// # Errors
///
/// [`BuildPageError::TooLong`] for the first argument that does not fit. The page then holds no
/// header, so it reads as no page and no part of the line reaches a reader.
///
/// # Examples
///
/// ```
/// use program_argument_contract::{ArgumentPage, PAGE_BYTES, write_page};
///
/// # fn main() -> Result<(), Box<dyn core::error::Error>> {
/// let mut page = [0u8; PAGE_BYTES];
/// assert_eq!(write_page(&mut page, ["rg", "pattern", "src"])?, 3);
/// assert_eq!(ArgumentPage::parse(&page)?.get(1), Some(&b"pattern"[..]));
///
/// // A line too long for the page leaves no page at all.
/// assert!(write_page(&mut page, ["rg", &"x".repeat(PAGE_BYTES)]).is_err());
/// assert!(ArgumentPage::parse(&page).is_err());
/// # Ok(())
/// # }
/// ```
pub fn write_page<A: AsRef<[u8]>>(
    page: &mut [u8; PAGE_BYTES],
    arguments: impl IntoIterator<Item = A>,
) -> Result<usize, BuildPageError> {
    let mut builder = PageBuilder::new(page);
    for argument in arguments {
        builder.push(argument.as_ref())?;
    }
    builder.finish()
}

/// Whether `arguments` fit one page, so a caller can check a line before it has a page to write.
///
/// The name is provisional.
///
/// # Examples
///
/// ```
/// use program_argument_contract::{MAXIMUM_RECORDS_BYTES, line_fits};
///
/// assert!(line_fits(["rg", "pattern", "src"]));
/// assert!(!line_fits([vec![0u8; MAXIMUM_RECORDS_BYTES]]));
/// ```
#[must_use]
pub fn line_fits<A: AsRef<[u8]>>(arguments: impl IntoIterator<Item = A>) -> bool {
    let mut needed: usize = 0;
    for argument in arguments {
        // The sum stops at the first argument past the page, so it never nears `usize::MAX`.
        needed += record_bytes(argument.as_ref().len());
        if needed > MAXIMUM_RECORDS_BYTES {
            return false;
        }
    }
    true
}

/// A parsed argument page: an argv that has already been checked whole.
///
/// Two pages are equal when they hold the same arguments in the same order, and the default is
/// [`ArgumentPage::EMPTY`]. Its `Debug` lists the arguments as escaped byte strings.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArgumentPage<'a> {
    records: &'a [u8],
    count: u32,
}

impl Default for ArgumentPage<'_> {
    fn default() -> Self {
        ArgumentPage::EMPTY
    }
}

impl core::fmt::Debug for ArgumentPage<'_> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("ArgumentPage ")?;
        formatter
            .debug_list()
            .entries(self.iter().map(EscapedBytes))
            .finish()
    }
}

/// One argument, printed as a quoted byte string with every byte outside printable ASCII escaped.
struct EscapedBytes<'a>(&'a [u8]);

impl core::fmt::Debug for EscapedBytes<'_> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "\"{}\"", self.0.escape_ascii())
    }
}

impl<'a> IntoIterator for ArgumentPage<'a> {
    type Item = &'a [u8];
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &ArgumentPage<'a> {
    type Item = &'a [u8];
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl<'a> ArgumentPage<'a> {
    /// No arguments.
    pub const EMPTY: ArgumentPage<'static> = ArgumentPage {
        records: &[],
        count: 0,
    };

    /// Read `page`, checked whole.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] naming the first check the page failed: see the crate's documentation for
    /// why a partial argv is never returned.
    ///
    /// # Examples
    ///
    /// ```
    /// use program_argument_contract::{ArgumentPage, PAGE_BYTES, PageBuilder, ParseError};
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let mut page = [0u8; PAGE_BYTES];
    /// let mut builder = PageBuilder::new(&mut page);
    /// builder.push(b"ls")?;
    /// builder.finish()?;
    /// assert_eq!(ArgumentPage::parse(&page)?.len(), 1);
    ///
    /// // A zeroed frame is no page.
    /// assert_eq!(ArgumentPage::parse(&[0u8; PAGE_BYTES]), Err(ParseError::ForeignMagic));
    /// # Ok(())
    /// # }
    /// ```
    pub fn parse(page: &'a [u8; PAGE_BYTES]) -> Result<Self, ParseError> {
        Self::check(page)
    }

    /// The checks of [`Self::parse`], over a slice no longer than a page, so a proof can run them
    /// over a page shorter than 4 KiB.
    fn check(page: &'a [u8]) -> Result<Self, ParseError> {
        let Some((header, after)) = page.split_first_chunk::<HEADER_BYTES>() else {
            return Err(ParseError::ForeignMagic);
        };
        if header[..7] != MAGIC[..7] {
            return Err(ParseError::ForeignMagic);
        }
        if header[7] != MAGIC[7] {
            return Err(ParseError::OtherVersion { digit: header[7] });
        }
        let count = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
        let total = u32::from_le_bytes([header[12], header[13], header[14], header[15]]);
        let Some(records) = after.get(..total as usize) else {
            return Err(ParseError::TotalPastPage { total });
        };
        // Walk every record now, so the iterator below can never meet a length that overruns. The
        // walk runs until the records are used up, so its bound is the slice (each record takes at
        // least four bytes) and not a count the page chose, and the number walked must then equal
        // the count the header states.
        let mut rest = records;
        let mut walked: u32 = 0;
        while !rest.is_empty() {
            let Some((_, tail)) = split_record(rest) else {
                return Err(ParseError::RecordOverruns {
                    offset: HEADER_BYTES + (records.len() - rest.len()),
                });
            };
            rest = tail;
            walked += 1;
        }
        if walked != count {
            return Err(ParseError::CountDisagrees {
                count,
                records: walked,
            });
        }
        Ok(ArgumentPage { records, count })
    }

    /// Read the page `page` points at, checked whole as [`Self::parse`] checks it.
    ///
    /// The name is provisional.
    ///
    /// # Errors
    ///
    /// As [`Self::parse`].
    ///
    /// # Safety
    ///
    /// `page` must point at [`PAGE_BYTES`] of readable memory that stays mapped and unwritten for
    /// `'a`. The loader maps this page read-only and nothing writes it after assembly.
    ///
    /// # Examples
    ///
    /// ```
    /// use program_argument_contract::{ArgumentPage, PAGE_BYTES, write_page};
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let mut page = [0u8; PAGE_BYTES];
    /// write_page(&mut page, ["ls"])?;
    ///
    /// // SAFETY: `page` is a live array of `PAGE_BYTES`, readable and unwritten while `arguments`
    /// // is used.
    /// let arguments = unsafe { ArgumentPage::from_pointer(&raw const page)? };
    /// assert_eq!(arguments.first(), Some(&b"ls"[..]));
    /// # Ok(())
    /// # }
    /// ```
    pub unsafe fn from_pointer(page: *const [u8; PAGE_BYTES]) -> Result<Self, ParseError> {
        // SAFETY: the caller's contract, exactly.
        Self::parse(unsafe { &*page })
    }

    /// How many arguments.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The arguments, in order. `for argument in page` and `for argument in &page` iterate the
    /// same way.
    ///
    /// # Examples
    ///
    /// ```
    /// use program_argument_contract::{ArgumentPage, PAGE_BYTES, PageBuilder};
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let mut page = [0u8; PAGE_BYTES];
    /// let mut builder = PageBuilder::new(&mut page);
    /// for argument in [&b"rg"[..], b"src"] {
    ///     builder.push(argument)?;
    /// }
    /// builder.finish()?;
    ///
    /// let arguments = ArgumentPage::parse(&page)?;
    /// let mut lengths = arguments.iter().map(<[u8]>::len);
    /// assert_eq!(lengths.next(), Some(2));
    /// assert_eq!(lengths.next(), Some(3));
    /// assert_eq!(lengths.next(), None);
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn iter(&self) -> Iter<'a> {
        Iter {
            rest: self.records,
            left: self.count,
        }
    }

    /// The first argument, `argv[0]` by convention, or `None` on a page of no arguments.
    ///
    /// The name is provisional.
    #[must_use]
    pub fn first(&self) -> Option<&'a [u8]> {
        self.iter().next()
    }

    /// The argument at `index`, counting from 0, or `None` past the last one.
    ///
    /// The layout stores lengths and no offsets, so this walks the records before `index`: its
    /// cost grows with `index`, and a caller that reads every argument uses [`Self::iter`].
    ///
    /// The name is provisional.
    ///
    /// # Examples
    ///
    /// ```
    /// use program_argument_contract::{ArgumentPage, PAGE_BYTES, PageBuilder};
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let mut page = [0u8; PAGE_BYTES];
    /// let mut builder = PageBuilder::new(&mut page);
    /// for argument in [&b"rg"[..], b"pattern", b"src"] {
    ///     builder.push(argument)?;
    /// }
    /// builder.finish()?;
    ///
    /// let arguments = ArgumentPage::parse(&page)?;
    /// assert_eq!(arguments.get(2), Some(&b"src"[..]));
    /// assert_eq!(arguments.get(3), None);
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&'a [u8]> {
        self.iter().nth(index)
    }
}

/// The arguments of an [`ArgumentPage`], in order.
#[derive(Clone, Debug)]
pub struct Iter<'a> {
    rest: &'a [u8],
    left: u32,
}

impl<'a> Iterator for Iter<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        if self.left == 0 {
            return None;
        }
        // `ArgumentPage::parse` walked these records already, so this cannot fail; answering `None`
        // rather than panicking keeps that a property of the parser and not of this line.
        let (argument, tail) = split_record(self.rest)?;
        self.rest = tail;
        self.left -= 1;
        Some(argument)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left as usize, Some(self.left as usize))
    }
}

impl ExactSizeIterator for Iter<'_> {}

impl core::iter::FusedIterator for Iter<'_> {}

/// One record off the front of `rest`: its bytes and what follows it.
fn split_record(rest: &[u8]) -> Option<(&[u8], &[u8])> {
    let len = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
    let body = rest.get(4..)?;
    (len <= body.len()).then(|| body.split_at(len))
}

/// The README's example, which `cargo test` runs as a doctest so the README cannot drift from the
/// source.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExample;

/// Proofs, run by Kani (the file stays one file, so they sit here).
#[cfg(kani)]
mod verification {
    use super::*;

    /// A symbolic page of 48 bytes whose magic matches, so the proofs reach the records. A page
    /// whose magic differs is refused by one comparison before anything else is read.
    fn any_page() -> [u8; 48] {
        let mut page: [u8; 48] = kani::any();
        page[..8].copy_from_slice(&MAGIC);
        page
    }

    /// Falsification: replayable `falsifications/verification.parse_never_panics_and_iterates_len_items.patch`
    /// **`parse` never panics, and its iterator yields exactly `len()` items**, with `is_empty`
    /// agreeing, for any page that carries the magic.
    #[kani::proof]
    #[kani::unwind(14)]
    fn parse_never_panics_and_iterates_len_items() {
        let page = any_page();
        let Ok(parsed) = ArgumentPage::check(&page) else {
            return;
        };
        assert_eq!(parsed.iter().count(), parsed.len());
        assert_eq!(parsed.is_empty(), parsed.iter().next().is_none());
    }

    /// Falsification: replayable `falsifications/verification.a_parsed_page_holds_exactly_what_its_header_states.patch`
    /// **A page that parses holds exactly the records its header states**: the arguments number
    /// `count`, and their four-byte prefixes and bytes add up to `total` with nothing left over.
    /// Anything else is refused.
    #[kani::proof]
    #[kani::unwind(14)]
    fn a_parsed_page_holds_exactly_what_its_header_states() {
        let page = any_page();
        let count = u32::from_le_bytes([page[8], page[9], page[10], page[11]]);
        let total = u32::from_le_bytes([page[12], page[13], page[14], page[15]]) as usize;
        let Ok(parsed) = ArgumentPage::check(&page) else {
            return;
        };
        assert_eq!(parsed.len() as u32, count);
        let mut sum = 0;
        for argument in parsed.iter() {
            sum += 4 + argument.len();
        }
        assert_eq!(sum, total);
    }

    /// Falsification: replayable `falsifications/verification.the_builder_and_the_parser_round_trip_two_arguments.patch`
    /// **What the builder writes, the parser reads back**: two arguments of three and two bytes,
    /// every byte symbolic, written over a page of stale bytes, as the shell writes each line over
    /// one frame. The lengths are concrete, so every write lands at a known offset; with
    /// symbolic lengths the 4,096-byte page ran the solver out of memory.
    #[kani::proof]
    #[kani::unwind(17)]
    fn the_builder_and_the_parser_round_trip_two_arguments() {
        let first: [u8; 3] = kani::any();
        let second: [u8; 2] = kani::any();
        let mut page = [0xa5u8; PAGE_BYTES];
        let mut builder = PageBuilder::new(&mut page);
        builder.push(&first).unwrap();
        builder.push(&second).unwrap();
        assert_eq!(builder.finish(), Ok(2));
        let parsed = ArgumentPage::parse(&page).unwrap();
        assert_eq!(parsed.len(), 2);
        let mut read = parsed.iter();
        assert_eq!(read.next(), Some(&first[..]));
        assert_eq!(read.next(), Some(&second[..]));
        assert_eq!(read.next(), None);
    }

    /// Falsification: replayable `falsifications/verification.finish_zeros_every_byte_past_the_last_record.patch`
    /// **After `finish`, every byte past the last record is zero**, on a page of stale bytes: one
    /// argument of three symbolic bytes, and then any offset from the end of its record to the end
    /// of the page. The offset is symbolic, so one check covers every byte without a loop.
    #[kani::proof]
    #[kani::unwind(17)]
    fn finish_zeros_every_byte_past_the_last_record() {
        let argument: [u8; 3] = kani::any();
        let mut page = [0xa5u8; PAGE_BYTES];
        let mut builder = PageBuilder::new(&mut page);
        builder.push(&argument).unwrap();
        builder.finish().unwrap();
        let at: usize = kani::any();
        kani::assume((HEADER_BYTES + record_bytes(argument.len())..PAGE_BYTES).contains(&at));
        assert_eq!(page[at], 0);
    }

    /// Falsification: replayable `falsifications/verification.a_refused_push_fails_the_whole_page.patch`
    /// **Once one argument is refused, the line is refused whole**: an argument of three symbolic
    /// bytes, then one a byte too long for what is left, then another of three symbolic bytes. The
    /// third push and `finish` both answer the first refusal, and the page, which held stale
    /// bytes, carries no magic, so no reader takes it for an argv.
    #[kani::proof]
    #[kani::unwind(17)]
    fn a_refused_push_fails_the_whole_page() {
        let first: [u8; 3] = kani::any();
        let third: [u8; 3] = kani::any();
        let too_long = [0u8; MAXIMUM_RECORDS_BYTES - 6];
        let mut page = [0xa5u8; PAGE_BYTES];
        let mut builder = PageBuilder::new(&mut page);
        builder.push(&first).unwrap();
        let refusal = BuildPageError::TooLong {
            record_bytes: MAXIMUM_RECORDS_BYTES - 2,
            remaining_bytes: MAXIMUM_RECORDS_BYTES - 7,
        };
        assert_eq!(builder.push(&too_long), Err(refusal));
        assert_eq!(builder.push(&third), Err(refusal));
        assert_eq!(builder.finish(), Err(refusal));
        assert!(page[..8] != MAGIC);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(arguments: &[&[u8]]) -> [u8; PAGE_BYTES] {
        let mut page = [0xa5; PAGE_BYTES];
        let mut b = PageBuilder::new(&mut page);
        for argument in arguments {
            b.push(argument).unwrap();
        }
        b.finish().unwrap();
        page
    }

    fn read(page: &[u8; PAGE_BYTES]) -> Vec<Vec<u8>> {
        ArgumentPage::parse(page)
            .unwrap()
            .iter()
            .map(<[u8]>::to_vec)
            .collect()
    }

    /// The builder prints its counts and not the page, so the output is short and names both.
    #[test]
    fn builder_debug_shows_counts_only() {
        let mut page = [0u8; PAGE_BYTES];
        let mut b = PageBuilder::new(&mut page);
        b.push(b"rg").unwrap();
        let text = format!("{b:?}");
        assert!(text.starts_with("PageBuilder"));
        assert!(text.contains("count: 1"));
        assert!(text.contains("used: "));
    }

    /// Any byte survives, which is the reason the layout is length-prefixed: a zero byte and a
    /// `0xff` in the middle of an argument, and an argument that is empty.
    #[test]
    fn every_byte_round_trips() {
        let all: Vec<u8> = (0..=255).collect();
        let page = build(&[b"rg", b"a\0b\xffc", b"", &all]);
        assert_eq!(read(&page), [&b"rg"[..], b"a\0b\xffc", b"", &all]);
    }

    /// **The pointer reader gives what the safe reader gives**, and refuses a zeroed frame as it
    /// does. This is the one path through [`ArgumentPage::from_pointer`], so the test argues its
    /// contract: the page is a live, 4 KiB array, borrowed for the whole of the reads.
    #[test]
    fn a_page_read_through_its_pointer_matches_the_safe_reader() {
        let page = build(&[b"rg", b"a\0b", b""]);
        // SAFETY: `page` is a live array of `PAGE_BYTES`, readable and unwritten while `parsed` is used.
        let parsed = unsafe { ArgumentPage::from_pointer(&raw const page) }.unwrap();
        assert_eq!(
            parsed.iter().map(<[u8]>::to_vec).collect::<Vec<_>>(),
            read(&page)
        );
        assert_eq!(parsed.len(), 3);

        let zeroed = [0u8; PAGE_BYTES];
        // SAFETY: as above, for `zeroed`.
        let none = unsafe { ArgumentPage::from_pointer(&raw const zeroed) };
        assert_eq!(none, Err(ParseError::ForeignMagic));
    }

    /// **Two header fields damaged together can read as a shorter argv**, which the crate's BUGS
    /// records: `count` and `total` that both describe the first record of two parse as that one.
    #[test]
    fn a_consistently_shortened_header_reads_as_the_shorter_arguments() {
        let mut page = build(&[b"rg", b"src"]);
        page[8..12].copy_from_slice(&1u32.to_le_bytes());
        page[12..16].copy_from_slice(&6u32.to_le_bytes());
        assert_eq!(read(&page), [&b"rg"[..]]);
    }

    /// **This crate is one file**, because the `std` port copies `src/lib.rs` by name: a second
    /// file here would break that build, so it fails this test first.
    #[test]
    fn source_holds_exactly_one_file() {
        let names: Vec<_> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["lib.rs"]);
    }

    /// **The cost of a record and the room left agree with what the page holds.** An argument
    /// costs its bytes and a four-byte prefix, `remaining_bytes` falls by that cost per push, and an
    /// argument whose cost equals what is left fits.
    #[test]
    fn record_cost_and_remaining_room_track_the_pushes() {
        assert_eq!(record_bytes(0), 4);
        assert_eq!(record_bytes(10), 14);
        let mut page = [0; PAGE_BYTES];
        let mut b = PageBuilder::new(&mut page);
        assert_eq!(b.remaining_bytes(), MAXIMUM_RECORDS_BYTES);
        b.push(b"abc").unwrap();
        assert_eq!(b.remaining_bytes(), MAXIMUM_RECORDS_BYTES - 7);
        let rest = b.remaining_bytes();
        b.push(&vec![b'x'; rest - 4]).unwrap();
        assert_eq!(b.remaining_bytes(), 0);
        assert_eq!(
            b.push(b""),
            Err(BuildPageError::TooLong {
                record_bytes: 4,
                remaining_bytes: 0
            })
        );
    }

    /// Iterating a borrowed page with `for` gives the same arguments as `iter`, and an iterator that
    /// has ended stays ended.
    #[test]
    fn a_borrowed_page_iterates_and_a_finished_iterator_stays_finished() {
        let page = build(&[b"a", b"bb"]);
        let parsed = ArgumentPage::parse(&page).unwrap();
        let mut seen = Vec::new();
        for argument in parsed.iter() {
            seen.push(argument.to_vec());
        }
        assert_eq!(seen, [b"a".to_vec(), b"bb".to_vec()]);
        let mut it = parsed.iter();
        it.next();
        it.next();
        assert_eq!(it.next(), None);
        assert_eq!(it.next(), None);
    }

    /// A frame nobody assembled a page into is refused, not read as a garbage argv, and so is a
    /// slice too short for a header.
    #[test]
    fn a_zeroed_page_is_refused() {
        assert_eq!(
            ArgumentPage::parse(&[0; PAGE_BYTES]),
            Err(ParseError::ForeignMagic)
        );
        assert_eq!(ArgumentPage::check(&MAGIC), Err(ParseError::ForeignMagic));
    }

    /// **A page of this contract's name and another version's digit is its own refusal**, apart
    /// from a foreign page, and names the digit it carries.
    #[test]
    fn another_version_is_refused_apart_from_a_foreign_page() {
        let mut page = build(&[b"rg"]);
        page[7] = b'1';
        assert_eq!(
            ArgumentPage::parse(&page),
            Err(ParseError::OtherVersion { digit: b'1' })
        );
        for at in 0..7 {
            let mut page = build(&[b"rg"]);
            page[at] ^= 0x20;
            assert_eq!(ArgumentPage::parse(&page), Err(ParseError::ForeignMagic));
        }
    }

    /// The breaking part of the version is the digit that ends the magic, and the additions part
    /// is zero.
    #[test]
    fn the_version_is_two_and_its_digit_ends_the_magic() {
        assert_eq!(VERSION, 0x0002_0000);
        assert_eq!(MAGIC, *b"PROGARG2");
    }

    /// The page holds exactly `MAXIMUM_RECORDS_BYTES` bytes of records, and one more is refused whole rather
    /// than truncated. The refusal leaves the bytes as they were and fails the page.
    #[test]
    fn the_page_fills_to_capacity_and_refuses_one_byte_more() {
        let mut page = [0; PAGE_BYTES];
        let mut b = PageBuilder::new(&mut page);
        let big = vec![b'x'; MAXIMUM_RECORDS_BYTES - 4];
        b.push(&big).unwrap();
        assert_eq!(
            b.push(b""),
            Err(BuildPageError::TooLong {
                record_bytes: 4,
                remaining_bytes: 0
            })
        );
        assert!(b.finish().is_err());
        assert_eq!(ArgumentPage::parse(&page), Err(ParseError::ForeignMagic));
        assert_eq!(page[HEADER_BYTES + 4..PAGE_BYTES], big[..]);

        let mut b = PageBuilder::new(&mut page);
        b.push(&big).unwrap();
        assert_eq!(b.finish(), Ok(1));
        assert_eq!(read(&page), [big]);

        let mut b = PageBuilder::new(&mut page);
        assert_eq!(
            b.push(&[b'x'; MAXIMUM_RECORDS_BYTES - 3]),
            Err(BuildPageError::TooLong {
                record_bytes: MAXIMUM_RECORDS_BYTES + 1,
                remaining_bytes: MAXIMUM_RECORDS_BYTES
            })
        );
        assert!(b.finish().is_err());
        assert!(ArgumentPage::parse(&page).is_err());
    }

    /// **A line with one refused argument is refused whole**, the defect of a builder that kept
    /// going: `rm`, an argument too long to fit, and `--force` must never read as `rm --force`.
    /// The push after the refusal answers the same refusal and writes nothing.
    #[test]
    fn a_refused_argument_refuses_the_whole_line() {
        let mut page = [0xa5; PAGE_BYTES];
        let mut b = PageBuilder::new(&mut page);
        b.push(b"rm").unwrap();
        let refusal = b.push(&[b'x'; 4080]).unwrap_err();
        assert_eq!(
            refusal,
            BuildPageError::TooLong {
                record_bytes: 4084,
                remaining_bytes: MAXIMUM_RECORDS_BYTES - 6
            }
        );
        assert_eq!(b.push(b"--force"), Err(refusal));
        assert_eq!(b.remaining_bytes(), MAXIMUM_RECORDS_BYTES - 6);
        assert!(format!("{b:?}").contains("refused: Some(TooLong"));
        assert_eq!(b.finish(), Err(refusal));
        assert_eq!(page[..HEADER_BYTES], [0; HEADER_BYTES]);
        assert_eq!(page[HEADER_BYTES + 6..HEADER_BYTES + 10], [0xa5; 4]);
        assert_eq!(ArgumentPage::parse(&page), Err(ParseError::ForeignMagic));
    }

    /// **The one-call writer writes a line whole or refuses it whole**, and `line_fits` agrees
    /// with it at the boundary, where a line fills the page exactly.
    #[test]
    fn the_one_call_writer_and_line_fits_agree_at_the_boundary() {
        let mut page = [0xa5; PAGE_BYTES];
        assert_eq!(write_page(&mut page, ["rg", "pattern", "src"]), Ok(3));
        assert_eq!(read(&page), [&b"rg"[..], b"pattern", b"src"]);
        assert_eq!(write_page(&mut page, [[0u8; 0]; 0]), Ok(0));
        assert!(ArgumentPage::parse(&page).unwrap().is_empty());

        let exact = [vec![b'x'; 2], vec![b'y'; MAXIMUM_RECORDS_BYTES - 10]];
        assert!(line_fits(&exact));
        assert_eq!(write_page(&mut page, &exact), Ok(2));
        assert_eq!(read(&page), exact);

        let over = [vec![b'x'; 2], vec![b'y'; MAXIMUM_RECORDS_BYTES - 9]];
        assert!(!line_fits(&over));
        assert_eq!(
            write_page(&mut page, &over),
            Err(BuildPageError::TooLong {
                record_bytes: MAXIMUM_RECORDS_BYTES - 5,
                remaining_bytes: MAXIMUM_RECORDS_BYTES - 6
            })
        );
        assert_eq!(ArgumentPage::parse(&page), Err(ParseError::ForeignMagic));
        assert!(line_fits([[0u8; 0]; 0]));
    }

    /// **A page reused for a second line is not the first line's argv until it is finished.** The
    /// shell writes each line's words over a frame, so a builder abandoned partway (a word refused
    /// as too long) must not leave the previous header describing the new bytes.
    #[test]
    fn an_unfinished_page_is_no_arguments() {
        let mut page = build(&[b"rg", b"old"]);
        {
            let mut b = PageBuilder::new(&mut page);
            b.push(b"new").unwrap();
        }
        assert_eq!(ArgumentPage::parse(&page), Err(ParseError::ForeignMagic));
    }

    /// **A page reused for a shorter line holds nothing of the longer one.** Every byte from the end
    /// of the short line's last record to the end of the page is zero after `finish`.
    #[test]
    fn a_reused_page_is_zero_past_the_last_record() {
        let mut page = [0xa5; PAGE_BYTES];
        let mut b = PageBuilder::new(&mut page);
        for argument in [&b"ripgrep"[..], b"a-long-pattern", &[b'x'; 1000]] {
            b.push(argument).unwrap();
        }
        b.finish().unwrap();
        let mut b = PageBuilder::new(&mut page);
        b.push(b"rg").unwrap();
        b.push(b"").unwrap();
        b.finish().unwrap();
        assert_eq!(read(&page), [&b"rg"[..], b""]);
        let end = HEADER_BYTES + record_bytes(2) + record_bytes(0);
        assert!(page[end..].iter().all(|&byte| byte == 0));
    }

    /// **No corruption yields a partial argv.** Every single-byte change to the header or to a
    /// length prefix, and every truncation of the page, either parses to the original argv or is
    /// refused. A program that saw its first two arguments and not its third would run a
    /// line nobody typed. (A change inside an argument's own bytes is a different argv, validly.)
    #[test]
    fn a_damaged_page_is_all_or_nothing() {
        let want: Vec<Vec<u8>> = vec![b"rg".to_vec(), b"pattern".to_vec(), b"src".to_vec()];
        let page = build(&[b"rg", b"pattern", b"src"]);
        // The header, and the three prefixes: `rg` at 16, `pattern` at 22, `src` at 33.
        let framing = (0..HEADER_BYTES).chain(16..20).chain(22..26).chain(33..37);
        for at in framing {
            for v in [0u8, 1, 0x7f, 0xff] {
                let mut p = page;
                p[at] ^= v;
                if let Ok(got) = ArgumentPage::parse(&p) {
                    let got: Vec<Vec<u8>> = got.iter().map(<[u8]>::to_vec).collect();
                    assert_eq!(got, want, "byte {at} ^ {v:#x}");
                }
            }
        }
        for n in 0..=PAGE_BYTES {
            if let Ok(got) = ArgumentPage::check(&page[..n]) {
                let got: Vec<Vec<u8>> = got.iter().map(<[u8]>::to_vec).collect();
                assert_eq!(got, want, "truncated to {n}");
            }
        }
    }

    /// **Each damaged field names its own refusal**: a record whose length overruns the total
    /// names where the record starts, and a count that disagrees names both numbers.
    #[test]
    fn each_damaged_field_names_its_refusal() {
        let page = build(&[b"rg", b"pattern", b"src"]);
        let mut p = page;
        p[22] = 0xff;
        assert_eq!(
            ArgumentPage::parse(&p),
            Err(ParseError::RecordOverruns { offset: 22 })
        );
        let mut p = page;
        p[16] = 0x40;
        assert_eq!(
            ArgumentPage::parse(&p),
            Err(ParseError::RecordOverruns { offset: 16 })
        );
        let mut p = page;
        p[8] = 4;
        assert_eq!(
            ArgumentPage::parse(&p),
            Err(ParseError::CountDisagrees {
                count: 4,
                records: 3
            })
        );
    }

    /// A header that claims more records than the page holds is refused before any record is read.
    #[test]
    fn a_total_past_the_page_is_refused() {
        let mut p = build(&[b"rg"]);
        let past = u32::try_from(MAXIMUM_RECORDS_BYTES).unwrap() + 1;
        p[12..16].copy_from_slice(&past.to_le_bytes());
        assert_eq!(
            ArgumentPage::parse(&p),
            Err(ParseError::TotalPastPage { total: past })
        );
    }

    /// **The counts are numbers, not flags.** `finish`, `len`, `is_empty` and `size_hint` each have a
    /// two-value wrong answer (0 or 1) that a one-argument fixture cannot tell from the right one,
    /// so this uses three arguments and checks the hint shrinks as the iterator is drained.
    #[test]
    fn counts_track_three_arguments_and_the_hint_shrinks() {
        let all = [&b"a"[..], b"bb", b"ccc"];
        // A page built from the first `n` arguments reads back with exactly `n`, for each `n`.
        for n in 0..=all.len() {
            let mut page = [0; PAGE_BYTES];
            let mut b = PageBuilder::new(&mut page);
            for argument in &all[..n] {
                b.push(argument).unwrap();
            }
            assert_eq!(b.finish(), Ok(n));
            let arguments = ArgumentPage::parse(&page).unwrap();
            assert_eq!(arguments.len(), n);
            assert_eq!(arguments.iter().count(), n);
        }

        let mut page = [0; PAGE_BYTES];
        let mut b = PageBuilder::new(&mut page);
        for argument in all {
            b.push(argument).unwrap();
        }
        assert_eq!(b.finish(), Ok(3));

        let arguments = ArgumentPage::parse(&page).unwrap();
        assert_eq!(arguments.len(), 3);
        assert!(!arguments.is_empty());
        let mut it = arguments.iter();
        assert_eq!(it.size_hint(), (3, Some(3)));
        it.next();
        assert_eq!(it.size_hint(), (2, Some(2)));
        assert_eq!(it.len(), 2);
        it.next();
        it.next();
        assert_eq!(it.size_hint(), (0, Some(0)));
        assert_eq!(it.next(), None);
    }

    /// **Each refusal prints its own cause**, in lower case with no closing period, and serves as
    /// a `core::error::Error` with no source.
    #[test]
    fn each_refusal_prints_its_cause_and_is_an_error() {
        let too_long = BuildPageError::TooLong {
            record_bytes: 9,
            remaining_bytes: 5,
        };
        assert_eq!(
            too_long.to_string(),
            "an argument record of 9 bytes does not fit the 5 bytes left on the argument page"
        );
        let refusals = [
            (ParseError::ForeignMagic, "the page is not an argument page"),
            (
                ParseError::OtherVersion { digit: b'3' },
                "the argument page is of version digit 3, not 2",
            ),
            (
                ParseError::TotalPastPage { total: 5000 },
                "the argument page states 5000 bytes of records, more than it has room for",
            ),
            (
                ParseError::RecordOverruns { offset: 22 },
                "the argument record at byte 22 runs past the stated total",
            ),
            (
                ParseError::CountDisagrees {
                    count: 4,
                    records: 3,
                },
                "the argument page states 4 arguments and holds 3",
            ),
        ];
        for (refusal, text) in refusals {
            assert_eq!(refusal.to_string(), text);
            let error: &dyn core::error::Error = &refusal;
            assert!(error.source().is_none());
        }
        let errors: [&dyn core::error::Error; 1] = [&too_long];
        for error in errors {
            assert!(error.source().is_none());
        }
    }

    /// **A refusal names the bytes the record needed and the bytes left**, after earlier pushes
    /// have used some of the page.
    #[test]
    fn a_refusal_counts_the_bytes_needed_and_left() {
        let mut page = [0; PAGE_BYTES];
        let mut b = PageBuilder::new(&mut page);
        b.push(&[b'x'; 4000]).unwrap();
        assert_eq!(
            b.push(&[b'y'; 100]),
            Err(BuildPageError::TooLong {
                record_bytes: 104,
                remaining_bytes: MAXIMUM_RECORDS_BYTES - 4004
            })
        );
    }

    /// **Two pages are equal when their arguments are**, hash alike then, and the default is the
    /// empty page.
    #[test]
    fn pages_compare_and_hash_by_their_arguments() {
        use std::hash::BuildHasher;
        let hasher = std::collections::hash_map::RandomState::new();
        let one = build(&[b"rg", b"src"]);
        let two = build(&[b"rg", b"src"]);
        let other = build(&[b"rg", b"sr"]);
        let (one, two, other) = (
            ArgumentPage::parse(&one).unwrap(),
            ArgumentPage::parse(&two).unwrap(),
            ArgumentPage::parse(&other).unwrap(),
        );
        assert_eq!(one, two);
        assert_eq!(hasher.hash_one(one), hasher.hash_one(two));
        assert_ne!(one, other);
        assert_eq!(ArgumentPage::default(), ArgumentPage::EMPTY);
        assert!(ArgumentPage::default().is_empty());
        assert_eq!(
            hasher.hash_one(BuildPageError::TooLong {
                record_bytes: 1,
                remaining_bytes: 0
            }),
            hasher.hash_one(BuildPageError::TooLong {
                record_bytes: 1,
                remaining_bytes: 0
            })
        );
        assert_eq!(
            hasher.hash_one(ParseError::OtherVersion { digit: b'3' }),
            hasher.hash_one(ParseError::OtherVersion { digit: b'3' })
        );
    }

    /// **A page prints its arguments, not its bytes**: each one a quoted byte string, with a byte
    /// outside printable ASCII escaped.
    #[test]
    fn a_page_debug_lists_its_arguments() {
        let page = build(&[b"rg", b"a\xff\"b", b""]);
        assert_eq!(
            format!("{:?}", ArgumentPage::parse(&page).unwrap()),
            r#"ArgumentPage ["rg", "a\xff\"b", ""]"#
        );
        assert_eq!(format!("{:?}", ArgumentPage::EMPTY), "ArgumentPage []");
    }

    /// **A page iterates with `for`, by value and by reference**, giving what `iter` gives.
    #[test]
    fn a_page_iterates_by_value_and_by_reference() {
        let page = build(&[b"a", b"bb", b"ccc"]);
        let parsed = ArgumentPage::parse(&page).unwrap();
        let mut by_reference = Vec::new();
        for argument in &parsed {
            by_reference.push(argument);
        }
        let mut by_value = Vec::new();
        for argument in parsed {
            by_value.push(argument);
        }
        let want: Vec<&[u8]> = parsed.iter().collect();
        assert_eq!(by_reference, want);
        assert_eq!(by_value, want);
    }

    /// **`first` and `get` reach one argument**, and answer `None` past the last one or on a page
    /// of no arguments.
    #[test]
    fn first_and_get_reach_one_argument() {
        let page = build(&[b"rg", b"pattern", b"src"]);
        let parsed = ArgumentPage::parse(&page).unwrap();
        assert_eq!(parsed.first(), Some(&b"rg"[..]));
        assert_eq!(parsed.get(0), Some(&b"rg"[..]));
        assert_eq!(parsed.get(1), Some(&b"pattern"[..]));
        assert_eq!(parsed.get(2), Some(&b"src"[..]));
        assert_eq!(parsed.get(3), None);
        assert_eq!(ArgumentPage::EMPTY.first(), None);
        assert_eq!(ArgumentPage::EMPTY.get(0), None);
    }

    /// **A page of no arguments is a valid page**, not a refused one: it carries the magic and
    /// parses to an empty argv with no `argv[0]`.
    #[test]
    fn a_page_of_no_arguments_is_valid() {
        let page = build(&[]);
        assert_eq!(page[..8], MAGIC);
        let parsed = ArgumentPage::parse(&page).unwrap();
        assert!(parsed.is_empty());
        assert_eq!(parsed.first(), None);
    }
}
