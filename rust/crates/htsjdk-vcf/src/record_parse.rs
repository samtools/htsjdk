//! Reading one VCF data line into a `VariantContext`, sites only.
//!
//! Ported from `htsjdk.variant.vcf.AbstractVCFCodec` (`decodeLine`, `parseVCFLine`, `parseInfo`,
//! `parseAlleles`, `checkAllele`, `parseQual`) and `htsjdk.tribble.util.ParsingUtils.split`
//! (htsjdk 4.2.0).
//!
//! Genotypes are not here. `LazyGenotypesContext` defers them until something asks, and the
//! deferral is itself observable, so it gets its own slice; this decodes the eight site columns and
//! keeps the genotype block as the raw text the splitter produced.
//!
//! # The splitter is not `String.split`
//!
//! `ParsingUtils.split(line, parts, '\t', true)` fills a **fixed-size** array, and both of its
//! peculiarities change what a record means:
//!
//!  * **a leading delimiter is skipped, not honoured.** `if (end == 0) { start = 1; ... }`, so a
//!    line beginning with a tab loses its first character instead of producing an empty first
//!    column. A record whose CHROM is empty therefore parses as a record whose CHROM is the second
//!    column's text;
//!  * **trailing columns are condensed into the last slot.** The array is
//!    `min(header.getColumnCount(), 9)` long, so every genotype column after the first arrives
//!    joined back together with tabs in `parts[8]`. That is why the count check compares against 9
//!    and not against the number of samples: the record is *always* nine tokens once a header has
//!    samples, whatever the sample count.
//!
//! # `END` decides the stop, and it is trusted
//!
//! When the INFO field carries `END`, the stop comes from it and the reference allele's length is
//! ignored, so a record can end before it starts. Only a value that fails to parse is refused.
//!
//! # A flag written as `KEY=0` disappears
//!
//! `parseInfo` looks the key up in the header, and if it is declared `Flag` and the value is the
//! string `0`, the attribute is **skipped entirely** rather than stored as false. The same file
//! read against a header that does not declare `KEY` keeps `KEY=0` as a string, so the header
//! changes the record.

use crate::allele::Allele;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use crate::header::{HeaderLine, LineType, VcfHeader};
use crate::header_parse::VcfVersion;
use crate::text_transformer::TextTransformer;
use crate::variant::{Value, VariantContext, NO_LOG10_PERROR};

/// `VCFConstants.MISSING_VALUE_v4`.
pub const MISSING_VALUE: &str = ".";
/// The eight columns every record has.
pub const NUM_STANDARD_FIELDS: usize = 8;

/// The failures the record decoder produces, kept apart by their Java class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordError {
    /// `TribbleException`, which `generateException` raises with a line number in front.
    Tribble(String),
    /// `TribbleException.InternalCodecException`, which the genotype layer raises.
    InternalCodec(String),
    /// `java.lang.NumberFormatException`, which `parseQual` lets through uncaught: a malformed
    /// QUAL is not a malformed VCF, it is a raw JDK failure with no line number attached.
    NumberFormat(String),
}

impl RecordError {
    pub fn class(&self) -> &'static str {
        match self {
            RecordError::Tribble(_) => "htsjdk.tribble.TribbleException",
            RecordError::InternalCodec(_) => {
                "htsjdk.tribble.TribbleException$InternalCodecException"
            }
            RecordError::NumberFormat(_) => "java.lang.NumberFormatException",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            RecordError::Tribble(message)
            | RecordError::InternalCodec(message)
            | RecordError::NumberFormat(message) => message,
        }
    }
}

impl std::fmt::Display for RecordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.class(), self.message())
    }
}

impl std::error::Error for RecordError {}

/// What one decoded data line yields.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedRecord {
    pub variant: VariantContext,
    /// `parts[8]` as the splitter produced it: every genotype column joined back with tabs. Left
    /// undecoded on purpose, since `LazyGenotypesContext` is its own slice.
    pub genotype_block: Option<String>,
    /// Whether [`decode_line_raw_info`] found INFO in the one form that decoding and re-encoding
    /// reproduces byte for byte, and so left it as the line's text: `variant.attributes` is then
    /// empty.
    pub info_kept: bool,
}

/// `ParsingUtils.split(aString, tokens, delim, condenseTrailingTokens)`.
///
/// Returns the tokens, at most `max_tokens` of them. Reproduced rather than replaced by
/// `str::split` because two of its behaviours differ from every ordinary splitter: a delimiter at
/// position zero is skipped, and trailing tokens are condensed into the last slot.
pub fn split_condensed(
    text: &str,
    delimiter: char,
    max_tokens: usize,
    condense: bool,
) -> Vec<String> {
    split_condensed_borrowed(text, delimiter, max_tokens, condense)
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// The same splitter, answering with slices of the input.
///
/// The caller that keeps the tokens takes [`split_condensed`]; the one that reads them and drops
/// them takes this. Every VCF line went through the first, and every line therefore allocated a
/// `String` per column plus a `Vec<char>` of the whole line -- four bytes per character of a file
/// that is being read once.
///
/// Splitting on bytes rather than characters is safe for the reason it is fast: the delimiters
/// here are `\t`, `;` and `,`, and a multi-byte UTF-8 character never contains an ASCII byte, so
/// the token boundaries are the same ones the character walk found.
pub fn split_condensed_borrowed(
    text: &str,
    delimiter: char,
    max_tokens: usize,
    condense: bool,
) -> Vec<&str> {
    let mut tokens = vec![""; max_tokens];
    let count = split_into(text, delimiter, &mut tokens, condense);
    tokens.truncate(count);
    tokens
}

/// The same splitter into `tokens`, at most `tokens.len()` of them, answering how many it wrote:
/// for a caller with a bound on the count, a line split without allocating.
pub fn split_into<'t>(
    text: &'t str,
    delimiter: char,
    tokens: &mut [&'t str],
    condense: bool,
) -> usize {
    debug_assert!(
        delimiter.is_ascii(),
        "the byte scan below assumes an ASCII delimiter"
    );
    let max_tokens = tokens.len();
    debug_assert!(
        max_tokens > 0,
        "upstream sizes the array from a column count"
    );
    let bytes = text.as_bytes();
    let needle = delimiter as u8;
    let index_of = |from: usize| find_byte(bytes, from, needle);

    let mut count = 0usize;
    let mut start = 0usize;
    let mut end = index_of(0);

    // The leading-delimiter case: the first character is stepped over rather than producing an
    // empty first token.
    if end == Some(0) {
        if bytes.len() > 1 {
            start = 1;
            end = index_of(start);
        } else {
            return 0;
        }
    }

    let take = |from: usize, to: usize| &text[from..to];

    let Some(mut end) = end else {
        tokens[0] = take(start, bytes.len());
        return 1;
    };

    // `end > 0` upstream, and `end` can only be zero at the very start, which is handled above.
    while end > 0 && count < max_tokens {
        tokens[count] = take(start, end);
        count += 1;
        start = end + 1;
        match index_of(start) {
            Some(next) => end = next,
            None => break,
        }
    }

    if condense && count == max_tokens {
        // The condensed last token is the delimiter's own span: from where the last token began to
        // the end of the line, which is exactly what joining them back with the delimiter produced.
        let last = count - 1;
        let last_start = start - 1 - tokens[last].len();
        tokens[last] = take(last_start, bytes.len());
    } else if count < max_tokens {
        tokens[count] = take(start, bytes.len());
        count += 1;
    }

    count
}

/// The first `needle` in `bytes` at or after `from`, eight bytes at a time: the columns of a line
/// are short, too short for `memchr` to pay for its setup, and too many for a byte loop.
pub(crate) fn find_byte(bytes: &[u8], from: usize, needle: u8) -> Option<usize> {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const HIGHS: u64 = 0x8080_8080_8080_8080;
    let splat = ONES * u64::from(needle);
    let mut at = from;
    while let Some(chunk) = bytes.get(at..at + 8) {
        let word = u64::from_le_bytes(chunk.try_into().expect("eight bytes")) ^ splat;
        // The lowest zero byte sets the lowest high bit; a borrow can set higher ones spuriously,
        // never a lower one.
        let zero = word.wrapping_sub(ONES) & !word & HIGHS;
        if zero != 0 {
            return Some(at + (zero.trailing_zeros() / 8) as usize);
        }
        at += 8;
    }
    bytes
        .get(at..)?
        .iter()
        .position(|&b| b == needle)
        .map(|p| p + at)
}

/// `VCFHeader.getColumnCount`.
pub fn column_count(header: &VcfHeader) -> usize {
    NUM_STANDARD_FIELDS
        + if header.samples.is_empty() {
            0
        } else {
            header.samples.len() + 1
        }
}

/// `AbstractVCFCodec.decodeLine`.
///
/// `Ok(None)` is the header-line case: a line starting with `#` is skipped rather than refused,
/// because the codec is handed lines by a reader that has already passed the header once.
///
/// This builds the header's [`InfoTypes`] on every call, which costs as much as decoding a line
/// of a header with hundreds of INFO lines: for more than a few lines, build one [`InfoTypes`]
/// and call [`decode_line_with`].
pub fn decode_line(
    line: &str,
    header: &VcfHeader,
    line_number: usize,
    version: VcfVersion,
) -> Result<Option<DecodedRecord>, RecordError> {
    decode_line_with(line, header, &InfoTypes::new(header), line_number, version)
}

/// The header's IDs, looked up for every INFO and FORMAT key of every record (and INFO types per read): a few dozen short
/// ASCII keys, where SipHash's rounds were a fifth of encoding. FxHash's word step instead.
/// shortcut: not collision-resistant; a header crafted to collide only slows its own encoding.
pub(crate) type IdSet = HashSet<String, BuildHasherDefault<IdHasher>>;

#[derive(Default)]
pub(crate) struct IdHasher(u64);

impl IdHasher {
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

impl Hasher for IdHasher {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.add(u64::from_le_bytes(*word));
        }
        if !rest.is_empty() {
            // Byte by byte: a copy of a length known only here is a call to memmove.
            let word = rest
                .iter()
                .rev()
                .fold(0u64, |word, &byte| word << 8 | byte as u64);
            self.add(word);
        }
    }

    fn write_u8(&mut self, byte: u8) {
        self.add(byte as u64);
    }

    fn finish(&self) -> u64 {
        // The table picks buckets from the low bits, which the multiply leaves weakest.
        self.0.rotate_left(26)
    }
}

/// The declared type of every INFO id in a header, built once per file rather than looked up by
/// scanning every header line for every INFO key of every record. It owns its ids, so a caller
/// can keep it beside the header it was built from; it is that header's only.
#[derive(Debug, Clone)]
pub struct InfoTypes {
    types: HashMap<String, LineType, BuildHasherDefault<IdHasher>>,
    /// Which build this is, never reused: an encoder remembers the one it found its INFO ids in.
    id: u64,
}

impl InfoTypes {
    pub fn new(header: &VcfHeader) -> Self {
        let mut types = HashMap::default();
        for line in &header.lines {
            if let HeaderLine::Compound {
                key, id, line_type, ..
            } = line
            {
                // The FIRST declaration of a repeated id wins, as the scan it replaces did.
                if key == "INFO" {
                    types.entry(id.clone()).or_insert(*line_type);
                }
            }
        }
        Self::from_types(types)
    }

    fn from_types(types: HashMap<String, LineType, BuildHasherDefault<IdHasher>>) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self { types, id }
    }

    fn get(&self, key: &str) -> Option<LineType> {
        self.types.get(key).copied()
    }

    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn ids(&self) -> impl Iterator<Item = &str> {
        self.types.keys().map(String::as_str)
    }
}

/// [`decode_line`] with the header's [`InfoTypes`] built by the caller, once for many lines.
pub fn decode_line_with(
    line: &str,
    header: &VcfHeader,
    info_types: &InfoTypes,
    line_number: usize,
    version: VcfVersion,
) -> Result<Option<DecodedRecord>, RecordError> {
    decode_line_inner(line, header, info_types, line_number, version, false)
}

/// [`decode_line_with`], with INFO left as its text when that text is canonical (see
/// [`raw_info_is_canonical`]): no attribute is built, and an encoder writes the text back. Every
/// refusal [`decode_line_with`] makes is made here too, at the same line.
pub fn decode_line_raw_info(
    line: &str,
    header: &VcfHeader,
    info_types: &InfoTypes,
    line_number: usize,
    version: VcfVersion,
) -> Result<Option<DecodedRecord>, RecordError> {
    decode_line_inner(line, header, info_types, line_number, version, true)
}

fn decode_line_inner(
    line: &str,
    header: &VcfHeader,
    info_types: &InfoTypes,
    line_number: usize,
    version: VcfVersion,
    keep_raw_info: bool,
) -> Result<Option<DecodedRecord>, RecordError> {
    if line.starts_with('#') {
        return Ok(None);
    }

    let has_genotypes = !header.samples.is_empty();
    let max_tokens = column_count(header).min(NUM_STANDARD_FIELDS + 1);
    let mut tokens = [""; NUM_STANDARD_FIELDS + 1];
    let count = split_into(line, '\t', &mut tokens[..max_tokens], true);
    let parts = &tokens[..count];

    let expected = if has_genotypes {
        NUM_STANDARD_FIELDS + 1
    } else {
        NUM_STANDARD_FIELDS
    };
    if parts.len() != expected {
        // The number in the message is **not** the number that was just checked. Upstream the
        // check is `header.hasGenotypingData() ? 9 : 8` and the message is
        // `header == null ? 8 : 9`, so a sites-only file, whose records are checked against 8,
        // is told it was expecting 9. A port that formats `expected` into the message agrees with
        // the check and disagrees with htsjdk.
        return Err(RecordError::Tribble(format!(
            "Line {line_number}: there aren't enough columns for line {line} (we expected {} \
             tokens, and saw {} )",
            NUM_STANDARD_FIELDS + 1,
            parts.len()
        )));
    }

    // `parseVCFLine` increments the line counter on entry, so every field error below reports one
    // more than the column check above does.
    parse_vcf_line(parts, info_types, line_number + 1, version, keep_raw_info).map(Some)
}

/// `AbstractVCFCodec.parseVCFLine`.
fn parse_vcf_line(
    parts: &[&str],
    info_types: &InfoTypes,
    line_number: usize,
    version: VcfVersion,
    keep_raw_info: bool,
) -> Result<DecodedRecord, RecordError> {
    let contig = parts[0].to_string();

    let pos: i64 = parts[1].parse().map_err(|_| {
        generate_exception(
            line_number,
            &format!(
                "{} is not a valid start position in the VCF format",
                parts[1]
            ),
        )
    })?;

    // Empty and `.` are different: one is a refusal, the other is "no ID".
    let id = if parts[2].is_empty() {
        return Err(generate_exception(
            line_number,
            "The VCF specification requires a valid ID field",
        ));
    } else {
        parts[2].to_string()
    };

    // The reference is upper-cased before anything looks at it, so a lower-case REF is not an
    // error, it is silently rewritten.
    let reference: std::borrow::Cow<str> = if !parts[3].is_ascii() {
        parts[3].to_uppercase().into()
    } else if parts[3].bytes().any(|b| b.is_ascii_lowercase()) {
        parts[3].to_ascii_uppercase().into()
    } else {
        parts[3].into()
    };
    let alts = parts[4];

    let log10_p_error = parse_qual(parts[5])?;
    let filters = parse_filters(parts[6], line_number)?;
    let canonical = keep_raw_info
        .then(|| canonical_info(parts[7], info_types, version, false))
        .flatten();
    let attributes = match canonical {
        Some(_) => Vec::new(),
        None => parse_info(parts[7], info_types, line_number, version)?,
    };

    // `END` wins over the reference allele's length, and nothing checks that the result is sane.
    // A canonical text's value is the text the attribute would format to.
    let end = match canonical {
        Some(canonical) => canonical.end.map(std::borrow::Cow::Borrowed),
        None => attributes
            .iter()
            .find(|(key, _)| key == "END")
            .map(|(_, value)| std::borrow::Cow::Owned(value_text(value))),
    };
    let stop = match end {
        Some(text) => text.parse::<i64>().map_err(|_| {
            generate_exception(line_number, "the END value in the INFO field is not valid")
        })?,
        None => pos + reference.len() as i64 - 1,
    };

    let alleles = parse_alleles(&reference, alts, line_number)?;
    // `VariantContext.makeAlleles`, reached through `builder.make()`: reference status is
    // ignored, so an ALT equal to REF is as much a duplicate as a repeated ALT. The one flagged is
    // always an ALT (the reference comes first), so `toString` adds no `*`.
    for (i, allele) in alleles.iter().enumerate() {
        if alleles[..i]
            .iter()
            .any(|seen| seen.equals_ignore_ref(allele))
        {
            return Err(generate_exception(
                line_number,
                &format!(
                    "Duplicate allele added to VariantContext: {}",
                    allele.display_string()
                ),
            ));
        }
    }

    // `VariantContext::new` with every field set, the strings moved rather than copied.
    let variant = VariantContext {
        contig,
        start: pos,
        stop,
        id,
        alleles,
        log10_p_error,
        filters,
        attributes,
        genotypes: Default::default(),
    };

    Ok(DecodedRecord {
        variant,
        genotype_block: parts
            .get(NUM_STANDARD_FIELDS)
            .map(|block| block.to_string()),
        info_kept: canonical.is_some(),
    })
}

/// Whether an INFO column is in the one form [`parse_info`] then `writeInfoString` gives back
/// unchanged, so it can be carried as text: keys non-empty and strictly ascending (the encoder's
/// sort, with no repeat for the last-wins `put` to fold), and no field the decoder rewrites --
/// `KEY=` (the missing value), a declared Flag's `KEY=0` (dropped), a bare key declared other than
/// Flag (`KEY=.`), or a `%` under 4.3 (unescaped). `.` and the texts [`parse_info`] refuses are
/// left to it.
pub fn raw_info_is_canonical(text: &str, info_types: &InfoTypes, version: VcfVersion) -> bool {
    canonical_info(text, info_types, version, false).is_some()
}

/// What [`canonical_info`] found of a canonical INFO text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CanonicalInfo<'t> {
    /// The text of `END`: `None` when there is none, `Some("")` for a bare `END`.
    pub end: Option<&'t str>,
    /// Every key is declared in the header, so an encoder with its INFO ids need not look again.
    pub declared: bool,
}

/// [`raw_info_is_canonical`], answering with what it found when it is. Every key is looked up
/// only when `check_keys` asks for [`CanonicalInfo::declared`]; otherwise it is `false`.
fn canonical_info<'t>(
    text: &'t str,
    info_types: &InfoTypes,
    version: VcfVersion,
    check_keys: bool,
) -> Option<CanonicalInfo<'t>> {
    if text.is_empty() || text == MISSING_VALUE {
        return None;
    }
    let percent = matches!(
        TextTransformer::for_version(version),
        TextTransformer::PercentEncoded
    );
    // One pass over the bytes, `info_fields` and the tab, space and `%` checks fused: INFO is most
    // of a sites-only line. A key stops at `;` or `=`, a value only at `;`.
    const KEY_STOP: u8 = 1;
    const VALUE_STOP: u8 = 2;
    const REFUSE: u8 = 4;
    const PERCENT: u8 = 8;
    static CLASS: [u8; 256] = {
        let mut class = [0u8; 256];
        class[b';' as usize] = KEY_STOP | VALUE_STOP;
        class[b'=' as usize] = KEY_STOP;
        class[b'\t' as usize] = REFUSE;
        class[b' ' as usize] = REFUSE;
        class[b'%' as usize] = PERCENT;
        class
    };
    let value_stop = VALUE_STOP | REFUSE | if percent { PERCENT } else { 0 };
    let bytes = text.as_bytes();
    let mut previous: Option<&str> = None;
    let mut end = None;
    let mut declared = true;
    let mut from = 0;
    loop {
        let mut at = from;
        while at < bytes.len() && CLASS[bytes[at] as usize] & (KEY_STOP | REFUSE) == 0 {
            at += 1;
        }
        // Every boundary is at an ASCII byte, so every slice is on a char boundary.
        let key = &text[from..at];
        if key.is_empty() || previous.is_some_and(|previous| key <= previous) {
            return None;
        }
        previous = Some(key);
        let value = if at < bytes.len() && bytes[at] == b'=' {
            let value_from = at + 1;
            at = value_from;
            while at < bytes.len() && CLASS[bytes[at] as usize] & value_stop == 0 {
                at += 1;
            }
            Some(&text[value_from..at])
        } else {
            None
        };
        if at < bytes.len() && bytes[at] != b';' {
            return None; // a tab, a space, or a `%` under 4.3
        }
        if key == "END" {
            end = Some(value.unwrap_or(""));
        }
        // Only a bare key and a `0` need their type to be judged.
        let line_type = if check_keys || value.is_none_or(|value| value == "0") {
            info_types.get(key)
        } else {
            None
        };
        declared &= line_type.is_some();
        match value {
            Some(value) => {
                if value.is_empty() || (value == "0" && line_type == Some(LineType::Flag)) {
                    return None;
                }
            }
            None => {
                if line_type.is_some_and(|t| t != LineType::Flag) {
                    return None;
                }
            }
        }
        if at == bytes.len() {
            return Some(CanonicalInfo {
                end,
                declared: declared && check_keys,
            });
        }
        from = at + 1;
    }
}

/// What [`raw_site`] proved of a line: where its eight site columns end, and the site.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RawSite {
    pub cols: [u32; NUM_STANDARD_FIELDS],
    pub start: i64,
    pub stop: i64,
    /// INFO is not `.`: it is kept as text.
    pub info_kept: bool,
    /// Every INFO key is declared in the header the record was read with.
    pub info_declared: bool,
    pub qual: QualText,
}

/// How QUAL's text becomes what `formatQualValue` writes for it: as it is (`.`, `5`, `5.25`), with
/// a `0` added (`5.2` is `5.20`), or cut at the point (`5.0` and `5.00` are `5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualText {
    AsIs,
    Pad,
    Whole,
    /// Parsed and formatted as the decode then the encode would.
    Value,
}

/// Whether the codec would decode `line` without refusing it and the encoder would write its
/// eight site columns back exactly as they are, the decision picard-rs's raw-sites grammar made:
/// POS digits with no leading zero; REF bases, ALT `.` or distinct bases other than REF, `*` or
/// `<ID>`; QUAL `.` or as `%.2f` then the `.00` trim prints it; FILTER `.`, `PASS` or a sorted
/// list; INFO `.` or [`raw_info_is_canonical`] with an integer END. `None` sends the line to the
/// whole decode, which refuses it or rewrites a column.
pub(crate) fn raw_site(
    line: &str,
    expected: usize,
    info_types: &InfoTypes,
    check_keys: bool,
    version: VcfVersion,
) -> Option<RawSite> {
    // A leading tab is skipped by the splitter, so CHROM would not start the line.
    if line.starts_with(['\t', '#']) {
        return None;
    }
    // `split_into` with `expected` tokens, condensed: the first `expected - 1` columns, then the
    // rest of the line, which is never scanned here -- INFO's own pass refuses a tab in it.
    let bytes = line.as_bytes();
    let mut tokens = [""; NUM_STANDARD_FIELDS + 1];
    let mut from = 0;
    for token in &mut tokens[..expected - 1] {
        let tab = find_byte(bytes, from, b'\t')?;
        *token = &line[from..tab];
        from = tab + 1;
    }
    tokens[expected - 1] = &line[from..];
    let [_, pos, id, reference, alts, qual, filter, info, ..] = tokens;
    let digits = |text: &[u8]| !text.is_empty() && text.iter().all(u8::is_ascii_digit);
    let plain = |text: &[u8]| digits(text) && (text.len() == 1 || text[0] != b'0');
    let bases = |text: &[u8]| {
        !text.is_empty()
            && text
                .iter()
                .all(|b| matches!(b, b'A' | b'C' | b'G' | b'T' | b'N'))
    };
    if !plain(pos.as_bytes()) || pos.len() > 18 || id.is_empty() || !bases(reference.as_bytes()) {
        return None;
    }
    if alts != MISSING_VALUE {
        let entries = || alts.as_bytes().split(|&b| b == b',');
        for (index, alt) in entries().enumerate() {
            let symbolic = alt.len() > 2
                && alt[0] == b'<'
                && alt[alt.len() - 1] == b'>'
                && !alt[1..alt.len() - 1]
                    .iter()
                    .any(|b| matches!(b, b'<' | b'>' | b'[' | b']'));
            if !(bases(alt) || alt == b"*" || symbolic)
                || alt == reference.as_bytes()
                || entries().take(index).any(|seen| seen == alt)
            {
                return None;
            }
        }
    }
    // QUAL with at most two decimals, below 1e7: `%.2f` of its value is the text with two
    // decimals (`qual * 100` is within an ulp of an integer), and the `.00` trim follows. Any
    // other number (`3.5e+06`, `007`, `1.234`) is formatted from its value at the write.
    let qual_text = if qual == MISSING_VALUE {
        QualText::AsIs
    } else {
        let point = qual.bytes().position(|b| b == b'.');
        let (whole, decimals) = match point {
            Some(at) => (&qual.as_bytes()[..at], &qual.as_bytes()[at + 1..]),
            None => (qual.as_bytes(), &b""[..]),
        };
        if !plain(whole)
            || whole.len() > 7
            || (point.is_some() && (decimals.len() > 2 || !digits(decimals)))
        {
            parse_qual(qual).ok()?;
            QualText::Value
        } else if !decimals.iter().all(|&b| b == b'0') {
            if decimals.len() == 1 {
                QualText::Pad
            } else {
                QualText::AsIs
            }
        } else if point.is_some() {
            QualText::Whole
        } else {
            QualText::AsIs
        }
    };
    if filter != MISSING_VALUE && filter != "PASS" {
        let mut previous: &[u8] = b"";
        for (index, f) in filter.as_bytes().split(|&b| b == b';').enumerate() {
            if f.is_empty() || (index > 0 && f < previous) {
                return None;
            }
            previous = f;
        }
        if filter == "0" {
            return None;
        }
    }
    let start: i64 = pos.parse().ok()?;
    let (info_kept, end, info_declared) = if info == MISSING_VALUE {
        (false, None, true)
    } else {
        let canonical = canonical_info(info, info_types, version, check_keys)?;
        (true, canonical.end, canonical.declared)
    };
    let stop = match end {
        Some(end) => end.parse().ok()?,
        None => start + reference.len() as i64 - 1,
    };
    let end_of =
        |column: &str| (column.as_ptr() as usize - line.as_ptr() as usize + column.len()) as u32;
    let mut cols = [0u32; NUM_STANDARD_FIELDS];
    for (end, column) in cols.iter_mut().zip(&tokens) {
        *end = end_of(column);
    }
    Some(RawSite {
        cols,
        start,
        stop,
        info_kept,
        info_declared,
        qual: qual_text,
    })
}

/// The value text of `key` in a canonical INFO text: `""` for a bare key, `None` when absent.
pub fn raw_info_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    info_fields(text).find_map(|(_, k, value)| (k == key).then(|| value.unwrap_or("")))
}

/// An INFO text's fields as `split(';')` gives them, each with its key and, after its first `=`,
/// its value: one pass over the bytes, where splitting then searching each field made two.
pub fn info_fields(text: &str) -> impl Iterator<Item = (&str, &str, Option<&str>)> + Clone {
    let bytes = text.as_bytes();
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let from = next?;
        let (mut at, mut equals) = (from, None);
        while at < bytes.len() && bytes[at] != b';' {
            if bytes[at] == b'=' && equals.is_none() {
                equals = Some(at);
            }
            at += 1;
        }
        next = (at < bytes.len()).then_some(at + 1);
        // Every boundary is at an ASCII byte, so every slice is on a char boundary.
        let field = &text[from..at];
        Some(match equals {
            Some(e) => (field, &text[from..e], Some(&text[e + 1..at])),
            None => (field, field, None),
        })
    })
}

/// The attributes [`parse_info`] builds from a canonical INFO text, in its order.
pub fn raw_info_attributes(text: &str) -> Vec<(String, Value)> {
    info_fields(text)
        .map(|(_, key, value)| match value {
            Some(value) if value.contains(',') => (
                key.to_string(),
                Value::List(
                    value
                        .split(',')
                        .map(|p| Value::Str(p.to_string()))
                        .collect(),
                ),
            ),
            Some(value) => (key.to_string(), Value::Str(value.to_string())),
            None => (key.to_string(), Value::Bool(true)),
        })
        .collect()
}

/// `generateException`, whose wording is not the column check's.
///
/// Two different messages carry the line number in this one decoder: `generateException` writes
/// "The provided VCF file is malformed at approximately line number N" and the column check writes
/// "Line N". They are also **different numbers**: `parseVCFLine` increments the counter on entry,
/// so a field error reports the record's own line while the column check, which runs before that
/// increment, reports the line before it.
fn generate_exception(line_number: usize, message: &str) -> RecordError {
    RecordError::Tribble(format!(
        "The provided VCF file is malformed at approximately line number {line_number}: {message}"
    ))
}

/// `AbstractVCFCodec.parseQual`.
///
/// Three answers, not two: `.` is "no quality", a VCF 3 style `-1` is *also* "no quality" (within
/// an epsilon, so `-1.0` and `-0.9999999` both qualify), and anything else is divided by -10.
pub(crate) fn parse_qual(text: &str) -> Result<f64, RecordError> {
    if text == MISSING_VALUE {
        return Ok(NO_LOG10_PERROR);
    }
    let value: f64 = text.parse().map_err(|_| {
        // `VCFUtils.parseVcfDouble` throws a NumberFormatException, which nothing catches: it
        // reaches the caller as a raw JDK failure with no line number and no "malformed VCF".
        RecordError::NumberFormat(format!("For input string: \"{text}\""))
    })?;
    // `VCFConstants.MISSING_QUALITY_v3_DOUBLE` is -1 and the epsilon is 1e-6.
    if value < 0.0 && (value - -1.0).abs() < 1e-6 {
        return Ok(NO_LOG10_PERROR);
    }
    Ok(value / -10.0)
}

/// `VCFCodec.parseFilters`.
///
/// `None` is "no filters were applied", which is a different file from `Some(vec![])`, "filters
/// were applied and passed".
pub fn parse_filters_public(
    text: &str,
    line_number: usize,
) -> Result<Option<Vec<String>>, RecordError> {
    parse_filters(text, line_number)
}

fn parse_filters(text: &str, line_number: usize) -> Result<Option<Vec<String>>, RecordError> {
    if text == MISSING_VALUE {
        return Ok(None);
    }
    if text == "PASS" {
        return Ok(Some(Vec::new()));
    }
    if text == "0" {
        return Err(generate_exception(
            line_number,
            "0 is an invalid filter name in vcf4",
        ));
    }
    if text.is_empty() {
        return Err(generate_exception(
            line_number,
            &format!("The VCF specification requires a valid filter status: filter was {text}"),
        ));
    }
    Ok(Some(text.split(';').map(str::to_string).collect()))
}

/// `AbstractVCFCodec.parseInfo`.
fn parse_info(
    text: &str,
    info_types: &InfoTypes,
    line_number: usize,
    version: VcfVersion,
) -> Result<Vec<(String, Value)>, RecordError> {
    let mut attributes: Vec<(String, Value)> = Vec::new();
    // The transformer runs on the value **before** the Flag test below, so under 4.3 a declared
    // Flag written as `DB=%30` is dropped exactly as `DB=0` is. The key is never transformed.
    let transformer = TextTransformer::for_version(version);

    if text.is_empty() {
        return Err(generate_exception(
            line_number,
            "The VCF specification requires a valid (non-zero length) info field",
        ));
    }
    if text == MISSING_VALUE {
        return Ok(attributes);
    }
    if text.contains('\t') || text.contains(' ') {
        return Err(generate_exception(
            line_number,
            &format!(
                "The VCF specification does not allow for whitespace in the INFO field. Offending \
                 field value was \"{text}\""
            ),
        ));
    }

    attributes.reserve(1 + text.bytes().filter(|&b| b == b';').count());
    for field in text.split(';') {
        let (key, value) = match field.find('=') {
            Some(equals) => {
                let key = field[..equals].to_string();
                let raw = &field[equals + 1..];
                if !raw.contains(',') {
                    let decoded = transformer.decode(raw);
                    // A declared Flag written as `KEY=0` is dropped rather than stored.
                    if decoded == "0" && info_types.get(&key) == Some(LineType::Flag) {
                        continue;
                    }
                    (key, Value::Str(decoded))
                } else {
                    (
                        key,
                        Value::List(
                            raw.split(',')
                                .map(|p| Value::Str(transformer.decode(p)))
                                .collect(),
                        ),
                    )
                }
            }
            None => {
                let key = field.to_string();
                // A bare key whose header type is not Flag becomes the *string* ".", not a flag
                // and not an absence.
                match info_types.get(&key) {
                    // `VCFConstants.MISSING_VALUE_v4` itself, not a substring that reads the same.
                    // The two are indistinguishable in every rendering and are *not*
                    // indistinguishable to `getAttributeAsInt`, which tests the reference; see
                    // [`crate::attributes`].
                    Some(line_type) if line_type != LineType::Flag => (key, Value::Missing),
                    _ => (key, Value::Bool(true)),
                }
            }
        };
        // `key=` with nothing after it is assigned the missing-value **constant**, which is a
        // different object from a `.` written in the file even though both render as ".".
        let value = match &value {
            Value::Str(text) if text.is_empty() => Value::Missing,
            _ => value,
        };
        put(&mut attributes, key, value);
    }

    Ok(attributes)
}

/// The attributes go into a `HashMap`, so a repeated key keeps the **last** value. The order is
/// not observable: the encoder sorts before writing.
pub(crate) fn put(attributes: &mut Vec<(String, Value)>, key: String, value: Value) {
    if let Some(slot) = attributes.iter_mut().find(|(existing, _)| *existing == key) {
        slot.1 = value;
    } else {
        attributes.push((key, value));
    }
}

fn value_text(value: &Value) -> String {
    match value {
        Value::Str(text) => text.clone(),
        other => other.format().unwrap_or_default(),
    }
}

/// `AbstractVCFCodec.parseAlleles`.
///
/// A no-call alternate (`.`) is checked and then **not added**, so `A` with an ALT of `.` yields a
/// one-allele record rather than a two-allele one.
fn parse_alleles(
    reference: &str,
    alts: &str,
    line_number: usize,
) -> Result<Vec<Allele>, RecordError> {
    check_allele(reference, true, line_number)?;
    // Sized from ALT's comma count, so a multi-allelic record allocates once.
    let mut alleles = Vec::with_capacity(2 + alts.bytes().filter(|&b| b == b',').count());
    alleles.push(
        Allele::from_str(reference, true)
            .map_err(|e| generate_exception(line_number, &format!("{e:?}")))?,
    );

    // `alts.indexOf(',') == -1` takes a different path, but both end in the same per-allele check.
    for alt in alts.split(',') {
        check_allele(alt, false, line_number)?;
        let allele = Allele::from_str(alt, false)
            .map_err(|e| generate_exception(line_number, &format!("{e:?}")))?;
        if !allele.is_no_call() {
            alleles.push(allele);
        }
    }

    Ok(alleles)
}

/// `AbstractVCFCodec.checkAllele`, whose message depends on *why* the allele is unacceptable.
fn check_allele(allele: &str, is_ref: bool, line_number: usize) -> Result<(), RecordError> {
    if allele.is_empty() {
        return Err(generate_exception(
            line_number,
            "empty alleles are not permitted in VCF records",
        ));
    }

    if crate::allele::would_be_symbolic(allele.as_bytes()) {
        if is_ref {
            return Err(generate_exception(
                line_number,
                &format!("Symbolic alleles not allowed as reference allele: {allele}"),
            ));
        }
        return Ok(());
    }

    // VCF 3 wrote insertions and deletions with a leading D or I, and the codec refuses them by
    // name rather than failing on the bases.
    let first = allele.as_bytes()[0];
    if first == b'D' || first == b'I' {
        return Err(generate_exception(
            line_number,
            "Insertions/Deletions are not supported when reading 3.x VCF's. Please convert your \
             file to VCF4 using VCFTools, available at http://vcftools.sourceforge.net/index.html",
        ));
    }

    if !crate::allele::acceptable_bases(allele.as_bytes(), is_ref) {
        return Err(generate_exception(
            line_number,
            &bad_allele_bases_text(allele),
        ));
    }

    if is_ref && allele == MISSING_VALUE {
        return Err(generate_exception(
            line_number,
            "The reference allele cannot be missing",
        ));
    }

    Ok(())
}

/// `generateExceptionTextForBadAlleleBases`.
fn bad_allele_bases_text(allele: &str) -> String {
    if allele.is_empty() {
        return "empty alleles are not permitted in VCF records".to_string();
    }
    if allele.contains('[') || allele.contains(']') || allele.contains(':') || allele.contains('.')
    {
        return "VCF support for complex rearrangements with breakends has not yet been implemented"
            .to_string();
    }
    format!("unparsable vcf record with allele {allele}")
}

#[cfg(test)]
mod find_byte_tests {
    /// Eight at a time finds what one at a time finds, wherever the needle and the start fall.
    #[test]
    fn find_byte_is_position() {
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        for _ in 0..20_000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let len = (state % 40) as usize;
            let bytes: Vec<u8> = (0..len)
                .map(|i| [b'\t', b'A', 0x89, 0x08, 0x0a, 0xff][((state >> (i % 50)) % 6) as usize])
                .collect();
            for from in 0..=len {
                for needle in [b'\t', b'A', 0x89] {
                    assert_eq!(
                        super::find_byte(&bytes, from, needle),
                        bytes[from..]
                            .iter()
                            .position(|&b| b == needle)
                            .map(|p| p + from),
                        "{bytes:?} {from} {needle}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod canonical_info_tests {
    use super::*;

    /// The checks as they were, one by one over `info_fields`: the fused pass must agree.
    fn reference<'t>(
        text: &'t str,
        types: &InfoTypes,
        version: VcfVersion,
    ) -> Option<Option<&'t str>> {
        if text.is_empty() || text == MISSING_VALUE || text.bytes().any(|b| b == b'\t' || b == b' ')
        {
            return None;
        }
        let percent = matches!(
            TextTransformer::for_version(version),
            TextTransformer::PercentEncoded
        );
        let (mut previous, mut end): (Option<&str>, _) = (None, None);
        for (_, key, value) in info_fields(text) {
            if key.is_empty() || previous.is_some_and(|previous| key <= previous) {
                return None;
            }
            previous = Some(key);
            if key == "END" {
                end = Some(value.unwrap_or(""));
            }
            match value {
                Some(v) if v.is_empty() || (percent && v.contains('%')) => return None,
                Some(v) if v == "0" && types.get(key) == Some(LineType::Flag) => return None,
                None if types.get(key).is_some_and(|t| t != LineType::Flag) => return None,
                _ => {}
            }
        }
        Some(end)
    }

    /// Every text of up to six bytes over the bytes that matter agrees with the reference.
    #[test]
    fn fused_pass_is_the_field_walk() {
        let types = InfoTypes::from_types(
            [
                ("F", LineType::Flag),
                ("I", LineType::Integer),
                ("END", LineType::Integer),
            ]
            .into_iter()
            .map(|(k, t)| (k.to_string(), t))
            .collect(),
        );
        let alphabet = ["F", "I", "END", ";", "=", "%", "\t", " ", "0", ".", "Z"];
        let mut texts = vec![String::new()];
        for _ in 0..5 {
            let longer: Vec<String> = texts
                .iter()
                .flat_map(|t| alphabet.iter().map(move |a| format!("{t}{a}")))
                .collect();
            texts.extend(longer);
            texts.dedup();
        }
        for text in &texts {
            for version in [VcfVersion::Vcf4_2, VcfVersion::Vcf4_3] {
                let declared = info_fields(text).all(|(_, key, _)| types.get(key).is_some());
                for check_keys in [false, true] {
                    assert_eq!(
                        canonical_info(text, &types, version, check_keys)
                            .map(|c| (c.end, c.declared)),
                        reference(text, &types, version).map(|end| (end, declared && check_keys)),
                        "{text:?} {version:?}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod info_types_tests {
    use crate::reader::read_vcf;

    /// `X` is declared twice; the first declaration, `Flag`, is the one that drops `X=0`.
    #[test]
    fn the_first_info_declaration_of_an_id_wins() {
        let file = read_vcf(
            "##fileformat=VCFv4.2\n\
             ##INFO=<ID=X,Number=0,Type=Flag,Description=\"x\">\n\
             ##INFO=<ID=X,Number=1,Type=Integer,Description=\"x\">\n\
             ##contig=<ID=chr1,length=240>\n\
             #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\n\
             chr1\t20\t.\tT\tG\t.\t.\tX=0\n",
        )
        .expect("the file reads");
        assert!(
            file.records[0].attributes.is_empty(),
            "a Flag's X=0 is dropped"
        );
    }
}
