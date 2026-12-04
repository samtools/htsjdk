//! BAM auxiliary tags: the binary codec and, above all, the integer type promotion.
//!
//! Ported from `htsjdk.samtools.BinaryTagCodec` and `htsjdk.samtools.SAMBinaryTagAndValue`.
//!
//! This module is where a naive encoder produces a valid BAM that is not htsjdk's BAM. Three
//! independent traps live here, and all three yield files that `samtools` reads without
//! complaint:
//!
//! 1. **Integer width is chosen from the value, not the declared type.** `getIntegerType`
//!    picks the narrowest representation, and its ladder is not the obvious one: 300 is
//!    written as a *signed* short, while 200 is written as an *unsigned* byte.
//! 2. **Tag order is by the packed short, not by the tag string.** `makeBinaryTag` packs the
//!    *second* character into the high byte, so tags sort on their second letter first.
//! 3. **Strings are one byte per UTF-16 unit**, truncated, not encoded.
//! 4. **There is no in-memory `H`.** It decodes into the same `byte[]` a `B` array does, so
//!    every branch that would write one back is dead, and an `H` tag read and rewritten comes
//!    out as a `B` array in both the binary and the text codec.

use std::borrow::Cow;
use std::cell::UnsafeCell;
use std::fmt;
use std::sync::atomic::{AtomicU8, Ordering};

/// `BinaryTagCodec.FIXED_TAG_SIZE`: two bytes of name plus one of type.
pub const FIXED_TAG_SIZE: usize = 3;

/// `BinaryTagCodec.FIXED_BINARY_ARRAY_TAG_SIZE`: element type byte plus 4-byte count.
pub const FIXED_BINARY_ARRAY_TAG_SIZE: usize = 5;

const MAX_INT: i64 = i32::MAX as i64;
const MAX_UINT: i64 = MAX_INT * 2 + 1;
const MAX_SHORT: i64 = i16::MAX as i64;
const MAX_USHORT: i64 = MAX_SHORT * 2 + 1;
const MAX_BYTE: i64 = i8::MAX as i64;
const MAX_UBYTE: i64 = MAX_BYTE * 2 + 1;

/// A two-character tag name, held in htsjdk's packed form.
///
/// The packing is `(char[1] << 8) | char[0]`, so the on-disk little-endian bytes come out as
/// the two characters in reading order, but the **numeric** value used for ordering weights
/// the second character more heavily.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tag(pub i16);

impl Tag {
    /// `SAMTag.makeBinaryTag`.
    pub fn new(name: &[u8; 2]) -> Self {
        Tag(((name[1] as i16) << 8) | name[0] as i16)
    }

    /// The two characters, in reading order, which is also their on-disk order.
    pub fn name(self) -> [u8; 2] {
        [(self.0 & 0xFF) as u8, ((self.0 >> 8) & 0xFF) as u8]
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.name();
        write!(f, "{}{}", n[0] as char, n[1] as char)
    }
}

/// The in-memory representation of a tag value.
///
/// Integers collapse to a single `Int` variant deliberately: htsjdk reaches every integral
/// Java box type through `((Number) value).longValue()`, so `Byte(100)`, `Short(100)` and
/// `Integer(100)` all encode to the same byte. The declared type has no influence. Arrays are
/// the opposite: their element width is taken from the array's class and never narrowed.
#[derive(Debug, Clone, PartialEq)]
pub enum TagValue {
    /// `'A'`, a single printable character.
    Char(u8),
    /// Any integral value. The on-disk type is derived by [`integer_type`].
    Int(i64),
    /// `'f'`.
    Float(f32),
    /// `'Z'`, stored as UTF-16 units because that is what htsjdk measures and truncates.
    Str(String),
    /// `'B'` with element type `c`/`C`, and also what an `'H'` becomes.
    ///
    /// There is no in-memory `H`: htsjdk decodes one into a plain `byte[]`, which is the same
    /// thing a `B` array of signed bytes decodes into, and `getTagValueType` answers `'B'` for it.
    /// Both codecs carry a dead branch for writing `H` back, and `TextTagCodec`'s says so in a
    /// comment. Measured: `XX:H:48656C` re-encodes as `XX:B:c,72,101,108`.
    ByteArray { values: Vec<i8>, unsigned: bool },
    /// `'B'` with element type `s`/`S`.
    ShortArray { values: Vec<i16>, unsigned: bool },
    /// `'B'` with element type `i`/`I`.
    IntArray { values: Vec<i32>, unsigned: bool },
    /// `'B'` with element type `f`. There is no unsigned float, and htsjdk ignores the flag.
    FloatArray(Vec<f32>),
}

/// A tag value could not be encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagError {
    /// `getIntegerType`: "Integer attribute value too large to be encoded in BAM".
    IntegerTooLarge(i64),
    /// `getIntegerType`: "Integer attribute value too negative to be encoded in BAM".
    IntegerTooNegative(i64),
}

/// `BinaryTagCodec.getIntegerType`.
///
/// Reproduced as the same ordered ladder rather than as a set of ranges, because the ladder's
/// order *is* the specification. Reading it as ranges:
///
/// | value | type | width |
/// |---|---|---|
/// | `-2^31 .. -32769` | `i` | 4 |
/// | `-32768 .. -129` | `s` | 2 |
/// | `-128 .. 127` | `c` | 1 |
/// | `128 .. 255` | `C` | 1, unsigned |
/// | `256 .. 32767` | `s` | 2 |
/// | `32768 .. 65535` | `S` | 2, unsigned |
/// | `65536 .. 2^31-1` | `i` | 4 |
/// | `2^31 .. 2^32-1` | `I` | 4, unsigned |
///
/// The non-obvious row is `256 .. 32767`, which takes the **signed** short even though the
/// unsigned one would hold it just as well. An encoder that reasoned "smallest type that
/// fits, preferring unsigned" would emit `S` there and be wrong by one byte of type code on
/// every such tag.
pub fn integer_type(val: i64) -> Result<u8, TagError> {
    if val > MAX_UINT {
        return Err(TagError::IntegerTooLarge(val));
    }
    if val > MAX_INT {
        return Ok(b'I');
    }
    if val > MAX_USHORT {
        return Ok(b'i');
    }
    if val > MAX_SHORT {
        return Ok(b'S');
    }
    if val > MAX_UBYTE {
        return Ok(b's');
    }
    if val > MAX_BYTE {
        return Ok(b'C');
    }
    if val >= i8::MIN as i64 {
        return Ok(b'c');
    }
    if val >= i16::MIN as i64 {
        return Ok(b's');
    }
    if val >= i32::MIN as i64 {
        return Ok(b'i');
    }
    Err(TagError::IntegerTooNegative(val))
}

/// `BinaryTagCodec.getTagValueType`.
pub fn tag_value_type(value: &TagValue) -> Result<u8, TagError> {
    Ok(match value {
        TagValue::Str(_) => b'Z',
        TagValue::Char(_) => b'A',
        TagValue::Float(_) => b'f',
        TagValue::Int(v) => integer_type(*v)?,
        TagValue::ByteArray { .. }
        | TagValue::ShortArray { .. }
        | TagValue::IntArray { .. }
        | TagValue::FloatArray(_) => b'B',
    })
}

/// `StringUtil.stringToBytes`: one byte per UTF-16 code unit, truncated to the low 8 bits.
///
/// Not a UTF-8 encoding and not a lossy-ASCII conversion. `é` (U+00E9) becomes the single
/// byte `0xE9`, and a supplementary character becomes its two surrogate halves truncated to
/// two bytes. This is faithful to htsjdk, which is the only property that matters here. An ASCII
/// string, which almost every tag holds, has one UTF-16 unit per byte and is its own bytes.
fn write_string_bytes(out: &mut Vec<u8>, s: &str) {
    if s.is_ascii() {
        out.extend_from_slice(s.as_bytes());
    } else {
        out.extend(s.encode_utf16().map(|u| (u & 0xFF) as u8));
    }
}

/// Whether `write_tag` writes `value` as bytes that read back as `value`: not a NaN, which equals
/// nothing, nor a string with a NUL in it or beyond ASCII; the other types take the long way.
fn reads_back_as_written(value: &TagValue) -> bool {
    match value {
        TagValue::Int(_) | TagValue::Char(_) => true,
        TagValue::Float(f) => !f.is_nan(),
        TagValue::Str(s) => s.is_ascii() && !s.as_bytes().contains(&0),
        _ => false,
    }
}

/// `String.length()`: the UTF-16 units [`write_string_bytes`] writes a byte each for.
fn utf16_len(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

/// `BinaryTagCodec.getBinaryValueSize`.
pub fn binary_value_size(value: &TagValue) -> Result<usize, TagError> {
    Ok(match value {
        // `String.length()` is UTF-16 units, matching `write_string_bytes` byte for byte.
        TagValue::Str(s) => utf16_len(s) + 1,
        TagValue::Char(_) => 1,
        TagValue::Float(_) => 4,
        TagValue::Int(v) => match integer_type(*v)? {
            b'I' | b'i' => 4,
            b's' | b'S' => 2,
            b'c' | b'C' => 1,
            t => unreachable!("integer_type returned {}", t as char),
        },
        TagValue::ByteArray { values, .. } => values.len() + FIXED_BINARY_ARRAY_TAG_SIZE,
        TagValue::ShortArray { values, .. } => values.len() * 2 + FIXED_BINARY_ARRAY_TAG_SIZE,
        TagValue::IntArray { values, .. } => values.len() * 4 + FIXED_BINARY_ARRAY_TAG_SIZE,
        TagValue::FloatArray(values) => values.len() * 4 + FIXED_BINARY_ARRAY_TAG_SIZE,
    })
}

/// `BinaryTagCodec.getTagSize`.
pub fn tag_size(value: &TagValue) -> Result<usize, TagError> {
    Ok(FIXED_TAG_SIZE + binary_value_size(value)?)
}

/// `BinaryTagCodec.writeTag`.
pub fn write_tag(out: &mut Vec<u8>, tag: Tag, value: &TagValue) -> Result<(), TagError> {
    out.extend_from_slice(&tag.0.to_le_bytes());
    let ty = tag_value_type(value)?;
    out.push(ty);

    match value {
        TagValue::Str(s) => {
            write_string_bytes(out, s);
            out.push(0);
        }
        TagValue::Char(c) => out.push(*c),
        TagValue::Float(f) => out.extend_from_slice(&f.to_le_bytes()),
        TagValue::Int(v) => match ty {
            // `writeUInt`: the low 32 bits, which for a value above i32::MAX is the
            // two's-complement pattern a signed write would also have produced.
            b'I' | b'i' => out.extend_from_slice(&(*v as i32).to_le_bytes()),
            b's' | b'S' => out.extend_from_slice(&(*v as i16).to_le_bytes()),
            b'c' | b'C' => out.push(*v as u8),
            _ => unreachable!(),
        },
        TagValue::ByteArray { values, unsigned } => {
            out.push(if *unsigned { b'C' } else { b'c' });
            out.extend_from_slice(&(values.len() as i32).to_le_bytes());
            for v in values {
                out.push(*v as u8);
            }
        }
        TagValue::ShortArray { values, unsigned } => {
            out.push(if *unsigned { b'S' } else { b's' });
            out.extend_from_slice(&(values.len() as i32).to_le_bytes());
            for v in values {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        TagValue::IntArray { values, unsigned } => {
            out.push(if *unsigned { b'I' } else { b'i' });
            out.extend_from_slice(&(values.len() as i32).to_le_bytes());
            for v in values {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        TagValue::FloatArray(values) => {
            // No unsigned float: htsjdk writes 'f' unconditionally, ignoring the flag.
            out.push(b'f');
            out.extend_from_slice(&(values.len() as i32).to_le_bytes());
            for v in values {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    Ok(())
}

/// A tag list in the order htsjdk keeps it.
///
/// `SAMBinaryTagAndValue.insert` maintains a linked list sorted ascending by the packed short,
/// with an equal tag *replacing* rather than duplicating. `BAMRecordCodec.encode` then walks
/// that list, so the sort order is the write order.
///
/// A record read from a file htsjdk did not write may carry its tags in an order, or with integer
/// types, that the sorted list would not reproduce. htsjdk writes such a record from the bytes it
/// read for as long as nothing is set on it (`BAMRecord.getVariableBinaryRepresentation`), so the
/// block is kept beside the list until the first [`Self::insert`] or [`Self::remove`]. A block
/// the list already reproduces is not kept: its record re-encodes to the same bytes either way.
///
/// A block the list would reproduce is kept instead of the list, which is made the first time
/// anything asks for a reference into it. The block stays until the record changes, because a
/// thread may be reading it with no lock. A tool that only passes records through never pays for a list, and [`Self::find`] and
/// [`Self::decoded`] answer without leaving one behind. Only a block [`canonical_tag_count`] has
/// walked is kept this way, and the walk refuses nothing: whatever it does not vouch for goes
/// through [`Self::read_checked`], so a refusal is the same refusal, at the same moment.
///
/// One record takes 48 bytes of this inline, and a list, a block and a lock each cost nothing they
/// are not using. Three bits say what the two cells hold:
///
///  * `block` is never written through `&self`, so it is read with no lock. Records handed to several
///    threads are read by all of them at once, and a lock would move the record's cache line between
///    them for every tag looked up.
///  * `MADE` is set once and never cleared through `&self`. From then on `entries` is the list and
///    nothing writes it through `&self`. Before it, `entries` is reached only under `LOCKED`.
///  * Without `MADE` or `RAW`, `block` is a canonical block or nothing.
///  * `RAW` says that `block` is the block read, followed by the eight bytes of its prefix hash, and
///    changes only through `&mut self`. Without `MADE` the list is made from that block, as
///    `BAMRecord` parses its tags on first access: a block that is not canonical, which is what
///    aligners write, costs one copy and no parse until something looks.
#[derive(Default)]
pub struct Tags {
    state: AtomicU8,
    entries: UnsafeCell<Vec<(Tag, TagValue)>>,
    block: UnsafeCell<Option<Box<[u8]>>>,
}

const LOCKED: u8 = 1;
const MADE: u8 = 2;
const RAW: u8 = 4;
/// Above those bits, while a canonical block is what is held, how many tags it has: what the walk
/// that vouched for it found, so that making the list need not walk it again. Zero says it did not
/// fit.
const COUNT_SHIFT: u8 = 3;

/// The state bits for a block of `count` tags.
fn count_bits(count: usize) -> u8 {
    if count < 1 << (8 - COUNT_SHIFT) {
        (count as u8) << COUNT_SHIFT
    } else {
        0
    }
}

/// The width of a kept block's prefix hash, which sits after its bytes.
const RAW_HASH_SIZE: usize = size_of::<u64>();

// SAFETY: `entries` is written through `&self` only under `LOCKED` and before `MADE` is published,
// and read after it. `block` is not written through `&self`: the rules on `Tags`. What they hold is
// `Sync`.
unsafe impl Sync for Tags where Vec<(Tag, TagValue)>: Sync {}

/// Holding `LOCKED`, which it lets go even if the holder panics. The list is made through `&self`,
/// and `std::sync::Mutex` allocates on some platforms for each one locked, which is the very thing a
/// record is trying not to do. Nothing waits here but another thread making the same record's list
/// in the same instant, and only for a short decode, so spinning is enough. Nothing under the lock
/// takes it again.
struct Locked<'a>(&'a AtomicU8);

impl<'a> Locked<'a> {
    #[inline]
    fn take(state: &'a AtomicU8) -> Self {
        while state.fetch_or(LOCKED, Ordering::Acquire) & LOCKED != 0 {
            while state.load(Ordering::Relaxed) & LOCKED != 0 {
                std::hint::spin_loop();
            }
        }
        Self(state)
    }
}

impl Drop for Locked<'_> {
    #[inline]
    fn drop(&mut self) {
        self.0.fetch_and(!LOCKED, Ordering::Release);
    }
}

/// A clone taken while another thread is decoding waits for that thread's list rather than seeing
/// neither.
impl Clone for Tags {
    fn clone(&self) -> Self {
        if let Some(entries) = self.made() {
            return Self {
                state: AtomicU8::new(self.state.load(Ordering::Acquire) & (MADE | RAW)),
                entries: UnsafeCell::new(entries.clone()),
                // A block is only worth a copy as the block read: otherwise the list has it all.
                // SAFETY: nothing writes this cell through `&self`.
                block: UnsafeCell::new(if self.holds_raw() {
                    unsafe { &*self.block.get() }.clone()
                } else {
                    None
                }),
            };
        }
        // SAFETY: nothing writes this cell through `&self`.
        match unsafe { &*self.block.get() }.clone() {
            Some(block) => Self {
                state: AtomicU8::new(self.state.load(Ordering::Relaxed) & !(LOCKED | MADE)),
                entries: UnsafeCell::default(),
                block: UnsafeCell::new(Some(block)),
            },
            None => {
                let mut clone = Self::default();
                *clone.entries.get_mut() = self.entries().clone();
                *clone.state.get_mut() = MADE;
                clone
            }
        }
    }
}

impl fmt::Debug for Tags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tags")
            .field("entries", &self.decoded())
            .field("raw", &self.raw_parts())
            .finish()
    }
}

/// Two tag lists are equal when they hold the same tags: how they were read is not part of it.
impl PartialEq for Tags {
    fn eq(&self, other: &Self) -> bool {
        self.decoded() == other.decoded()
    }
}

/// A fixed, seedless hash, so a record hashes the same way when it is read and when it is written.
/// Eight bytes a step, each step a bijection of the state, so a record changed in one word always
/// hashes differently. It is never stored: only the process that read a record compares it.
pub(crate) fn prefix_hash(bytes: &[u8]) -> u64 {
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let step = |hash: u64, word: u64| (hash ^ word).wrapping_mul(K).rotate_left(29);
    let (words, rest) = bytes.as_chunks::<8>();
    let mut tail = [0u8; 8];
    tail[..rest.len()].copy_from_slice(rest);
    let hash = words
        .iter()
        .fold(0xcbf2_9ce4_8422_2325 ^ bytes.len() as u64, |hash, word| {
            step(hash, u64::from_le_bytes(*word))
        });
    let hash = step(hash, u64::from_le_bytes(tail));
    (hash ^ (hash >> 32)).wrapping_mul(K)
}

/// Where the first NUL is. A tag's string is a few bytes to a few dozen, where std's `memchr`
/// spends more on aligning than on looking: this reads eight bytes at a time from the start.
#[inline]
fn nul_at(bytes: &[u8]) -> Option<usize> {
    const LOW: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    let mut at = 0;
    while let Some(word) = bytes.get(at..at + 8) {
        let word = u64::from_le_bytes(word.try_into().expect("eight"));
        // The lowest byte flagged is the first zero: a borrow only flags bytes above one.
        let zeros = word.wrapping_sub(LOW) & !word & HIGH;
        if zeros != 0 {
            return Some(at + (zeros.trailing_zeros() / 8) as usize);
        }
        at += 8;
    }
    bytes[at..].iter().position(|&b| b == 0).map(|i| at + i)
}

impl Tags {
    pub fn new() -> Self {
        Self::default()
    }

    fn from_block(block: Option<Box<[u8]>>, count: usize) -> Self {
        Self {
            state: AtomicU8::new(count_bits(count)),
            block: UnsafeCell::new(block),
            ..Self::default()
        }
    }

    /// The list, if it has been made.
    #[inline]
    fn made(&self) -> Option<&Vec<(Tag, TagValue)>> {
        // SAFETY: `MADE` was published with `Release` after the list was written, and nothing
        // writes `entries` through `&self` from then on.
        (self.state.load(Ordering::Acquire) & MADE != 0).then(|| unsafe { &*self.entries.get() })
    }

    /// `f` of the canonical block, if the list has not been made yet and the record holds one.
    #[inline]
    fn with_block<T>(&self, f: impl FnOnce(&[u8]) -> T) -> Option<T> {
        if self.state.load(Ordering::Acquire) & (MADE | RAW) != 0 {
            return None;
        }
        // SAFETY: nothing writes this cell through `&self`.
        unsafe { &*self.block.get() }.as_deref().map(f)
    }

    /// `f` of the block as read and whether it is the kept, non-canonical one, if no list is made.
    #[inline]
    fn with_unread<T>(&self, f: impl FnOnce(&[u8], bool) -> T) -> Option<T> {
        let state = self.state.load(Ordering::Acquire);
        if state & MADE != 0 {
            return None;
        }
        // SAFETY: nothing writes this cell through `&self`.
        let block = unsafe { &*self.block.get() }.as_deref()?;
        Some(if state & RAW != 0 {
            f(&block[..block.len() - RAW_HASH_SIZE], true)
        } else {
            f(block, false)
        })
    }

    /// The list, made from the block the first time it is wanted.
    #[inline]
    fn entries(&self) -> &Vec<(Tag, TagValue)> {
        if let Some(entries) = self.made() {
            return entries;
        }
        self.make_entries()
    }

    #[cold]
    fn make_entries(&self) -> &Vec<(Tag, TagValue)> {
        let _locked = Locked::take(&self.state);
        if self.state.load(Ordering::Relaxed) & MADE == 0 {
            // SAFETY: `LOCKED` is held and `MADE` is not set, so nothing else reaches `entries`, and
            // nothing writes `block` through `&self`.
            unsafe {
                if let Some(bytes) = &*self.block.get() {
                    let state = self.state.load(Ordering::Relaxed);
                    *self.entries.get() = if state & RAW != 0 {
                        let tags = &bytes[..bytes.len() - RAW_HASH_SIZE];
                        let (mut read, _) = Self::read_checked(tags)
                            .expect("a block is kept only once it was walked");
                        std::mem::take(read.entries.get_mut())
                    } else {
                        decode_canonical(bytes, (state >> COUNT_SHIFT) as usize)
                    };
                }
            }
            self.state.fetch_or(MADE, Ordering::Release);
        }
        // SAFETY: `MADE` is set, by this thread or by one whose `Release` the lock has synchronised
        // with, and nothing writes `entries` through `&self` from then on.
        unsafe { &*self.entries.get() }
    }

    /// Room for `count` tags, for a caller about to insert that many.
    pub(crate) fn with_capacity(count: usize) -> Self {
        Self {
            state: AtomicU8::new(MADE),
            entries: UnsafeCell::new(Vec::with_capacity(count)),
            block: UnsafeCell::new(None),
        }
    }

    /// Trades the list for the bytes it writes, when reading those bytes back gives this very list:
    /// what a reader does that had to build the list to find out what a record holds, and will
    /// probably not be asked again. It changes what the record costs and nothing it answers.
    pub fn compact(&mut self) {
        let state = *self.state.get_mut();
        let holds_only_a_block = state & MADE == 0 && self.block.get_mut().is_some();
        if holds_only_a_block || state & RAW != 0 || self.is_empty() {
            return;
        }
        let mut block = Vec::new();
        if self.write(&mut block).is_err() {
            return;
        }
        // The list is sorted and unique and `write_tag` picks each integer's narrowest type, so
        // these values read back as themselves without reading the block back to see.
        if self
            .entries()
            .iter()
            .all(|(_, value)| reads_back_as_written(value))
        {
            let count = self.entries().len();
            *self = Self::from_block(Some(block.into_boxed_slice()), count);
            return;
        }
        let Some(count) = canonical_tag_count(&block) else {
            return;
        };
        if decode_canonical(&block, count) == *self.entries() {
            *self = Self::from_block(Some(block.into_boxed_slice()), count);
        }
    }

    /// The list for changing, which makes any kept bytes stale.
    fn entries_mut(&mut self) -> &mut Vec<(Tag, TagValue)> {
        self.entries();
        self.forget_raw();
        self.entries.get_mut()
    }

    /// Every tag in order, leaving no list behind when none has been made: what a caller wants
    /// that looks at each record's tags once.
    pub fn decoded(&self) -> Cow<'_, [(Tag, TagValue)]> {
        let count = (self.state.load(Ordering::Relaxed) >> COUNT_SHIFT) as usize;
        match self.with_block(|block| decode_canonical(block, count)) {
            Some(entries) => Cow::Owned(entries),
            None => Cow::Borrowed(self.entries()),
        }
    }

    /// Each tag's name, type and value bytes, in the list's order, read from the block as it is:
    /// for a caller that looks at each record's tags once. `None` when only the list can say that
    /// order (a kept block with tags out of order or repeated, an `H`, an `F` array) and when the
    /// list is made already.
    pub fn in_block_order(&self) -> Option<Vec<(Tag, u8, &[u8])>> {
        let state = self.state.load(Ordering::Acquire);
        if state & MADE != 0 {
            return None;
        }
        // SAFETY: nothing writes this cell through `&self`.
        let block = unsafe { &*self.block.get() }.as_deref().unwrap_or_default();
        let raw = state & RAW != 0;
        let block = if raw {
            &block[..block.len() - RAW_HASH_SIZE]
        } else {
            block
        };
        let mut tags = Vec::with_capacity(16);
        let mut at = 0;
        while at < block.len() {
            let tag = Tag(i16::from_le_bytes([block[at], block[at + 1]]));
            let ty = block[at + 2];
            if raw && tags.last().is_some_and(|(last, _, _)| *last >= tag) {
                return None;
            }
            at += 3;
            let (width, used) = match ty {
                b'Z' => {
                    let end =
                        nul_at(&block[at..]).expect("a block is kept only once it was walked");
                    (end, end + 1)
                }
                b'H' => return None,
                _ => {
                    let width = canonical_value_width(block, at, ty)?;
                    (width, width)
                }
            };
            tags.push((tag, ty, &block[at..at + width]));
            at += used;
        }
        Some(tags)
    }

    /// [`Self::get`], leaving no list behind when none has been made.
    pub fn find(&self, tag: Tag) -> Option<Cow<'_, TagValue>> {
        match self.with_unread(|block, raw| find_in(block, raw, tag)) {
            Some(value) => value.map(Cow::Owned),
            None => self.get(tag).map(Cow::Borrowed),
        }
    }

    /// Whether the record holds `tag`, decoding nothing and leaving no list behind.
    pub fn contains(&self, tag: Tag) -> bool {
        match self.with_unread(|block, raw| locate(block, raw, tag).is_some()) {
            Some(found) => found,
            None => self.get(tag).is_some(),
        }
    }

    /// `f` of the string `tag` holds, or of `None` if it holds no string: [`Self::find`] for a
    /// caller that only looks at the text, with no copy of it when it is ASCII. `f` runs holding
    /// the record's lock, so it must not reach these tags again.
    pub fn with_str<T>(&self, tag: Tag, f: impl FnOnce(Option<&str>) -> T) -> T {
        let mut f = Some(f);
        let in_block = self.with_unread(|block, raw| {
            let f = f.take().expect("taken once");
            match locate(block, raw, tag) {
                Some((b'Z', at)) => {
                    let mut cursor = Cursor { bytes: block, at };
                    let bytes = cursor
                        .null_terminated_bytes()
                        .expect("a block is kept only once it was walked");
                    if bytes.is_ascii() {
                        // SAFETY: ASCII is UTF-8.
                        f(Some(unsafe { std::str::from_utf8_unchecked(bytes) }))
                    } else {
                        let text: String = bytes.iter().map(|b| *b as char).collect();
                        f(Some(&text))
                    }
                }
                _ => f(None),
            }
        });
        match in_block {
            Some(answer) => answer,
            None => {
                let f = f.take().expect("the block did not take it");
                match self.get(tag) {
                    Some(TagValue::Str(text)) => f(Some(text)),
                    _ => f(None),
                }
            }
        }
    }

    /// [`Self::with_str`] of several tags in one walk of the block: `f` of the string each tag
    /// holds, in the order asked. A caller reading three tags of every record walks it once, not
    /// three times. `f` runs holding the record's lock, so it must not reach these tags again.
    pub fn with_strs<const N: usize, T>(
        &self,
        tags: [Tag; N],
        f: impl FnOnce([Option<&str>; N]) -> T,
    ) -> T {
        let mut f = Some(f);
        let in_block = self.with_unread(|block, raw| {
            let f = f.take().expect("taken once");
            let texts = locate_all(block, raw, tags).map(|found| match found {
                Some((b'Z', at)) => {
                    let mut cursor = Cursor { bytes: block, at };
                    let bytes = cursor
                        .null_terminated_bytes()
                        .expect("a block is kept only once it was walked");
                    Some(if bytes.is_ascii() {
                        // SAFETY: ASCII is UTF-8.
                        Cow::Borrowed(unsafe { std::str::from_utf8_unchecked(bytes) })
                    } else {
                        Cow::Owned(bytes.iter().map(|b| *b as char).collect::<String>())
                    })
                }
                _ => None,
            });
            f(texts.each_ref().map(|text| text.as_deref()))
        });
        match in_block {
            Some(answer) => answer,
            None => {
                let f = f.take().expect("the block did not take it");
                f(tags.map(|tag| match self.get(tag) {
                    Some(TagValue::Str(text)) => Some(text.as_str()),
                    _ => None,
                }))
            }
        }
    }

    fn look_up(entries: &[(Tag, TagValue)], tag: Tag) -> Option<&TagValue> {
        entries
            .binary_search_by_key(&tag, |(t, _)| *t)
            .ok()
            .map(|i| &entries[i].1)
    }

    /// `SAMBinaryTagAndValue.insert`: sorted insert, replacing on an equal tag. Like
    /// `setAttribute`, it makes the record stale whatever the value: the block read is dropped.
    pub fn insert(&mut self, tag: Tag, value: TagValue) {
        let Some(value) = self.insert_in_block(tag, value) else {
            return;
        };
        let entries = self.entries_mut();
        match entries.binary_search_by_key(&tag, |(t, _)| *t) {
            Ok(i) => entries[i] = (tag, value),
            Err(i) => entries.insert(i, (tag, value)),
        }
    }

    /// What a change does first to a kept, non-canonical block, which it makes stale: the
    /// canonical block its list writes, when [`canonicalized`] can say so without the list.
    fn settle_raw(&mut self) {
        if *self.state.get_mut() & (MADE | RAW) != RAW {
            return;
        }
        let canonical = self.raw_parts().and_then(|(tags, _)| canonicalized(tags));
        if let Some((block, count)) = canonical {
            *self = Self::from_block(Some(block.into_boxed_slice()), count);
        }
    }

    /// [`Self::insert`] into a canonical block that no list has been made of: the tag's bytes
    /// spliced in where the list would write them, so the block stays canonical and unparsed, as
    /// the list it reads back as is the list `insert` would have made. `value` comes back where
    /// that cannot be vouched for: a list is held, the block is not canonical, or the tag's bytes
    /// do not read back as `value` (a NaN, a string beyond Latin-1).
    fn insert_in_block(&mut self, tag: Tag, value: TagValue) -> Option<TagValue> {
        self.settle_raw();
        let state = *self.state.get_mut();
        // An empty list is built by inserting, which is no place for a block per tag.
        if state & (MADE | RAW) != 0 || self.block.get_mut().is_none() {
            return Some(value);
        }
        let mut piece = Vec::new();
        let round_trips = write_tag(&mut piece, tag, &value).is_ok()
            && (reads_back_as_written(&value)
                || canonical_tag_count(&piece) == Some(1)
                    && decode_canonical(&piece, 1)[0].1 == value);
        if !round_trips {
            return Some(value);
        }
        let block = self.block.get_mut().as_deref().expect("checked above");
        let vouched = "a block is kept only once it was walked";
        let mut at = 0;
        let width =
            |at: usize| 3 + canonical_value_width(block, at + 3, block[at + 2]).expect(vouched);
        while at < block.len() && Tag(i16::from_le_bytes([block[at], block[at + 1]])) < tag {
            at += width(at);
        }
        let replaced =
            at < block.len() && Tag(i16::from_le_bytes([block[at], block[at + 1]])) == tag;
        let end = if replaced { at + width(at) } else { at };
        // The count the state carries, zero for one too big to carry, which stays unknown.
        let count = match (state >> COUNT_SHIFT) as usize {
            0 => 0,
            count => count + usize::from(!replaced),
        };
        let spliced = [&block[..at], &piece, &block[end..]].concat();
        *self = Self::from_block(Some(spliced.into_boxed_slice()), count);
        None
    }

    pub fn get(&self, tag: Tag) -> Option<&TagValue> {
        Self::look_up(self.entries(), tag)
    }

    /// `SAMRecord.setAttribute(tag, null)`: drop the tag if present.
    pub fn remove(&mut self, tag: Tag) {
        self.settle_raw();
        // A canonical block without the tag is what removing it leaves: no list need be made.
        if *self.state.get_mut() & (MADE | RAW) == 0 && !self.contains(tag) {
            return;
        }
        let entries = self.entries_mut();
        if let Ok(i) = entries.binary_search_by_key(&tag, |(t, _)| *t) {
            entries.remove(i);
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &(Tag, TagValue)> {
        self.entries().iter()
    }

    pub fn len(&self) -> usize {
        self.entries().len()
    }

    pub fn is_empty(&self) -> bool {
        // A block read is kept only when it is not canonical, which an empty one is.
        !self.holds_raw() && self.with_block(|_| ()).is_none() && self.entries().is_empty()
    }

    /// `SAMRecord.eagerDecode()`, which drops the bytes read: what a reader opened with
    /// `EAGERLY_DECODE` hands over, and what a tool that decodes eagerly writes canonically.
    pub fn forget_raw(&mut self) {
        if self.holds_raw() {
            self.entries();
        }
        let state = self.state.get_mut();
        if *state & MADE != 0 {
            *state &= !RAW;
            *self.block.get_mut() = None;
        }
    }

    /// Keep the block read, for a record whose name, cigar, bases and qualities hash to
    /// `prefix_hash`. For tests: a list made first, then a block kept beside it.
    #[cfg(test)]
    pub(crate) fn keep_raw(&mut self, tags: &[u8], prefix_hash: u64) {
        self.entries();
        let mut kept = Vec::with_capacity(tags.len() + RAW_HASH_SIZE);
        kept.extend_from_slice(tags);
        kept.extend_from_slice(&prefix_hash.to_le_bytes());
        *self.block.get_mut() = Some(kept.into_boxed_slice());
        *self.state.get_mut() |= RAW;
    }

    /// Whether a block read is still held, which only a non-canonical one ever is.
    pub fn holds_raw(&self) -> bool {
        self.state.load(Ordering::Acquire) & RAW != 0
    }

    /// The block read and its prefix hash, if one is held.
    fn raw_parts(&self) -> Option<(&[u8], u64)> {
        if !self.holds_raw() {
            return None;
        }
        // SAFETY: nothing writes this cell through `&self`.
        let kept = unsafe { &*self.block.get() }.as_deref()?;
        let (tags, hash) = kept.split_at(kept.len() - RAW_HASH_SIZE);
        Some((
            tags,
            u64::from_le_bytes(hash.try_into().expect("split at its width")),
        ))
    }

    /// The kept block's length, if one is held: measuring it costs no list.
    pub(crate) fn raw_len(&self) -> Option<usize> {
        self.raw_parts().map(|(tags, _)| tags.len())
    }

    /// The block read, if the record's other variable fields still hash to what they were.
    pub(crate) fn raw_for(&self, prefix_hash: u64) -> Option<&[u8]> {
        self.raw_parts()
            .filter(|(_, hash)| *hash == prefix_hash)
            .map(|(tags, _)| tags)
    }

    /// Total on-disk size, as `BAMRecordCodec.encode` accumulates it.
    pub fn binary_size(&self) -> Result<usize, TagError> {
        if let Some(size) = self.with_block(<[u8]>::len) {
            return Ok(size);
        }
        self.entries().iter().map(|(_, v)| tag_size(v)).sum()
    }

    pub fn write(&self, out: &mut Vec<u8>) -> Result<(), TagError> {
        if self
            .with_block(|block| out.extend_from_slice(block))
            .is_some()
        {
            return Ok(());
        }
        for (tag, value) in self.entries() {
            write_tag(out, *tag, value)?;
        }
        Ok(())
    }

    /// `BinaryTagCodec.readTags`: a whole tag block, in the order htsjdk gives it back.
    ///
    /// The block carries no count and no length of its own: it is read until the bytes run out,
    /// which is why the CRAM slice header's tag section can only be delimited by its block.
    pub fn read(bytes: &[u8]) -> Result<Self, TagReadError> {
        Ok(Self::read_checked(bytes)?.0)
    }

    /// What a record read from a file holds: the block itself, when [`canonical_tag_count`] vouches
    /// for it, and otherwise [`Self::read_checked`] and whatever bytes that says to keep.
    pub(crate) fn read_lazily(bytes: &[u8], prefix: &[u8]) -> Result<Self, TagReadError> {
        if let Some(count) = canonical_tag_count(bytes) {
            return Ok(Self::from_block(
                (!bytes.is_empty()).then(|| bytes.into()),
                count,
            ));
        }
        // Real aligner output lands here: `BAMRecord` keeps such a block unparsed, and so does this,
        // once a walk that refuses exactly what `read_checked` refuses has been over it.
        if !walk_checked(bytes)? {
            let mut kept = Vec::with_capacity(bytes.len() + RAW_HASH_SIZE);
            kept.extend_from_slice(bytes);
            kept.extend_from_slice(&prefix_hash(prefix).to_le_bytes());
            return Ok(Self {
                state: AtomicU8::new(RAW),
                entries: UnsafeCell::default(),
                block: UnsafeCell::new(Some(kept.into_boxed_slice())),
            });
        }
        Ok(Self::read_checked(bytes)?.0)
    }

    /// [`Self::read`], and whether writing the list back gives the same bytes: tags strictly
    /// ascending by the packed short, every integer in the type `getIntegerType` would pick, and
    /// no `H` (which comes back as a `B` array).
    pub(crate) fn read_checked(bytes: &[u8]) -> Result<(Self, bool), TagReadError> {
        let mut cursor = Cursor { bytes, at: 0usize };
        let mut tags = Self::new();
        let mut canonical = true;
        let mut previous: Option<Tag> = None;
        while cursor.at < cursor.bytes.len() {
            let tag = Tag(cursor.i16()?);
            let ty = cursor.u8()?;
            let value = if ty == b'B' {
                read_array(&mut cursor)?
            } else {
                read_single_value(ty, &mut cursor)?
            };
            if canonical {
                canonical = previous.is_none_or(|p| p < tag)
                    && match &value {
                        TagValue::Int(v) => integer_type(*v).is_ok_and(|t| t == ty),
                        TagValue::ByteArray { .. } => ty == b'B',
                        _ => true,
                    };
            }
            previous = Some(tag);
            // `insert` is htsjdk's own: sorted by the packed short, and an equal tag *replaces*.
            tags.insert(tag, value);
        }
        Ok((tags, canonical))
    }
}

/// [`Tags::read_checked`] without the list: the same refusal at the same byte, else whether the
/// block is canonical. Only `H` is decoded, for the hex refusals it can raise.
fn walk_checked(bytes: &[u8]) -> Result<bool, TagReadError> {
    let mut cursor = Cursor { bytes, at: 0usize };
    let mut canonical = true;
    let mut previous: Option<Tag> = None;
    while cursor.at < cursor.bytes.len() {
        let tag = Tag(cursor.i16()?);
        let ty = cursor.u8()?;
        let fits = match ty {
            b'B' => {
                let array_type = cursor.u8()?;
                let length = cursor.i32()?;
                let width = match array_type.to_ascii_lowercase() {
                    b'c' => 1,
                    b's' => 2,
                    b'i' | b'f' => 4,
                    _ => return Err(TagReadError::UnrecognizedArrayType(array_type)),
                };
                if length < 0 {
                    return Err(TagReadError::NegativeArraySize(length));
                }
                cursor.take(length as usize * width)?;
                true
            }
            b'Z' => cursor.null_terminated_bytes().map(|_| true)?,
            b'A' => cursor.u8().map(|_| true)?,
            b'f' => cursor.f32().map(|_| true)?,
            b'c' => integer_type(i64::from(cursor.u8()? as i8)) == Ok(ty),
            b'C' => integer_type(i64::from(cursor.u8()?)) == Ok(ty),
            b's' => integer_type(i64::from(cursor.i16()?)) == Ok(ty),
            b'S' => integer_type(i64::from(cursor.i16()?) & 0xFFFF) == Ok(ty),
            b'i' => integer_type(i64::from(cursor.i32()?)) == Ok(ty),
            b'I' => integer_type(i64::from(cursor.i32()?) & 0xFFFF_FFFF) == Ok(ty),
            b'H' => read_single_value(ty, &mut cursor).map(|_| false)?,
            other => return Err(TagReadError::UnrecognizedType(other)),
        };
        canonical &= fits && previous.is_none_or(|p| p < tag);
        previous = Some(tag);
    }
    Ok(canonical)
}

/// How many tags a block holds, if it certainly reads without a refusal and writes back as the same
/// bytes: what [`Tags::read_checked`] calls canonical, without the strings and the list.
///
/// It only has to be right when it answers: anything out of the ordinary is `None`, which sends the
/// block down the road that knows how to refuse it. That covers `H`, and an `F` array, whose type
/// letter the list does not keep.
fn canonical_tag_count(bytes: &[u8]) -> Option<usize> {
    let mut at = 0;
    let mut count = 0;
    let mut previous = None;
    while at < bytes.len() {
        let head: [u8; 3] = bytes.get(at..at + 3)?.try_into().expect("three");
        let tag = Tag(i16::from_le_bytes([head[0], head[1]]));
        if previous.is_some_and(|p| p >= tag) {
            return None;
        }
        previous = Some(tag);
        let ty = head[2];
        at += 3;
        let int_value = |at: usize, width: usize| -> Option<u32> {
            let mut word = [0u8; 4];
            word[..width].copy_from_slice(bytes.get(at..at + width)?);
            Some(u32::from_le_bytes(word))
        };
        if matches!(ty, b'c' | b'C' | b's' | b'S' | b'i' | b'I') {
            let value = match ty {
                b'c' => i64::from(int_value(at, 1)? as u8 as i8),
                b'C' => i64::from(int_value(at, 1)?),
                b's' => i64::from(int_value(at, 2)? as u16 as i16),
                b'S' => i64::from(int_value(at, 2)?),
                b'i' => i64::from(int_value(at, 4)? as i32),
                _ => i64::from(int_value(at, 4)?),
            };
            if integer_type(value) != Ok(ty) {
                return None;
            }
        }
        at += canonical_value_width(bytes, at, ty)?;
        if at > bytes.len() {
            return None;
        }
        count += 1;
    }
    Some(count)
}

/// How many bytes the value of type `ty` at `at` takes, for the types a canonical block can hold.
fn canonical_value_width(bytes: &[u8], at: usize, ty: u8) -> Option<usize> {
    Some(match ty {
        b'Z' => nul_at(bytes.get(at..)?)? + 1,
        b'A' | b'c' | b'C' => 1,
        b's' | b'S' => 2,
        b'f' | b'i' | b'I' => 4,
        b'B' => {
            let width = match *bytes.get(at)? {
                b'c' | b'C' => 1,
                b's' | b'S' => 2,
                b'i' | b'I' | b'f' => 4,
                _ => return None,
            };
            let length: [u8; 4] = bytes.get(at + 1..at + 5)?.try_into().expect("four");
            5 + usize::try_from(i32::from_le_bytes(length))
                .ok()?
                .checked_mul(width)?
        }
        _ => return None,
    })
}

/// The value of one tag in a block [`canonical_tag_count`] vouched for, or a `raw` one
/// [`walk_checked`] went over.
fn find_in(block: &[u8], raw: bool, wanted: Tag) -> Option<TagValue> {
    let (ty, at) = locate(block, raw, wanted)?;
    let mut cursor = Cursor { bytes: block, at };
    let value = if ty == b'B' {
        read_array(&mut cursor)
    } else {
        read_single_value(ty, &mut cursor)
    };
    Some(value.expect("a block is kept only once it was walked"))
}

/// [`locate_in_canonical`], or for a `raw` block in any order the *last* tag of that name: the one
/// `insert` would have left in the list.
fn locate(block: &[u8], raw: bool, wanted: Tag) -> Option<(u8, usize)> {
    if !raw {
        return locate_in_canonical(block, wanted);
    }
    let (mut at, mut found) = (0, None);
    while at < block.len() {
        let tag = Tag(i16::from_le_bytes([block[at], block[at + 1]]));
        let ty = block[at + 2];
        at += 3;
        if tag == wanted {
            found = Some((ty, at));
        }
        at += raw_value_width(block, at, ty);
    }
    found
}

/// How many bytes the value of type `ty` at `at` takes in a block [`walk_checked`] went over.
fn raw_value_width(block: &[u8], at: usize, ty: u8) -> usize {
    let vouched = "a block is kept only once it was walked";
    match ty {
        b'Z' | b'H' => nul_at(&block[at..]).expect(vouched) + 1,
        b'B' if block[at] == b'F' => {
            let length: [u8; 4] = block[at + 1..at + 5].try_into().expect("four");
            5 + 4 * u32::from_le_bytes(length) as usize
        }
        _ => canonical_value_width(block, at, ty).expect(vouched),
    }
}

/// [`locate`] of each of `wanted` in one walk: the last of each name in a `raw` block, which in a
/// canonical one is the only one.
fn locate_all<const N: usize>(
    block: &[u8],
    raw: bool,
    wanted: [Tag; N],
) -> [Option<(u8, usize)>; N] {
    let mut found = [None; N];
    // Past the greatest tag wanted, a canonical block holds none of them.
    let last = wanted.iter().copied().max();
    let mut at = 0;
    while at < block.len() {
        let tag = Tag(i16::from_le_bytes([block[at], block[at + 1]]));
        let ty = block[at + 2];
        at += 3;
        if !raw && last.is_some_and(|last| tag > last) {
            break;
        }
        for (want, slot) in wanted.iter().zip(found.iter_mut()) {
            if *want == tag {
                *slot = Some((ty, at));
            }
        }
        at += raw_value_width(block, at, ty);
    }
    found
}

/// The block that the list of a `raw` one, which [`walk_checked`] went over, writes, and how many
/// tags it holds: each integer rewritten in the type `getIntegerType` picks, everything else as it
/// was. `None` where that takes the list to answer: tags out of order or repeated, an `H`, an `F`
/// array.
fn canonicalized(raw: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut out = Vec::with_capacity(raw.len());
    let (mut at, mut count, mut previous) = (0, 0, None);
    while at < raw.len() {
        let head: [u8; 3] = raw.get(at..at + 3)?.try_into().expect("three");
        let tag = Tag(i16::from_le_bytes([head[0], head[1]]));
        if previous.is_some_and(|p| p >= tag) {
            return None;
        }
        previous = Some(tag);
        at += 3;
        let word = |width: usize| -> Option<u32> {
            let mut word = [0u8; 4];
            word[..width].copy_from_slice(raw.get(at..at + width)?);
            Some(u32::from_le_bytes(word))
        };
        let int = match head[2] {
            b'c' => Some((i64::from(word(1)? as u8 as i8), 1)),
            b'C' => Some((i64::from(word(1)?), 1)),
            b's' => Some((i64::from(word(2)? as u16 as i16), 2)),
            b'S' => Some((i64::from(word(2)?), 2)),
            b'i' => Some((i64::from(word(4)? as i32), 4)),
            b'I' => Some((i64::from(word(4)?), 4)),
            _ => None,
        };
        match int {
            Some((value, width)) => {
                write_tag(&mut out, tag, &TagValue::Int(value)).ok()?;
                at += width;
            }
            None => {
                let width = canonical_value_width(raw, at, head[2])?;
                out.extend_from_slice(&head);
                out.extend_from_slice(raw.get(at..at + width)?);
                at += width;
            }
        }
        count += 1;
    }
    debug_assert_eq!(canonical_tag_count(&out), Some(count));
    Some((out, count))
}

/// The type of one tag in a block [`canonical_tag_count`] vouched for, and where its value starts.
fn locate_in_canonical(block: &[u8], wanted: Tag) -> Option<(u8, usize)> {
    let mut at = 0;
    while at < block.len() {
        let tag = Tag(i16::from_le_bytes([block[at], block[at + 1]]));
        let ty = block[at + 2];
        at += 3;
        if tag > wanted {
            return None;
        }
        if tag == wanted {
            return Some((ty, at));
        }
        at +=
            canonical_value_width(block, at, ty).expect("a block is kept only once it was walked");
    }
    None
}

/// The list of a block [`canonical_tag_count`] vouched for, at exactly the capacity it needs:
/// `count` tags, or walked for that number if `count` is zero.
#[cold]
fn decode_canonical(block: &[u8], count: usize) -> Vec<(Tag, TagValue)> {
    let count = match count {
        0 => canonical_tag_count(block).expect("a block is kept only once it was walked"),
        count => count,
    };
    let mut cursor = Cursor {
        bytes: block,
        at: 0,
    };
    let mut entries = Vec::with_capacity(count);
    let vouched = "a block is kept only once it was walked";
    while cursor.at < block.len() {
        let tag = Tag(cursor.i16().expect(vouched));
        let ty = cursor.u8().expect(vouched);
        let value = if ty == b'B' {
            read_array(&mut cursor)
        } else {
            read_single_value(ty, &mut cursor)
        };
        entries.push((tag, value.expect(vouched)));
    }
    entries
}

/// What a tag block is refused with.
///
/// The three exception types are htsjdk's, and two of them are the JDK's rather than htsjdk's own:
/// a truncated block is a `BufferUnderflowException` with no message at all, which is what a
/// caller trying to tell "malformed" from "empty" apart has to work with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagReadError {
    /// `SAMFormatException: Unrecognized tag type: <c>`.
    UnrecognizedType(u8),
    /// `SAMFormatException: Unrecognized tag array type: <c>`.
    UnrecognizedArrayType(u8),
    /// `BufferUnderflowException`, which carries no message.
    BufferUnderflow,
    /// `SAMFormatException: Null-terminated string tag value is not null terminated.`, which
    /// htsjdk 5.0.0's `readNullTerminatedString` raises where 4.2.0 ran off the buffer.
    UnterminatedString,
    /// `NegativeArraySizeException`, whose message is the length itself.
    NegativeArraySize(i32),
    /// `NumberFormatException` out of `StringUtil.hexStringToBytes`, for an `H` value.
    OddHexLength(String),
    /// `NumberFormatException` out of `StringUtil.fromHexDigit`.
    NotAHexDigit(char),
}

impl TagReadError {
    /// The message htsjdk raises, or the empty string where the JDK raises none.
    pub fn message(&self) -> String {
        match self {
            // Both messages concatenate `(char) theByte`, so a type byte above 0x7F is reported
            // as the sign-extended character rather than as itself.
            TagReadError::UnrecognizedType(c) => {
                format!("Unrecognized tag type: {}", as_java_char(*c))
            }
            TagReadError::UnrecognizedArrayType(c) => {
                format!("Unrecognized tag array type: {}", as_java_char(*c))
            }
            TagReadError::BufferUnderflow => String::new(),
            TagReadError::UnterminatedString => {
                "Null-terminated string tag value is not null terminated.".into()
            }
            TagReadError::NegativeArraySize(n) => n.to_string(),
            TagReadError::OddHexLength(s) => format!(
                "Hex representation of byte string does not have even number of hex chars: {s}"
            ),
            TagReadError::NotAHexDigit(c) => format!("Not a valid hex digit: {c}"),
        }
    }
}

impl TagReadError {
    /// The Java exception it arrives as, which is not always htsjdk's own.
    pub fn java_exception(&self) -> &'static str {
        match self {
            TagReadError::UnrecognizedType(_)
            | TagReadError::UnrecognizedArrayType(_)
            | TagReadError::UnterminatedString => "SAMFormatException",
            TagReadError::BufferUnderflow => "BufferUnderflowException",
            TagReadError::NegativeArraySize(_) => "NegativeArraySizeException",
            TagReadError::OddHexLength(_) | TagReadError::NotAHexDigit(_) => {
                "NumberFormatException"
            }
        }
    }
}

impl fmt::Display for TagReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = self.message();
        if message.is_empty() {
            write!(f, "{}", self.java_exception())
        } else {
            write!(f, "{}: {message}", self.java_exception())
        }
    }
}

/// `(char) aSignedByte`, which sign-extends before it truncates.
///
/// The same cast the CRAM substitution matrix's messages go through. It matters here for `'A'`:
/// `readSingleValue` returns `(char) byteBuffer.get()`, so the byte `0xE9` becomes `U+FFE9` and
/// not `U+00E9`. The value written back is the low byte again, so the *bytes* survive a round trip
/// while the in-memory character never was the one in the file.
pub fn java_char(byte: u8) -> u16 {
    byte as i8 as i32 as u16
}

/// That character as Rust sees it, for the two messages that concatenate one.
fn as_java_char(byte: u8) -> char {
    char::from_u32(u32::from(java_char(byte))).expect("a UTF-16 unit below the surrogates")
}

/// A checked little-endian cursor. Every overrun is the one `BufferUnderflowException` htsjdk lets
/// through, so there is nothing to distinguish between the ways a block can be short.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&[u8], TagReadError> {
        let slice = self
            .bytes
            .get(self.at..self.at + n)
            .ok_or(TagReadError::BufferUnderflow)?;
        self.at += n;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, TagReadError> {
        Ok(self.take(1)?[0])
    }

    fn i16(&mut self) -> Result<i16, TagReadError> {
        Ok(i16::from_le_bytes(self.take(2)?.try_into().expect("two")))
    }

    fn i32(&mut self) -> Result<i32, TagReadError> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().expect("four")))
    }

    fn f32(&mut self) -> Result<f32, TagReadError> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().expect("four")))
    }

    /// `readNullTerminatedString`, which refuses a value its buffer ends inside.
    fn null_terminated(&mut self) -> Result<String, TagReadError> {
        // `StringUtil.bytesToString` is the inverse of `stringToBytes`: one char per byte, so a
        // byte of 0xE9 is U+00E9 and not the two bytes UTF-8 would have wanted.
        let bytes = self.null_terminated_bytes()?;
        Ok(if bytes.is_ascii() {
            // SAFETY: ASCII is UTF-8.
            unsafe { String::from_utf8_unchecked(bytes.to_vec()) }
        } else {
            bytes.iter().map(|b| *b as char).collect()
        })
    }

    /// The bytes [`Self::null_terminated`] makes its string of.
    fn null_terminated_bytes(&mut self) -> Result<&'a [u8], TagReadError> {
        let end = nul_at(&self.bytes[self.at..]).ok_or(TagReadError::UnterminatedString)?;
        let bytes = &self.bytes[self.at..self.at + end];
        self.at += end + 1;
        Ok(bytes)
    }
}

/// The value of type `ty` that `bytes`, as [`Tags::in_block_order`] gives them, hold.
pub(crate) fn value_of(ty: u8, bytes: &[u8]) -> Option<TagValue> {
    let mut cursor = Cursor { bytes, at: 0 };
    let value = match ty {
        b'B' => read_array(&mut cursor),
        // The string's terminator is not among its bytes.
        b'Z' | b'H' => return None,
        _ => read_single_value(ty, &mut cursor),
    };
    value.ok()
}

/// `StringUtil.hexStringToBytes`, which `H` goes through.
///
/// `Character.digit(c, 16)` also accepts non-ASCII digit forms, which cannot occur here: the text
/// came from bytes mapped one to one into `U+0000..U+00FF`, and Latin-1 holds no such form.
fn hex_string_to_bytes(text: &str) -> Result<Vec<u8>, TagReadError> {
    // `String.length()` counts UTF-16 units, and a byte of 0xE9 became one character that Rust
    // stores in two bytes, so counting `text.len()` here would refuse a string Java accepts.
    let digits: Vec<char> = text.chars().collect();
    if !digits.len().is_multiple_of(2) {
        return Err(TagReadError::OddHexLength(text.to_string()));
    }
    let mut out = Vec::with_capacity(digits.len() / 2);
    for pair in digits.chunks(2) {
        let hi = from_hex_digit(pair[0])?;
        let lo = from_hex_digit(pair[1])?;
        out.push(((hi << 4) | lo) as u8);
    }
    Ok(out)
}

fn from_hex_digit(c: char) -> Result<u32, TagReadError> {
    c.to_digit(16).ok_or(TagReadError::NotAHexDigit(c))
}

/// `BinaryTagCodec.readSingleValue`.
///
/// Every narrow integer widens to one type here. `c`, `C`, `s`, `S` and `i` all come back as a
/// Java `Integer`, so the width the file chose stops existing the moment it is read, and the type
/// a rewrite picks is derived from the *value* alone. Only `I` above `Integer.MAX_VALUE` comes
/// back as a `Long`, and [`TagValue::Int`] holds both because the rewrite cannot tell them apart.
fn read_single_value(ty: u8, cursor: &mut Cursor<'_>) -> Result<TagValue, TagReadError> {
    Ok(match ty {
        b'Z' => TagValue::Str(cursor.null_terminated()?),
        b'A' => TagValue::Char(cursor.u8()?),
        // `getInt() & 0xffffffffL` is already inside [0, 2^32-1], which is exactly the range
        // `isValidUnsignedIntegerAttribute` accepts, so the validation branch under this line
        // cannot fire for any input at all.
        b'I' => TagValue::Int(i64::from(cursor.i32()?) & 0xFFFF_FFFF),
        b'i' => TagValue::Int(i64::from(cursor.i32()?)),
        b's' => TagValue::Int(i64::from(cursor.i16()?)),
        b'S' => TagValue::Int(i64::from(cursor.i16()?) & 0xFFFF),
        b'c' => TagValue::Int(i64::from(cursor.u8()? as i8)),
        b'C' => TagValue::Int(i64::from(cursor.u8()?)),
        b'f' => TagValue::Float(cursor.f32()?),
        // A byte[], indistinguishable from what a signed B array gives back, which is why
        // rewriting an H tag produces a B one.
        b'H' => TagValue::ByteArray {
            values: hex_string_to_bytes(&cursor.null_terminated()?)?
                .into_iter()
                .map(|b| b as i8)
                .collect(),
            unsigned: false,
        },
        other => return Err(TagReadError::UnrecognizedType(other)),
    })
}

/// `BinaryTagCodec.readArray`.
///
/// The unsigned flag is the *case* of the element type letter, and it changes nothing but the
/// letter written back: the elements themselves stay signed. A `C` array holding `0xFF` comes back
/// as `-1`, and htsjdk's own `B-S` array of `65535` comes back as `-1` too.
///
/// The length is read before the element type is judged, so an unrecognized type is refused even
/// when the length that follows it is impossible.
///
/// The elements are grown rather than reserved: htsjdk allocates the whole array up front and
/// meets a hostile length with an `OutOfMemoryError`, which is not a behaviour worth reproducing
/// by aborting the process.
fn read_array(cursor: &mut Cursor<'_>) -> Result<TagValue, TagReadError> {
    let array_type = cursor.u8()?;
    let unsigned = array_type.is_ascii_uppercase();
    let length = cursor.i32()?;
    let lowered = array_type.to_ascii_lowercase();
    if !matches!(lowered, b'c' | b's' | b'i' | b'f') {
        return Err(TagReadError::UnrecognizedArrayType(array_type));
    }
    if length < 0 {
        return Err(TagReadError::NegativeArraySize(length));
    }
    let length = length as usize;
    Ok(match lowered {
        b'c' => TagValue::ByteArray {
            values: cursor.take(length)?.iter().map(|b| *b as i8).collect(),
            unsigned,
        },
        b's' => {
            let mut values = Vec::new();
            for _ in 0..length {
                values.push(cursor.i16()?);
            }
            TagValue::ShortArray { values, unsigned }
        }
        b'i' => {
            let mut values = Vec::new();
            for _ in 0..length {
                values.push(cursor.i32()?);
            }
            TagValue::IntArray { values, unsigned }
        }
        _ => {
            let mut values = Vec::new();
            for _ in 0..length {
                values.push(cursor.f32()?);
            }
            // There is no unsigned float: the flag is read and then dropped.
            TagValue::FloatArray(values)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The walk may decline anything, and whatever it vouches for has to read without a refusal, be
    /// what `read_checked` calls canonical, and write back as the same bytes.
    #[test]
    fn the_walk_vouches_only_for_what_the_list_would_write_back() {
        let seeds: [&[u8]; 8] = [
            b"AMc\x05BCC\xc8NMs\x00\x01RGZrg1\0",
            b"ZZi\x00\x00\x01\x00",
            b"XAAqXFf\x00\x00\x80?XIS\x00\x80XUI\x00\x00\x00\x80",
            b"XBBc\x02\x00\x00\x00\x01\xff",
            b"XBBS\x01\x00\x00\x00\xff\xff",
            b"XBBf\x01\x00\x00\x00\x00\x00\x80?XCBI\x01\x00\x00\x00\x00\x00\x00\x80",
            b"XBBF\x01\x00\x00\x00\x00\x00\x80?",
            b"XHH4865\0",
        ];
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut vouched = 0;
        let mut declined = 0;
        let mut check = |block: &[u8]| {
            let Some(count) = canonical_tag_count(block) else {
                declined += 1;
                return;
            };
            vouched += 1;
            let (eager, canonical) = Tags::read_checked(block).expect("it vouched for this");
            assert!(canonical, "{block:?}");
            let mut written = Vec::new();
            eager.write(&mut written).unwrap();
            assert_eq!(written, block);
            assert_eq!(count, eager.len(), "{block:?}");
            let lazy = Tags::read_lazily(block, b"").unwrap();
            assert!(!lazy.holds_raw());
            assert_eq!(lazy.binary_size().unwrap(), block.len());
            assert_eq!(format!("{lazy:?}"), format!("{eager:?}"));
            for (tag, value) in eager.iter() {
                // By what they print: a NaN is not equal to itself.
                assert_eq!(
                    format!("{:?}", lazy.find(*tag).as_deref()),
                    format!("{:?}", Some(value))
                );
            }
            // Once the list is made the block is gone, and the bytes do not move.
            let _ = lazy.len();
            assert!(lazy.with_block(|_| ()).is_none());
            let mut again = Vec::new();
            lazy.write(&mut again).unwrap();
            assert_eq!(again, block);
        };
        for seed in seeds {
            check(seed);
            for _ in 0..50_000 {
                let mut block = seed.to_vec();
                for _ in 0..1 + next() % 3 {
                    let at = next() as usize % block.len();
                    match next() % 3 {
                        0 => block[at] = next() as u8,
                        1 => block.truncate(at.max(1)),
                        _ => block[at] ^= 1 << (next() % 8),
                    }
                }
                check(&block);
            }
        }
        assert!(vouched > 1000 && declined > 1000, "{vouched} {declined}");
    }

    /// The walk refuses what `read_checked` refuses, with the same error, and a block it keeps unread
    /// answers, clones and writes as the list `read_checked` made.
    #[test]
    fn a_block_kept_unread_is_the_block_read_eagerly() {
        let seeds: [&[u8]; 6] = [
            b"XAZchr1,+5,1M,0;\0MCZ151M\0PGZbwa\0MQc\x3cASc\x05XSc\x00MDZ151\0NMc\x00RGZrg\0",
            b"NMc\x01NMc\x02AMc\x05",
            b"XIi\x05\x00\x00\x00XBBs\x02\x00\x00\x00\x01\x00\xff\xff",
            b"XHH4865\0XFBF\x01\x00\x00\x00\x00\x00\x80?",
            b"ZZI\x00\x00\x00\x80AAf\x00\x00\x80?",
            b"XAAqXUS\x01\x00",
        ];
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut kept = 0;
        let mut check = |block: &[u8]| {
            let eager = Tags::read_checked(block);
            let walked = walk_checked(block);
            assert_eq!(walked.as_ref().err(), eager.as_ref().err(), "{block:?}");
            let Ok((eager, canonical)) = eager else {
                assert!(Tags::read_lazily(block, b"p").is_err());
                return;
            };
            if canonical_tag_count(block).is_none() {
                assert_eq!(walked.unwrap(), canonical, "{block:?}");
            }
            let lazy = Tags::read_lazily(block, b"p").unwrap();
            if !canonical {
                kept += 1;
                assert!(lazy.holds_raw() && lazy.made().is_none());
                assert_eq!(lazy.raw_for(prefix_hash(b"p")), Some(block));
                assert!(!lazy.is_empty());
            }
            let missing = Tag::new(b"q?");
            for (tag, value) in eager.iter().chain([(missing, TagValue::Int(0))].iter()) {
                let expected = eager.get(*tag);
                assert_eq!(lazy.contains(*tag), expected.is_some());
                // By what they print: a NaN is not equal to itself.
                assert_eq!(
                    format!("{:?}", lazy.find(*tag).as_deref()),
                    format!("{expected:?}")
                );
                let text = lazy.with_str(*tag, |s| s.map(str::to_owned));
                match expected {
                    Some(TagValue::Str(s)) => assert_eq!(text.as_ref(), Some(s)),
                    _ => assert_eq!(text, None, "{value:?}"),
                }
            }
            assert_eq!(
                lazy.made().is_none(),
                !canonical || canonical_tag_count(block).is_some()
            );
            for tags in [lazy.clone(), lazy] {
                assert_eq!(
                    format!("{:?}", tags.decoded()),
                    format!("{:?}", eager.decoded())
                );
                assert_eq!(tags.binary_size(), eager.binary_size());
                let (mut a, mut b) = (Vec::new(), Vec::new());
                assert_eq!(tags.write(&mut a).is_ok(), eager.write(&mut b).is_ok());
                assert_eq!(a, b);
                assert_eq!(tags.holds_raw(), !canonical);
                let mut changed = tags.clone();
                changed.forget_raw();
                assert!(!changed.holds_raw());
                assert_eq!(
                    format!("{:?}", changed.decoded()),
                    format!("{:?}", eager.decoded())
                );
            }
        };
        for seed in seeds {
            check(seed);
            for _ in 0..50_000 {
                let mut block = seed.to_vec();
                for _ in 0..1 + next() % 3 {
                    let at = next() as usize % block.len();
                    match next() % 3 {
                        0 => block[at] = next() as u8,
                        1 => block.truncate(at.max(1)),
                        _ => block[at] ^= 1 << (next() % 8),
                    }
                }
                check(&block);
            }
        }
        assert!(kept > 10_000, "{kept}");
    }

    /// Readers, writers and clones of one record on several threads, while the list is being made:
    /// every one of them sees all the tags, whichever of the block and the list it found.
    #[test]
    fn compacting_changes_nothing_a_record_answers() {
        let t = |name: &[u8; 2]| Tag(i16::from_le_bytes(*name));
        let values = [
            TagValue::Int(-5),
            TagValue::Int(300),
            TagValue::Int(4_000_000_000),
            TagValue::Char(b'q'),
            TagValue::Float(1.5),
            TagValue::Float(f32::NAN),
            TagValue::Str("caf\u{e9}".into()),
            TagValue::Str("\u{20ac}".into()),
            TagValue::ByteArray {
                values: vec![-1, 2],
                unsigned: true,
            },
            TagValue::ShortArray {
                values: vec![-1],
                unsigned: false,
            },
            TagValue::IntArray {
                values: vec![7],
                unsigned: true,
            },
            TagValue::FloatArray(vec![0.5]),
            TagValue::Int(1 << 40),
        ];
        for value in values {
            let mut plain = Tags::with_capacity(2);
            plain.insert(t(b"AA"), value);
            plain.insert(t(b"ZZ"), TagValue::Int(1));
            let mut compact = plain.clone();
            compact.compact();
            let (mut a, mut b) = (Vec::new(), Vec::new());
            let (written_a, written_b) = (plain.write(&mut a), compact.write(&mut b));
            assert_eq!(written_a, written_b);
            assert_eq!(a, b);
            assert_eq!(format!("{plain:?}"), format!("{compact:?}"));
        }
    }

    #[test]
    fn threads_sharing_a_record_all_see_its_tags() {
        let block = b"XAZsome-longer-value\0RGZrg1\0AMc\x05NMc\x01";
        let nm = Tag(i16::from_le_bytes(*b"NM"));
        for _ in 0..2000 {
            let tags = Tags::read_lazily(block, b"").unwrap();
            std::thread::scope(|scope| {
                for thread in 0..4 {
                    let tags = &tags;
                    scope.spawn(move || match thread {
                        0 => assert_eq!(tags.get(nm), Some(&TagValue::Int(1))),
                        1 => {
                            let mut out = Vec::new();
                            tags.write(&mut out).unwrap();
                            assert_eq!(out, block);
                        }
                        2 => assert_eq!(tags.clone().len(), 4),
                        _ => assert_eq!(tags.find(nm).as_deref(), Some(&TagValue::Int(1))),
                    });
                }
            });
        }
    }

    #[test]
    fn a_record_pays_48_bytes_for_its_tags() {
        assert_eq!(size_of::<Tags>(), 48);
    }

    /// The block read shares a cell with the canonical one: its hash has to come back whole, and
    /// neither a clone nor a list made alongside it may disturb it.
    #[test]
    fn a_kept_block_answers_only_to_its_own_hash_until_something_changes() {
        let nm = Tag(i16::from_le_bytes(*b"NM"));
        let block = b"NMc\x01AMc\x05";
        for bytes in [&block[..], &b""[..]] {
            let mut tags = Tags::with_capacity(1);
            tags.insert(nm, TagValue::Int(1));
            tags.keep_raw(bytes, 0x0123_4567_89ab_cdef);
            for tags in [tags.clone(), tags] {
                assert!(tags.holds_raw());
                assert_eq!(tags.raw_for(0x0123_4567_89ab_cdef), Some(bytes));
                assert_eq!(tags.raw_for(1), None);
                assert_eq!(tags.get(nm), Some(&TagValue::Int(1)));
                let mut changed = tags.clone();
                changed.insert(nm, TagValue::Int(2));
                assert!(!changed.holds_raw());
                assert_eq!(changed.raw_for(0x0123_4567_89ab_cdef), None);
                assert_eq!(tags.raw_for(0x0123_4567_89ab_cdef), Some(bytes));
            }
        }
    }

    /// Every way into the cells at once, each record starting with its block unread, so that the
    /// one thread that makes the list races the others for it.
    #[test]
    fn contains_and_with_str_answer_as_get_does() {
        let block = b"XAZsome-longer-value\0RGZrg\xE91\0AMc\x05NMc\x01";
        for (name, present) in [
            (b"XA", true),
            (b"RG", true),
            (b"AM", true),
            (b"NM", true),
            (b"ZZ", false),
            (b"AA", false),
        ] {
            let tag = Tag(i16::from_le_bytes(*name));
            let lazy = Tags::read_lazily(block, b"").unwrap();
            let listed = Tags::read(block).unwrap();
            let string = |tags: &Tags| match tags.get(tag) {
                Some(TagValue::Str(text)) => Some(text.clone()),
                _ => None,
            };
            let expected = string(&listed);
            assert_eq!(lazy.contains(tag), present);
            assert_eq!(listed.contains(tag), present);
            assert_eq!(lazy.with_str(tag, |s| s.map(str::to_string)), expected);
            assert_eq!(listed.with_str(tag, |s| s.map(str::to_string)), expected);
            // Neither left a list behind: the block still answers.
            assert_eq!(string(&lazy), expected);
        }
    }

    #[test]
    fn compact_keeps_the_list_it_was_given_on_the_short_road_and_the_long_one() {
        let values = [
            TagValue::Int(-5),
            TagValue::Int(70_000),
            TagValue::Int(4_000_000_000),
            TagValue::Char(b'Q'),
            TagValue::Float(-0.0),
            TagValue::Float(f32::NAN),
            TagValue::Str("MarkDuplicates.I".into()),
            TagValue::Str("caf\u{e9}".into()),
            TagValue::Str("a\u{0}b".into()),
            TagValue::Str(String::new()),
        ];
        for value in values {
            let mut tags = Tags::default();
            tags.insert(Tag::new(b"XA"), TagValue::Int(1));
            tags.insert(Tag::new(b"NM"), value.clone());
            let (mut before, mut after) = (Vec::new(), Vec::new());
            tags.write(&mut before).unwrap();
            let list: Vec<_> = tags.iter().cloned().collect();
            let mut compacted = tags.clone();
            compacted.compact();
            compacted.write(&mut after).unwrap();
            assert_eq!(before, after, "{value:?}");
            if !matches!(value, TagValue::Float(f) if f.is_nan()) {
                assert_eq!(
                    compacted.iter().cloned().collect::<Vec<_>>(),
                    list,
                    "{value:?}"
                );
            }
            if reads_back_as_written(&value) {
                let count = canonical_tag_count(&before).expect("canonical");
                assert_eq!(decode_canonical(&before, count), list, "{value:?}");
            }
        }
    }

    #[test]
    fn a_string_tag_is_a_byte_per_utf16_unit_ascii_or_not() {
        for text in [
            "",
            "MarkDuplicates.I",
            "caf\u{e9}",
            "a\u{1F600}b",
            "\u{100}x",
        ] {
            let units: Vec<u8> = text.encode_utf16().map(|u| (u & 0xFF) as u8).collect();
            let mut out = Vec::new();
            write_tag(&mut out, Tag::new(b"XS"), &TagValue::Str(text.into())).unwrap();
            assert_eq!(&out[3..out.len() - 1], &units[..], "{text:?}");
            assert_eq!(out.last(), Some(&0));
            let value = TagValue::Str(text.into());
            assert_eq!(
                binary_value_size(&value).unwrap(),
                units.len() + 1,
                "{text:?}"
            );
        }
    }

    #[test]
    fn nul_at_finds_the_first_nul_as_a_byte_scan_does() {
        let mut bytes = [0u8; 40];
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..20_000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let len = (seed % 41) as usize;
            for (i, byte) in bytes.iter_mut().enumerate() {
                // Mostly non-zero, with 0x01 and 0x80 for the borrow cases, and a NUL now and then.
                let pick = (seed >> (i % 60)) as u8;
                *byte = match pick % 11 {
                    0 => 0,
                    1 => 1,
                    2 => 0x80,
                    3 => 0xFF,
                    _ => pick | 1,
                };
            }
            let slice = &bytes[..len];
            assert_eq!(
                nul_at(slice),
                slice.iter().position(|&b| b == 0),
                "{slice:?}"
            );
        }
    }

    #[test]
    fn with_strs_answers_as_with_str_does_for_each_tag() {
        let tag = |name: &[u8; 2]| Tag(i16::from_le_bytes(*name));
        let mut canonical = Vec::new();
        let mut made = Tags::new();
        made.insert(tag(b"RG"), TagValue::Str("rg1".into()));
        made.insert(tag(b"MC"), TagValue::Str("76M".into()));
        made.insert(tag(b"NM"), TagValue::Int(2));
        made.write(&mut canonical).unwrap();
        let blocks: [&[u8]; 4] = [
            b"XAZsome-longer-value\0RGZrg\xE91\0AMc\x05NMc\x01",
            // A repeated tag: the last is the one the list keeps.
            b"RGZfirst\0MCZ5M\0RGZsecond\0",
            b"NMi\x01\0\0\0DTZSQ\0RGZx\0",
            &canonical,
        ];
        let wanted = [
            tag(b"RG"),
            tag(b"MC"),
            tag(b"DT"),
            tag(b"NM"),
            tag(b"RG"),
            tag(b"ZZ"),
        ];
        for block in blocks {
            for tags in [
                Tags::read_lazily(block, b"").unwrap(),
                Tags::read(block).unwrap(),
            ] {
                let one_by_one = wanted.map(|t| tags.with_str(t, |s| s.map(str::to_string)));
                let at_once = tags.with_strs(wanted, |texts| texts.map(|s| s.map(str::to_string)));
                assert_eq!(at_once, one_by_one);
            }
        }
    }

    #[test]
    fn threads_racing_for_a_list_all_get_the_same_answers() {
        let block = b"XAZsome-longer-value\0RGZrg1\0AMc\x05NMc\x01";
        let expected = decode_canonical(block, 0);
        let nm = Tag(i16::from_le_bytes(*b"NM"));
        for _ in 0..2000 {
            let tags = Tags::read_lazily(block, b"").unwrap();
            let start = std::sync::Barrier::new(6);
            std::thread::scope(|scope| {
                for thread in 0..6 {
                    let (tags, start, expected) = (&tags, &start, &expected);
                    scope.spawn(move || {
                        start.wait();
                        match thread {
                            0 | 1 => assert_eq!(tags.iter().count(), 4),
                            2 => assert_eq!(&*tags.decoded(), expected.as_slice()),
                            3 => assert_eq!(tags.clone().decoded().as_ref(), expected.as_slice()),
                            4 => assert_eq!(tags.binary_size().unwrap(), block.len()),
                            _ => assert_eq!(tags.find(nm).as_deref(), Some(&TagValue::Int(1))),
                        }
                    });
                }
            });
            assert_eq!(tags.entries(), &expected);
        }
    }

    #[test]
    fn a_change_to_a_block_read_lazily_is_a_change_to_what_is_written() {
        let block = b"AMc\x05NMc\x01";
        let mut tags = Tags::read_lazily(block, b"").unwrap();
        assert_eq!(tags.len(), 2);
        tags.insert(Tag(i16::from_le_bytes(*b"NM")), TagValue::Int(9));
        let mut written = Vec::new();
        tags.write(&mut written).unwrap();
        assert_eq!(written, b"AMc\x05NMc\x09");
        assert_eq!(tags.binary_size().unwrap(), written.len());
        let mut tags = Tags::read_lazily(block, b"").unwrap();
        tags.remove(Tag(i16::from_le_bytes(*b"AM")));
        let mut written = Vec::new();
        tags.write(&mut written).unwrap();
        assert_eq!(written, b"NMc\x01");
    }

    fn t(s: &str) -> Tag {
        Tag::new(s.as_bytes().try_into().unwrap())
    }

    #[test]
    fn a_tag_round_trips_through_its_packed_form() {
        for name in ["NM", "MD", "RG", "AS", "ZZ", "aa"] {
            assert_eq!(t(name).name(), name.as_bytes());
            assert_eq!(t(name).to_string(), name);
        }
    }

    /// The packed short puts the *second* character in the high byte, so ordering is by the
    /// second letter first. Sorting by the tag string instead would reorder the tag block of
    /// every record that carries more than one tag.
    #[test]
    fn tags_order_by_their_second_character_first() {
        assert!(
            t("ZA") < t("AZ"),
            "ZA packs to {} and AZ to {}: the second character dominates",
            t("ZA").0,
            t("AZ").0
        );
        assert!(
            "AZ" < "ZA",
            "and the naive string order is the opposite, which is the whole trap"
        );
    }

    #[test]
    fn the_packed_bytes_are_the_characters_in_reading_order() {
        let mut out = Vec::new();
        write_tag(&mut out, t("NM"), &TagValue::Int(0)).unwrap();
        assert_eq!(&out[..2], b"NM", "on disk a tag reads left to right");
    }

    /// The full promotion ladder, boundary by boundary. Every row here is a value at which a
    /// plausible alternative rule would pick a different type.
    #[test]
    fn integer_promotion_follows_the_exact_ladder() {
        let cases: &[(i64, u8)] = &[
            (i32::MIN as i64, b'i'),
            (-32_769, b'i'),
            (-32_768, b's'),
            (-129, b's'),
            (-128, b'c'),
            (0, b'c'),
            (127, b'c'),
            (128, b'C'),
            (255, b'C'),
            (256, b's'),
            (32_767, b's'),
            (32_768, b'S'),
            (65_535, b'S'),
            (65_536, b'i'),
            (i32::MAX as i64, b'i'),
            (i32::MAX as i64 + 1, b'I'),
            (4_294_967_295, b'I'),
        ];
        for &(v, expect) in cases {
            assert_eq!(
                integer_type(v).unwrap(),
                expect,
                "value {v} must be type '{}'",
                expect as char
            );
        }
    }

    /// The single most counter-intuitive row, stated on its own so it cannot be lost in a
    /// table: 300 fits an unsigned short, and htsjdk still writes a signed one.
    #[test]
    fn a_value_of_three_hundred_takes_the_signed_short() {
        assert_eq!(integer_type(300).unwrap(), b's');
        assert_eq!(integer_type(200).unwrap(), b'C');
    }

    #[test]
    fn out_of_range_integers_are_refused() {
        assert_eq!(
            integer_type(4_294_967_296),
            Err(TagError::IntegerTooLarge(4_294_967_296))
        );
        let too_low = i32::MIN as i64 - 1;
        assert_eq!(
            integer_type(too_low),
            Err(TagError::IntegerTooNegative(too_low))
        );
    }

    #[test]
    fn declared_width_does_not_influence_the_encoding() {
        // Whatever Java box type held it, only the value matters.
        let mut a = Vec::new();
        let mut b = Vec::new();
        write_tag(&mut a, t("NM"), &TagValue::Int(100)).unwrap();
        write_tag(&mut b, t("NM"), &TagValue::Int(100i64)).unwrap();
        assert_eq!(a, b);
        assert_eq!(a, b"NM\x63\x64");
    }

    /// Arrays are the opposite rule: element width comes from the array type and is never
    /// narrowed, so a `[1, 2, 3]` int array stays 4 bytes per element.
    #[test]
    fn array_element_width_is_not_narrowed() {
        let mut out = Vec::new();
        write_tag(
            &mut out,
            t("ZI"),
            &TagValue::IntArray {
                values: vec![1, 2, 3],
                unsigned: false,
            },
        )
        .unwrap();
        assert_eq!(out.len(), FIXED_TAG_SIZE + FIXED_BINARY_ARRAY_TAG_SIZE + 12);
        assert_eq!(out[3], b'i');
    }

    #[test]
    fn unsigned_arrays_differ_only_in_the_type_letter() {
        let mk = |unsigned| {
            let mut o = Vec::new();
            write_tag(
                &mut o,
                t("ZB"),
                &TagValue::ByteArray {
                    values: vec![1, 2],
                    unsigned,
                },
            )
            .unwrap();
            o
        };
        let (s, u) = (mk(false), mk(true));
        assert_eq!(s[3], b'c');
        assert_eq!(u[3], b'C');
        assert_eq!(s[..3], u[..3]);
        assert_eq!(s[4..], u[4..]);
    }

    #[test]
    fn sizes_agree_with_what_is_actually_written() {
        let values = [
            TagValue::Char(b'X'),
            TagValue::Int(-5),
            TagValue::Int(300),
            TagValue::Int(70_000),
            TagValue::Int(3_000_000_000),
            TagValue::Float(1.5),
            TagValue::Str("hello".into()),
            TagValue::ByteArray {
                values: vec![1, 2, 3],
                unsigned: false,
            },
            TagValue::ShortArray {
                values: vec![1, 2],
                unsigned: true,
            },
            TagValue::IntArray {
                values: vec![7],
                unsigned: false,
            },
            TagValue::FloatArray(vec![1.0, 2.0]),
        ];
        for v in &values {
            let mut out = Vec::new();
            write_tag(&mut out, t("XX"), v).unwrap();
            assert_eq!(
                out.len(),
                tag_size(v).unwrap(),
                "declared size disagrees with written bytes for {v:?}"
            );
        }
    }

    /// The size accounting drives the record's `block_size` field. If it disagreed with the
    /// bytes actually written, every downstream record would be misparsed, so this is checked
    /// against reality rather than against a second copy of the same arithmetic.
    #[test]
    fn a_z_string_is_one_byte_per_utf16_unit() {
        let v = TagValue::Str("café".into());
        let mut out = Vec::new();
        write_tag(&mut out, t("XX"), &v).unwrap();
        // 4 UTF-16 units + NUL, not the 5 UTF-8 bytes + NUL.
        assert_eq!(binary_value_size(&v).unwrap(), 5);
        assert_eq!(out.len(), tag_size(&v).unwrap());
        assert_eq!(&out[3..], b"caf\xE9\x00");
    }

    /// An `H` value has no type of its own, so it is written as the `B` array it decoded into.
    #[test]
    fn what_an_h_decoded_into_is_written_back_as_an_array() {
        let value = TagValue::ByteArray {
            values: vec![1, 2],
            unsigned: false,
        };
        assert_eq!(tag_value_type(&value).unwrap(), b'B');
        let mut out = Vec::new();
        write_tag(&mut out, t("XX"), &value).unwrap();
        assert_eq!(out, b"XXBc\x02\x00\x00\x00\x01\x02");
    }

    #[test]
    fn tags_are_kept_in_packed_short_order() {
        let mut tags = Tags::new();
        for name in ["NM", "AS", "ZA", "AZ", "MD"] {
            tags.insert(t(name), TagValue::Int(1));
        }
        let order: Vec<String> = tags.iter().map(|(k, _)| k.to_string()).collect();
        let mut expected = ["NM", "AS", "ZA", "AZ", "MD"];
        expected.sort_by_key(|n| t(n).0);
        assert_eq!(order, expected);
        // Concretely: ZA before AZ.
        let (za, az) = (
            order.iter().position(|s| s == "ZA").unwrap(),
            order.iter().position(|s| s == "AZ").unwrap(),
        );
        assert!(za < az);
    }

    /// Inserting into a block read, unparsed, gives the list and the bytes inserting into the list
    /// gives, wherever the tag lands, and keeps the block unparsed when the value round-trips.
    #[test]
    fn inserting_into_a_canonical_block_is_inserting_into_its_list() {
        let mut list = Tags::new();
        list.insert(t("MC"), TagValue::Str("150M".into()));
        list.insert(t("MD"), TagValue::Str("6G5".into()));
        list.insert(t("NM"), TagValue::Int(1));
        list.insert(t("AS"), TagValue::Int(-300));
        let mut bytes = Vec::new();
        list.write(&mut bytes).unwrap();
        let inserts = [
            (t("PG"), TagValue::Str("MarkDuplicates".into()), true),
            (t("AA"), TagValue::Int(7), true),
            (t("ZZ"), TagValue::Char(b'x'), true),
            (t("NM"), TagValue::Int(70_000), true),
            (t("MD"), TagValue::Str("150".into()), true),
            (t("XF"), TagValue::Float(f32::NAN), false),
            (t("XS"), TagValue::Str("\u{263a}".into()), false),
        ];
        for (tag, value, stays_unparsed) in inserts {
            let mut slow = list.clone();
            slow.insert(tag, value.clone());
            let mut fast = Tags::read_lazily(&bytes, &[]).unwrap();
            assert!(fast.with_block(|_| ()).is_some(), "read as a block");
            fast.insert(tag, value.clone());
            assert_eq!(
                fast.with_block(|_| ()).is_some(),
                stays_unparsed,
                "{tag:?} {value:?}"
            );
            let (mut a, mut b) = (Vec::new(), Vec::new());
            fast.write(&mut a).unwrap();
            slow.write(&mut b).unwrap();
            assert_eq!(a, b, "{tag:?} {value:?}");
            if stays_unparsed {
                assert_eq!(fast, slow, "{tag:?}");
                assert_eq!(fast.len(), slow.len());
            }
        }
        // A block as aligners write it, integers wider than they need: the change makes it stale,
        // and what is written is the list's, whether or not the list is made to write it.
        let mut wide = Vec::new();
        for (name, ty, value) in [
            (b"MC", b'Z', &b"150M\0"[..]),
            (b"NM", b'i', &6i32.to_le_bytes()[..]),
            (b"AS", b's', &(-3i16).to_le_bytes()[..]),
            (b"XS", b'I', &u32::MAX.to_le_bytes()[..]),
        ] {
            wide.extend_from_slice(name);
            wide.push(ty);
            wide.extend_from_slice(value);
        }
        for (tag, value) in [
            (t("PG"), TagValue::Str("x".into())),
            (t("NM"), TagValue::Int(1)),
        ] {
            let mut fast = Tags::read_lazily(&wide, b"prefix").unwrap();
            assert!(fast.holds_raw());
            fast.insert(tag, value.clone());
            assert!(!fast.holds_raw() && fast.with_block(|_| ()).is_some());
            let mut slow = Tags::read(&wide).unwrap();
            slow.insert(tag, value);
            let (mut a, mut b) = (Vec::new(), Vec::new());
            fast.write(&mut a).unwrap();
            slow.write(&mut b).unwrap();
            assert_eq!(a, b);
            assert_eq!(fast, slow);
        }
        // Removing a tag the block does not hold leaves it as read.
        let mut fast = Tags::read_lazily(&bytes, &[]).unwrap();
        fast.remove(t("DT"));
        assert!(fast.with_block(|_| ()).is_some());
        fast.remove(t("MD"));
        assert_eq!(fast.get(t("MD")), None);
        assert_eq!(fast.len(), 3);
    }

    #[test]
    fn inserting_the_same_tag_twice_replaces_it() {
        let mut tags = Tags::new();
        tags.insert(t("NM"), TagValue::Int(1));
        tags.insert(t("NM"), TagValue::Int(2));
        assert_eq!(tags.len(), 1);
        assert_eq!(tags.get(t("NM")), Some(&TagValue::Int(2)));
    }

    #[test]
    fn declared_binary_size_matches_the_written_block() {
        let mut tags = Tags::new();
        tags.insert(t("NM"), TagValue::Int(3));
        tags.insert(t("MD"), TagValue::Str("100".into()));
        tags.insert(
            t("BQ"),
            TagValue::ByteArray {
                values: vec![1, 2, 3],
                unsigned: true,
            },
        );
        let mut out = Vec::new();
        tags.write(&mut out).unwrap();
        assert_eq!(out.len(), tags.binary_size().unwrap());
    }

    /// A block with one tag in it, built the way a file has it.
    fn block(name: &str, ty: u8, value: &[u8]) -> Vec<u8> {
        let mut out = name.as_bytes().to_vec();
        out.push(ty);
        out.extend_from_slice(value);
        out
    }

    /// The width the file chose stops existing on the way in: five type letters, one value type.
    #[test]
    fn every_narrow_integer_widens_to_one_type() {
        let cases: &[(u8, &[u8], i64)] = &[
            (b'c', &[0xFB], -5),
            (b'C', &[0xC8], 200),
            (b's', &[0x2C, 0x01], 300),
            (b'S', &[0x40, 0x9C], 40_000),
            (b'i', &[0x70, 0x11, 0x01, 0x00], 70_000),
        ];
        for &(ty, bytes, expect) in cases {
            let tags = Tags::read(&block("NM", ty, bytes)).expect("reads");
            assert_eq!(
                tags.get(t("NM")),
                Some(&TagValue::Int(expect)),
                "type '{}'",
                ty as char
            );
        }
    }

    /// Reading and writing back is the identity for everything htsjdk itself writes, and for
    /// exactly two types that it never does.
    #[test]
    fn the_round_trip_breaks_only_where_htsjdk_never_writes() {
        // 'I' holding a small value: written back as 'c', which is one byte shorter.
        let small_i = block("IA", b'I', &[5, 0, 0, 0]);
        let mut out = Vec::new();
        Tags::read(&small_i).unwrap().write(&mut out).unwrap();
        assert_eq!(out, block("IA", b'c', &[5]));

        // 'H': read as bytes, written back as a 'B' array of signed bytes.
        let hex = block("Hh", b'H', b"48656C\0");
        let mut out = Vec::new();
        Tags::read(&hex).unwrap().write(&mut out).unwrap();
        assert_eq!(
            out,
            block("Hh", b'B', &[b'c', 3, 0, 0, 0, 0x48, 0x65, 0x6C]),
            "an H tag comes back as a B array, and grows by a byte doing it"
        );

        // And an 'I' that really needs its width keeps it.
        let big_i = block("IF", b'I', &[0xFF, 0xFF, 0xFF, 0xFF]);
        let mut out = Vec::new();
        Tags::read(&big_i).unwrap().write(&mut out).unwrap();
        assert_eq!(out, big_i);
    }

    /// `(char) aSignedByte` sign-extends, so the character is not the byte. The bytes still
    /// survive the round trip, because the write truncates it back.
    #[test]
    fn a_high_char_tag_is_sign_extended_in_memory_only() {
        assert_eq!(java_char(0xE9), 0xFFE9);
        assert_eq!(java_char(b'Q'), 0x0051);
        let bytes = block("CB", b'A', &[0xE9]);
        let tags = Tags::read(&bytes).expect("reads");
        assert_eq!(tags.get(t("CB")), Some(&TagValue::Char(0xE9)));
        let mut out = Vec::new();
        tags.write(&mut out).unwrap();
        assert_eq!(out, bytes);
    }

    /// The unsigned flag is the case of the type letter and nothing else: the elements stay
    /// signed, so a `C` array holding 0xFF comes back as -1.
    #[test]
    fn an_unsigned_array_keeps_signed_elements() {
        let tags =
            Tags::read(&block("BC", b'B', &[b'C', 3, 0, 0, 0, 0xFF, 0x00, 0x7F])).expect("reads");
        assert_eq!(
            tags.get(t("BC")),
            Some(&TagValue::ByteArray {
                values: vec![-1, 0, 127],
                unsigned: true,
            })
        );
    }

    /// Sorted by the packed short, so by the second character first, whatever order the file had.
    #[test]
    fn a_block_comes_back_sorted_by_the_packed_short() {
        let mut bytes = Vec::new();
        for (name, value) in [("ZA", 1u8), ("AZ", 2), ("NM", 3), ("MD", 4)] {
            bytes.extend_from_slice(&block(name, b'c', &[value]));
        }
        let tags = Tags::read(&bytes).expect("reads");
        let order: Vec<String> = tags.iter().map(|(tag, _)| tag.to_string()).collect();
        assert_eq!(order, ["ZA", "MD", "NM", "AZ"]);
    }

    /// A repeated tag replaces rather than duplicates, and the last one in the file wins.
    #[test]
    fn a_repeated_tag_leaves_one_entry_and_the_last_value() {
        let mut bytes = block("NM", b'c', &[1]);
        bytes.extend_from_slice(&block("NM", b'c', &[2]));
        bytes.extend_from_slice(&block("NM", b'c', &[3]));
        let tags = Tags::read(&bytes).expect("reads");
        assert_eq!(tags.len(), 1);
        assert_eq!(tags.get(t("NM")), Some(&TagValue::Int(3)));
    }

    #[test]
    fn an_empty_block_is_an_empty_list_and_not_an_error() {
        assert_eq!(Tags::read(&[]), Ok(Tags::new()));
    }

    /// Every way a block can be malformed, with the message the reference raises.
    #[test]
    fn the_read_errors_are_the_reference_errors() {
        let cases: &[(Vec<u8>, TagReadError, &str)] = &[
            (
                block("XX", b'q', &[1]),
                TagReadError::UnrecognizedType(b'q'),
                "Unrecognized tag type: q",
            ),
            (
                block("XX", b'B', &[b'q', 1, 0, 0, 0, 1]),
                TagReadError::UnrecognizedArrayType(b'q'),
                "Unrecognized tag array type: q",
            ),
            (
                block("XX", b'Z', b"ab"),
                TagReadError::UnterminatedString,
                "Null-terminated string tag value is not null terminated.",
            ),
            (b"XX".to_vec(), TagReadError::BufferUnderflow, ""),
            (
                block("XX", b'B', &[b'c', 0xFF, 0xFF, 0xFF, 0xFF]),
                TagReadError::NegativeArraySize(-1),
                "-1",
            ),
            (
                block("XX", b'H', b"486\0"),
                TagReadError::OddHexLength("486".into()),
                "Hex representation of byte string does not have even number of hex chars: 486",
            ),
            (
                block("XX", b'H', b"4G\0"),
                TagReadError::NotAHexDigit('G'),
                "Not a valid hex digit: G",
            ),
        ];
        for (bytes, expect, message) in cases {
            let error = Tags::read(bytes).expect_err("refused");
            assert_eq!(&error, expect);
            assert_eq!(error.message(), *message);
        }
    }
}
