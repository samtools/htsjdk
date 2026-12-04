//! The SAM text record writer.
//!
//! Ported from `htsjdk.samtools.SAMTextWriter.writeAlignment` and
//! `htsjdk.samtools.TextTagCodec.encode`.
//!
//! ## The counterpoint to decision 0008
//!
//! Decision 0008 records the care htsjdk takes choosing an integer tag's binary width: a ladder
//! that writes 200 as an unsigned byte and 300 as a *signed short*, where the obvious rule gets
//! it wrong. `TextTagCodec.encode` throws all of that away:
//!
//! ```java
//! case 'c': case 'C': case 's': case 'S': case 'I':
//!     tagType = 'i';
//! ```
//!
//! Every integer type collapses to `i` in the text form. So a BAM and the SAM it converts to
//! carry the same value and different type letters, and converting SAM back to BAM re-derives
//! the width from the value through the same ladder. The width is therefore **not information**
//! in the file; it is a function of the value, and the text form simply declines to store it.
//!
//! That is worth knowing before anyone tries to "round-trip" a BAM through SAM and compare
//! bytes: it works, but only because the ladder is deterministic.

use std::fmt::Write as _;

use crate::record::BamRecord;
use crate::tag::{Tag, TagValue};

/// `SAMRecord.NO_ALIGNMENT_REFERENCE_NAME`.
pub const NO_ALIGNMENT_REFERENCE_NAME: &str = "*";
/// `SAMRecord.NULL_SEQUENCE_STRING`.
pub const NULL_SEQUENCE_STRING: &str = "*";
/// `SAMRecord.NULL_QUALS_STRING`.
pub const NULL_QUALS_STRING: &str = "*";

const FIELD_SEPARATOR: char = '\t';

/// `SAMUtils.phredToFastq`: Phred plus 33.
pub fn phred_to_fastq(quals: &[u8]) -> String {
    let mut out = String::with_capacity(quals.len());
    push_fastq_qualities(&mut out, quals);
    out
}

/// Each byte of `bytes` as the char of that code, one string copy when they are ASCII.
fn push_chars(out: &mut String, bytes: &[u8]) {
    if bytes.is_ascii() {
        // SAFETY: ASCII is UTF-8.
        out.push_str(unsafe { std::str::from_utf8_unchecked(bytes) });
    } else {
        out.extend(bytes.iter().map(|&b| b as char));
    }
}

/// [`phred_to_fastq`] onto the end of `out`, with no string of its own when every quality is
/// printable.
fn push_fastq_qualities(out: &mut String, quals: &[u8]) {
    if quals.iter().all(|&q| q < 95) {
        // SAFETY: every byte pushed is below 128, so ASCII, so UTF-8.
        unsafe { out.as_mut_vec() }.extend(quals.iter().map(|&q| q + 33));
    } else {
        out.extend(quals.iter().map(|&q| (q + 33) as char));
    }
}

/// [`encode_tag`] onto the end of `out`, with no string of its own for the two kinds most tags are.
fn push_tag(out: &mut String, tag: Tag, value: &TagValue) -> Option<()> {
    let [first, second] = tag.name();
    match value {
        TagValue::Str(text) => {
            out.push(first as char);
            out.push(second as char);
            out.push_str(":Z:");
            out.push_str(text);
        }
        TagValue::Int(v) if (i32::MIN as i64..=u32::MAX as i64).contains(v) => {
            out.push(first as char);
            out.push(second as char);
            out.push_str(":i:");
            write!(out, "{v}").expect("a String takes any text");
        }
        _ => out.push_str(&encode_tag(tag, value)?),
    }
    Some(())
}

/// [`push_tag`] of the value `bytes` hold, as [`crate::tag::Tags::in_block_order`] gives them.
fn push_block_tag(out: &mut String, tag: Tag, ty: u8, bytes: &[u8]) -> Option<()> {
    let [first, second] = tag.name();
    let int = |width: usize| {
        let mut word = [0u8; 4];
        word[..width].copy_from_slice(&bytes[..width]);
        u32::from_le_bytes(word)
    };
    let value = match ty {
        b'Z' => {
            out.push(first as char);
            out.push(second as char);
            out.push_str(":Z:");
            // One char per byte, as `bytesToString` reads it.
            match std::str::from_utf8(bytes) {
                Ok(text) if bytes.is_ascii() => out.push_str(text),
                _ => out.extend(bytes.iter().map(|b| *b as char)),
            }
            return Some(());
        }
        b'c' => i64::from(int(1) as u8 as i8),
        b'C' => i64::from(int(1)),
        b's' => i64::from(int(2) as u16 as i16),
        b'S' => i64::from(int(2)),
        b'i' => i64::from(int(4) as i32),
        b'I' => i64::from(int(4)),
        _ => return push_tag(out, tag, &crate::tag::value_of(ty, bytes)?),
    };
    push_tag(out, tag, &TagValue::Int(value))
}

/// `TextTagCodec.encode`, the text form of one tag.
///
/// Returns `None` for a value htsjdk refuses to write, matching the exception it throws.
pub fn encode_tag(tag: Tag, value: &TagValue) -> Option<String> {
    let name = tag.to_string();
    Some(match value {
        TagValue::Char(c) => format!("{name}:A:{}", *c as char),
        TagValue::Int(v) => {
            // The spec's range is [-2^31, 2^32), which is wider than either a signed or an
            // unsigned 32-bit integer alone.
            if *v < i32::MIN as i64 || *v > u32::MAX as i64 {
                return None;
            }
            format!("{name}:i:{v}")
        }
        // Java renders a float with `Float.toString`, which is not `{}` in Rust for every
        // value; the shared helper keeps the two together.
        TagValue::Float(f) => format!("{name}:f:{}", java_float_to_string(*f)),
        TagValue::Str(s) => format!("{name}:Z:{s}"),
        // No `H` arm: `getTagValueType` answers `'B'` for the `byte[]` an `H` decoded into, so
        // the branch that would write one is unreachable and htsjdk's own comment says it should
        // never happen. Measured: `XX:H:48656C` re-encodes as `XX:B:c,72,101,108`.
        TagValue::ByteArray { values, unsigned } => {
            let letter = if *unsigned { 'C' } else { 'c' };
            let body: String = values
                .iter()
                .map(|v| {
                    // `widenToUnsigned` masks with 0xff before rendering, so an unsigned array
                    // prints 255 where the signed one prints -1 for the same byte.
                    if *unsigned {
                        format!(",{}", *v as u8)
                    } else {
                        format!(",{v}")
                    }
                })
                .collect();
            format!("{name}:B:{letter}{body}")
        }
        TagValue::ShortArray { values, unsigned } => {
            let letter = if *unsigned { 'S' } else { 's' };
            let body: String = values
                .iter()
                .map(|v| {
                    if *unsigned {
                        format!(",{}", *v as u16)
                    } else {
                        format!(",{v}")
                    }
                })
                .collect();
            format!("{name}:B:{letter}{body}")
        }
        TagValue::IntArray { values, unsigned } => {
            let letter = if *unsigned { 'I' } else { 'i' };
            let body: String = values
                .iter()
                .map(|v| {
                    if *unsigned {
                        format!(",{}", *v as u32)
                    } else {
                        format!(",{v}")
                    }
                })
                .collect();
            format!("{name}:B:{letter}{body}")
        }
        TagValue::FloatArray(values) => {
            let body: String = values
                .iter()
                .map(|v| format!(",{}", java_float_to_string(*v)))
                .collect();
            format!("{name}:B:f{body}")
        }
    })
}

/// `Float.toString`, as the pinned Java 17 runtime prints it.
///
/// It differs from Rust's `{}` in layout (Java always shows a decimal point, switches to scientific
/// notation outside `[1e-3, 1e7)` and writes `E7` rather than `e7`) and, for some values, in the
/// digits themselves: Java 17 does not always print the shortest decimal, so `Float.MIN_VALUE` is
/// `1.4E-45` rather than `1.0E-45`. `jmath::to_string` reproduces both (decision 0046).
///
/// Public because a conformance golden that records a float records `Float.toString`'s rendering
/// of it.
pub fn java_float_to_string(f: f32) -> String {
    jmath::to_string::float_to_string(f)
}

/// `SAMRecord.toString()`: the record's SAM line, its reference indices resolved against `names`.
pub fn sam_string(rec: &BamRecord, names: &[String]) -> String {
    let name_of = |index: i32| {
        usize::try_from(index)
            .ok()
            .and_then(|i| names.get(i))
            .map_or(NO_ALIGNMENT_REFERENCE_NAME, |n| n.as_str())
    };
    write_alignment(
        rec,
        name_of(rec.reference_index),
        name_of(rec.mate_reference_index),
    )
    .unwrap_or_default()
}

/// `SAMTextWriter.writeAlignment`, without the trailing newline.
///
/// `reference_name` and `mate_reference_name` are resolved by the caller from the header, since
/// a record carries indices rather than names.
pub fn write_alignment(
    rec: &BamRecord,
    reference_name: &str,
    mate_reference_name: &str,
) -> Option<String> {
    // Bases, qualities, the name and room for the rest, so the line is seldom grown.
    let mut out = String::with_capacity(2 * rec.read_bases.len() + rec.read_name.len() + 192);
    write_alignment_into(rec, reference_name, mate_reference_name, &mut out)?;
    Some(out)
}

/// [`write_alignment`] appended onto `out`, with no string of its own per record or per field.
///
/// On `None` (a tag htsjdk refuses to write) `out` holds part of the line; the caller discards it,
/// as [`crate::sam_file::write_sam`] does with the whole text.
pub fn write_alignment_into(
    rec: &BamRecord,
    reference_name: &str,
    mate_reference_name: &str,
    out: &mut String,
) -> Option<()> {
    // The text a SAM line had where the record holds none: 5.0.0 writes it back as read.
    let text = rec.sam_text.as_deref();
    let reference_name = match text.and_then(|t| t.reference_name.as_deref()) {
        Some(name) if rec.reference_index < 0 => name,
        _ => reference_name,
    };
    let mate_reference_name = match text.and_then(|t| t.mate_reference_name.as_deref()) {
        Some(name) if rec.mate_reference_index < 0 => name,
        _ => mate_reference_name,
    };
    out.push_str(&rec.read_name);
    out.push(FIELD_SEPARATOR);
    write!(out, "{}", rec.flags).expect("a String takes any text");
    out.push(FIELD_SEPARATOR);
    out.push_str(reference_name);
    out.push(FIELD_SEPARATOR);
    write!(out, "{}", rec.alignment_start).expect("a String takes any text");
    out.push(FIELD_SEPARATOR);
    write!(out, "{}", rec.mapping_quality).expect("a String takes any text");
    out.push(FIELD_SEPARATOR);
    match text.and_then(|t| t.cigar.as_deref()) {
        Some(cigar) if rec.cigar.elements.is_empty() => out.push_str(cigar),
        // `Cigar::to_text`, without its string.
        _ => {
            if rec.cigar.elements.is_empty() {
                out.push('*');
            }
            for e in &rec.cigar.elements {
                write!(out, "{}{}", e.length, e.op.to_char() as char)
                    .expect("a String takes any text");
            }
        }
    }
    out.push(FIELD_SEPARATOR);
    // htsjdk compares the two names by *reference identity*, with a comment noting the strings
    // are interned. Comparing by value gives the same answer for any record whose names came
    // from one header, which is every record read from a file.
    if reference_name == mate_reference_name && reference_name != NO_ALIGNMENT_REFERENCE_NAME {
        out.push('=');
    } else {
        out.push_str(mate_reference_name);
    }
    out.push(FIELD_SEPARATOR);
    write!(out, "{}", rec.mate_alignment_start).expect("a String takes any text");
    out.push(FIELD_SEPARATOR);
    write!(out, "{}", rec.inferred_insert_size).expect("a String takes any text");
    out.push(FIELD_SEPARATOR);
    if rec.read_bases.is_empty() {
        out.push_str(NULL_SEQUENCE_STRING);
    } else {
        push_chars(out, &rec.read_bases);
    }
    out.push(FIELD_SEPARATOR);
    if rec.base_qualities.is_empty() {
        out.push_str(NULL_QUALS_STRING);
    } else {
        push_fastq_qualities(out, &rec.base_qualities);
    }
    // Straight from the block where it can say the list's order: the list is a String per Z tag.
    match rec.tags.in_block_order() {
        Some(tags) => {
            for (tag, ty, bytes) in tags {
                out.push(FIELD_SEPARATOR);
                push_block_tag(out, tag, ty, bytes)?;
            }
        }
        None => {
            for (tag, value) in rec.tags.decoded().iter() {
                out.push(FIELD_SEPARATOR);
                push_tag(out, *tag, value)?;
            }
        }
    }
    Some(())
}

/// Decodes bases the way a SAM reader must, which is **not** what a BAM decoder produces.
///
/// SAM text carries the bases verbatim, so lower case survives. A BAM cannot represent it: its
/// nibble encoding decodes to upper case only (decision 0008). Any code that folds case is
/// therefore reachable through this path and unreachable through the binary one.
pub fn sam_text_preserves_case(bases: &str) -> Vec<u8> {
    bases.bytes().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cigar::{Cigar, CigarElement, Op};

    fn rec() -> BamRecord {
        BamRecord {
            read_name: "read1".into(),
            flags: 99,
            reference_index: 0,
            alignment_start: 100,
            mapping_quality: 60,
            cigar: Cigar::new(vec![CigarElement {
                length: 4,
                op: Op::M,
            }]),
            mate_reference_index: 0,
            mate_alignment_start: 300,
            inferred_insert_size: 250,
            read_bases: b"ACGT".to_vec(),
            base_qualities: vec![30, 31, 32, 33],
            tags: Default::default(),
            sam_text: None,
        }
    }

    fn t(name: &str) -> Tag {
        Tag::new(name.as_bytes().try_into().unwrap())
    }

    /// Tags written from the block read are the tags written from its list, for every type, and
    /// a block whose order only the list knows is written from the list.
    #[test]
    fn tags_from_the_block_are_tags_from_the_list() {
        let mut sorted = Vec::new();
        let push = |block: &mut Vec<u8>, name: &[u8; 2], ty: u8, value: &[u8]| {
            block.extend_from_slice(name);
            block.push(ty);
            block.extend_from_slice(value);
        };
        push(&mut sorted, b"XA", b'A', b"q");
        push(&mut sorted, b"XB", b'B', &[b'c', 2, 0, 0, 0, 0xFF, 7]);
        push(&mut sorted, b"MC", b'Z', b"150M\0");
        push(&mut sorted, b"XD", b'Z', b"caf\xe9\0");
        push(&mut sorted, b"XF", b'f', &1.5f32.to_le_bytes());
        push(
            &mut sorted,
            b"XG",
            b'B',
            &[b'f', 1, 0, 0, 0, 0, 0, 0xC0, 0x3F],
        );
        push(&mut sorted, b"NM", b'i', &6i32.to_le_bytes());
        push(&mut sorted, b"XN", b'c', &[0xFE]);
        push(&mut sorted, b"AS", b's', &(-300i16).to_le_bytes());
        push(&mut sorted, b"XS", b'I', &u32::MAX.to_le_bytes());
        let mut unsorted = sorted.clone();
        push(&mut unsorted, b"MC", b'Z', b"1M\0");
        for block in [&sorted, &unsorted] {
            let mut lazy = rec();
            lazy.tags = crate::tag::Tags::read_lazily(block, b"prefix").unwrap();
            assert_eq!(lazy.tags.in_block_order().is_some(), block == &sorted);
            let mut listed = rec();
            listed.tags = crate::tag::Tags::read(block).unwrap();
            assert!(listed.tags.in_block_order().is_none());
            assert_eq!(
                write_alignment(&lazy, "chr1", "chr1"),
                write_alignment(&listed, "chr1", "chr1")
            );
        }
    }

    #[test]
    fn the_eleven_mandatory_fields_are_tab_separated() {
        let line = write_alignment(&rec(), "chr1", "chr1").unwrap();
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 11);
        assert_eq!(f[0], "read1");
        assert_eq!(f[1], "99");
        assert_eq!(f[2], "chr1");
        assert_eq!(f[3], "100");
        assert_eq!(f[4], "60");
        assert_eq!(f[5], "4M");
        assert_eq!(f[6], "=", "a mate on the same reference is written as =");
        assert_eq!(f[9], "ACGT");
        assert_eq!(f[10], "?@AB", "Phred 30..33 at offset 33");
    }

    #[test]
    fn a_mate_on_another_reference_is_named_in_full() {
        assert_eq!(
            write_alignment(&rec(), "chr1", "chr2")
                .unwrap()
                .split('\t')
                .nth(6),
            Some("chr2")
        );
    }

    /// The `=` shorthand is suppressed when there is no reference at all, so an unplaced pair
    /// writes `*` twice rather than `*` and `=`.
    #[test]
    fn two_absent_references_are_not_abbreviated() {
        let line = write_alignment(&rec(), "*", "*").unwrap();
        assert_eq!(line.split('\t').nth(6), Some("*"));
    }

    #[test]
    fn absent_bases_and_qualities_are_stars() {
        let mut r = rec();
        r.read_bases = Vec::new();
        r.base_qualities = Vec::new();
        let line = write_alignment(&r, "chr1", "chr1").unwrap();
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!((f[9], f[10]), ("*", "*"));
    }

    /// The counterpoint to decision 0008: every integer width collapses to `i` in text.
    #[test]
    fn every_integer_tag_type_collapses_to_i() {
        for v in [-1i64, 0, 100, 200, 300, 40_000, 70_000, 3_000_000_000] {
            let mut r = rec();
            r.tags.insert(t("XI"), TagValue::Int(v));
            let line = write_alignment(&r, "chr1", "chr1").unwrap();
            assert!(
                line.ends_with(&format!("XI:i:{v}")),
                "value {v} must be written as :i:, got {line}"
            );
        }
    }

    /// The binary form would have chosen four different type letters for those same values.
    #[test]
    fn the_binary_form_would_have_distinguished_them() {
        use crate::tag::integer_type;
        let letters: Vec<char> = [200i64, 300, 40_000, 70_000]
            .iter()
            .map(|v| integer_type(*v).unwrap() as char)
            .collect();
        assert_eq!(letters, vec!['C', 's', 'S', 'i']);
    }

    #[test]
    fn an_integer_outside_the_spec_range_is_refused() {
        let mut r = rec();
        r.tags.insert(t("XI"), TagValue::Int(u32::MAX as i64 + 1));
        assert_eq!(write_alignment(&r, "chr1", "chr1"), None);
    }

    #[test]
    fn arrays_keep_their_element_type_letter() {
        let mut r = rec();
        r.tags.insert(
            t("XB"),
            TagValue::IntArray {
                values: vec![1, 2, 3],
                unsigned: false,
            },
        );
        assert!(write_alignment(&r, "chr1", "chr1")
            .unwrap()
            .ends_with("XB:B:i,1,2,3"));
    }

    /// An unsigned array is widened before rendering, so the same stored byte prints 255 in one
    /// form and -1 in the other.
    #[test]
    fn unsigned_arrays_are_widened_before_rendering() {
        let mk = |unsigned| {
            let mut r = rec();
            r.tags.insert(
                t("XB"),
                TagValue::ByteArray {
                    values: vec![-1, 0, 1],
                    unsigned,
                },
            );
            write_alignment(&r, "chr1", "chr1").unwrap()
        };
        assert!(mk(false).ends_with("XB:B:c,-1,0,1"));
        assert!(mk(true).ends_with("XB:B:C,255,0,1"));
    }

    /// `Float.toString` always shows a decimal point and uses `E` for the exponent.
    #[test]
    fn floats_are_rendered_the_java_way() {
        assert_eq!(java_float_to_string(1.0), "1.0");
        assert_eq!(java_float_to_string(-0.5), "-0.5");
        assert_eq!(java_float_to_string(f32::NAN), "NaN");
        assert_eq!(java_float_to_string(f32::INFINITY), "Infinity");
        assert_eq!(java_float_to_string(f32::NEG_INFINITY), "-Infinity");
        assert!(java_float_to_string(1e10).contains('E'));
        assert!(!java_float_to_string(1e10).contains('e'));
    }

    #[test]
    fn tags_are_written_in_the_same_order_as_the_binary_form() {
        let mut r = rec();
        for name in ["ZA", "AZ", "NM"] {
            r.tags.insert(t(name), TagValue::Int(1));
        }
        let line = write_alignment(&r, "chr1", "chr1").unwrap();
        let tags: Vec<&str> = line.split('\t').skip(11).collect();
        assert_eq!(tags, vec!["ZA:i:1", "NM:i:1", "AZ:i:1"]);
    }

    /// SAM text carries bases verbatim, so lower case survives here and cannot survive a BAM.
    #[test]
    fn sam_text_is_where_lower_case_bases_are_reachable() {
        assert_eq!(sam_text_preserves_case("acgt"), b"acgt");
        assert_eq!(
            crate::bases::compressed_bases_to_bytes(
                4,
                &crate::bases::bytes_to_compressed_bases(b"acgt").unwrap(),
                0
            ),
            b"ACGT",
            "the binary form uppercases, so the two paths genuinely differ"
        );
    }
}
