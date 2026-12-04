//! IUPAC base comparison.
//!
//! Ported from `htsjdk.samtools.util.SequenceUtil.basesEqual`, `isNoCall` and the static `bases`
//! table at htsjdk 4.2.0.
//!
//! The table maps each byte to a 4-bit mask of the nucleotides it stands for, and `basesEqual`
//! compares the **masks**, not the bytes. Three consequences, none of them obvious from the name:
//!
//!  1. Comparison is **case-insensitive**, because the static block copies every entry from `A`
//!     to `Z` into its lowercase counterpart. `a` equals `A`.
//!  2. `.` is given the same mask as `N`, so `.` equals `N` and equals `n`.
//!  3. Every byte *not* in the table keeps mask 0, and 0 equals 0. So two bytes that are not
//!     bases at all - `*` against `#`, say - compare **equal**, while either against a real base
//!     compares unequal. A reimplementation that compared uppercased bytes would agree on every
//!     valid input and disagree here.
//!
//! It is set equality and not set overlap: `M` is `A|C` and `A` is `A`, and those masks differ,
//! so `basesEqual(A, M)` is false. `basesEqualAmbiguous` is the overlap test, and Picard's
//! alignment metrics do not use it.

const A_MASK: u8 = 1;
const C_MASK: u8 = 2;
const G_MASK: u8 = 4;
const T_MASK: u8 = 8;

/// `SequenceUtil.BASES_ARRAY_LENGTH`.
const BASES_ARRAY_LENGTH: usize = 127;

/// The static `bases` table, built exactly as htsjdk's static block builds it.
const fn bases_table() -> [u8; BASES_ARRAY_LENGTH] {
    let mut t = [0u8; BASES_ARRAY_LENGTH];
    t[b'A' as usize] = A_MASK;
    t[b'C' as usize] = C_MASK;
    t[b'G' as usize] = G_MASK;
    t[b'T' as usize] = T_MASK;
    t[b'M' as usize] = A_MASK | C_MASK;
    t[b'R' as usize] = A_MASK | G_MASK;
    t[b'W' as usize] = A_MASK | T_MASK;
    t[b'S' as usize] = C_MASK | G_MASK;
    t[b'Y' as usize] = C_MASK | T_MASK;
    t[b'K' as usize] = G_MASK | T_MASK;
    t[b'V' as usize] = A_MASK | C_MASK | G_MASK;
    t[b'H' as usize] = A_MASK | C_MASK | T_MASK;
    t[b'D' as usize] = A_MASK | G_MASK | T_MASK;
    t[b'B' as usize] = C_MASK | G_MASK | T_MASK;
    t[b'N' as usize] = A_MASK | C_MASK | G_MASK | T_MASK;
    // The lowercase copy runs over the whole A..Z range, so it also copies the zeros of the
    // letters that are not IUPAC codes. Then '.' is set, *after* the loop, so it has no
    // lowercase twin - which does not matter, since '.' has no case.
    let mut i = b'A';
    while i <= b'Z' {
        t[(i + 32) as usize] = t[i as usize];
        i += 1;
    }
    t[b'.' as usize] = A_MASK | C_MASK | G_MASK | T_MASK;
    t
}

// Built at compile time: a lazy table is a check of its initialisation on every comparison.
static BASES: [u8; BASES_ARRAY_LENGTH] = bases_table();

/// `SequenceUtil.basesEqual(lhs, rhs)`.
///
/// The bounds check is htsjdk's: a byte outside the table's range is **unequal to everything**,
/// including to another out-of-range byte. That is the one case where two unknown bytes do not
/// compare equal, and it turns on the table's length rather than on anything about bases.
#[inline]
pub fn bases_equal(lhs: u8, rhs: u8) -> bool {
    if lhs as usize >= BASES_ARRAY_LENGTH || rhs as usize >= BASES_ARRAY_LENGTH {
        return false;
    }
    BASES[lhs as usize] == BASES[rhs as usize]
}

/// `SequenceUtil.isNoCall(base)`.
///
/// Note this is a plain byte test and not a table lookup, so it is *not* the same predicate as
/// "has the N mask". `.` and `N` and `n` are no-calls; `B`, whose mask is also ambiguous, is not.
pub fn is_no_call(base: u8) -> bool {
    base == b'N' || base == b'n' || base == b'.'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_ignores_case() {
        assert!(bases_equal(b'a', b'A'));
        assert!(bases_equal(b'g', b'G'));
        assert!(!bases_equal(b'a', b'g'));
    }

    #[test]
    fn dot_is_the_same_as_n() {
        assert!(bases_equal(b'.', b'N'));
        assert!(bases_equal(b'.', b'n'));
        assert!(!bases_equal(b'.', b'A'));
    }

    /// A read with one mismatch sums that base's quality and nothing else.
    #[test]
    fn only_the_mismatched_qualities_are_summed() {
        use crate::alignment_block::alignment_blocks;
        use crate::cigar::{Cigar, CigarElement, Op};
        let cigar = Cigar::new(vec![CigarElement {
            length: 5,
            op: Op::M,
        }]);
        let blocks = alignment_blocks(&cigar, 1);
        let read = b"ACGTA";
        let qualities = [10u8, 20, 30, 40, 50];
        let reference = b"ACCTA";
        assert_eq!(
            sum_qualities_of_mismatches(read, &qualities, &blocks, 1, reference, 0, false, false),
            Ok(30)
        );
        // The same read against itself sums nothing.
        assert_eq!(
            sum_qualities_of_mismatches(read, &qualities, &blocks, 1, read, 0, false, false),
            Ok(0)
        );
    }

    /// An insertion is not compared and a deletion steps the reference on, exactly as the
    /// mismatch count does, because both walk alignment blocks.
    #[test]
    fn the_walk_is_over_alignment_blocks() {
        use crate::alignment_block::alignment_blocks;
        use crate::cigar::{Cigar, CigarElement, Op};
        let cigar = Cigar::new(vec![
            CigarElement {
                length: 2,
                op: Op::M,
            },
            CigarElement {
                length: 2,
                op: Op::I,
            },
            CigarElement {
                length: 2,
                op: Op::M,
            },
        ]);
        let blocks = alignment_blocks(&cigar, 1);
        let read = b"ACTTGT";
        let qualities = [10u8, 11, 99, 99, 12, 13];
        // The inserted bases carry a quality of 99 and never meet the reference, so only the four
        // aligned bases are compared: here the last one mismatches and only its 13 is summed.
        let reference = b"ACGA";
        assert_eq!(
            sum_qualities_of_mismatches(read, &qualities, &blocks, 1, reference, 0, false, false),
            Ok(13)
        );
        // And against a reference the aligned bases all match, nothing is summed at all.
        assert_eq!(
            sum_qualities_of_mismatches(read, &qualities, &blocks, 1, b"ACGT", 0, false, false),
            Ok(0)
        );
    }

    /// A bisulfite read's C -> T on the forward strand is not a mismatch, so its quality is not
    /// summed.
    #[test]
    fn bisulfite_conversion_is_not_a_mismatch() {
        use crate::alignment_block::alignment_blocks;
        use crate::cigar::{Cigar, CigarElement, Op};
        let cigar = Cigar::new(vec![CigarElement {
            length: 2,
            op: Op::M,
        }]);
        let blocks = alignment_blocks(&cigar, 1);
        let read = b"TA";
        let qualities = [40u8, 40];
        let reference = b"CA";
        assert_eq!(
            sum_qualities_of_mismatches(read, &qualities, &blocks, 1, reference, 0, false, false),
            Ok(40)
        );
        assert_eq!(
            sum_qualities_of_mismatches(read, &qualities, &blocks, 1, reference, 0, false, true),
            Ok(0)
        );
    }

    /// The guard `countMismatches` does not have: an offset at or after the alignment start.
    #[test]
    fn an_offset_at_the_alignment_start_is_refused() {
        use crate::alignment_block::alignment_blocks;
        use crate::cigar::{Cigar, CigarElement, Op};
        let cigar = Cigar::new(vec![CigarElement {
            length: 2,
            op: Op::M,
        }]);
        let blocks = alignment_blocks(&cigar, 5);
        let error = sum_qualities_of_mismatches(b"AC", &[1, 1], &blocks, 5, b"AC", 5, false, false)
            .expect_err("the guard");
        assert_eq!(error.class(), "java.lang.IllegalArgumentException");
        assert_eq!(
            error.message(),
            "read.getAlignmentStart(5) <= referenceOffset(5)"
        );
    }

    /// `calculateSamNmTag` counts the indels the mismatch count skips.
    #[test]
    fn the_sam_nm_tag_adds_every_inserted_and_deleted_base() {
        use crate::alignment_block::alignment_blocks;
        use crate::cigar::{Cigar, CigarElement, Op};
        let cigar = Cigar::new(vec![
            CigarElement {
                length: 2,
                op: Op::M,
            },
            CigarElement {
                length: 2,
                op: Op::I,
            },
            CigarElement {
                length: 2,
                op: Op::M,
            },
            CigarElement {
                length: 2,
                op: Op::D,
            },
            CigarElement {
                length: 2,
                op: Op::M,
            },
        ]);
        let blocks = alignment_blocks(&cigar, 1);
        let read = b"ACTTGTGT";
        //           ^^    ^^  ^^  against the reference below
        let reference = b"ACGTNNGT";
        // Two mismatches at the N positions are skipped by the deletion, so what is left is the
        // block comparison plus 2 inserted and 2 deleted bases.
        let mismatches = count_mismatches(read, &blocks, reference, 0, false, false);
        assert_eq!(
            calculate_sam_nm_tag(read, &blocks, &cigar, reference, 0, false, false),
            mismatches + 4
        );
    }

    /// The mask test is equality, not overlap, so an ambiguity code does not match the bases it
    /// stands for.
    #[test]
    fn an_ambiguity_code_does_not_match_its_members() {
        assert!(!bases_equal(b'M', b'A'), "M is A|C, which is not A");
        assert!(!bases_equal(b'N', b'A'));
        assert!(bases_equal(b'M', b'm'));
    }

    /// Two bytes that are not bases share mask 0 and therefore compare equal. This is the case a
    /// byte-comparing reimplementation gets wrong in the direction of being *more* correct.
    #[test]
    fn two_non_bases_compare_equal_to_each_other() {
        assert!(bases_equal(b'*', b'#'));
        assert!(bases_equal(b'Z', b'Q'), "neither letter is an IUPAC code");
        assert!(!bases_equal(b'*', b'A'));
    }

    /// ...unless one of them is outside the table, where the bounds check rejects first.
    #[test]
    fn a_byte_past_the_table_is_equal_to_nothing() {
        assert!(!bases_equal(200, 200), "the same byte, still unequal");
        assert!(!bases_equal(200, b'A'));
        assert!(bases_equal(126, 125), "both inside the table, both mask 0");
    }

    /// `isNoCall` is a byte test, not a mask test, so it disagrees with the table.
    #[test]
    fn is_no_call_is_not_the_ambiguity_mask() {
        assert!(is_no_call(b'N') && is_no_call(b'n') && is_no_call(b'.'));
        assert!(!is_no_call(b'B'), "ambiguous, but not a no-call");
        assert!(
            bases_equal(b'.', b'N') && is_no_call(b'.') && is_no_call(b'N'),
            "here the two predicates happen to agree"
        );
    }
}

/// `SequenceUtil.isBisulfiteConverted(read, reference, negativeStrand)`.
///
/// On the positive strand a reference `C` read as `T` is a conversion, not a mismatch; on the
/// negative strand a reference `G` read as `A` is. Both tests go through [`bases_equal`], so
/// they fold case and accept `.` for `N` along with everything else that predicate accepts.
pub fn is_bisulfite_converted(read: u8, reference: u8, negative_strand: bool) -> bool {
    if negative_strand {
        bases_equal(reference, b'G') && bases_equal(read, b'A')
    } else {
        bases_equal(reference, b'C') && bases_equal(read, b'T')
    }
}

/// `SequenceUtil.bisulfiteBasesEqual(negativeStrand, read, reference)`.
pub fn bisulfite_bases_equal(negative_strand: bool, read: u8, reference: u8) -> bool {
    bases_equal(read, reference) || is_bisulfite_converted(read, reference, negative_strand)
}

/// `SequenceUtil.countMismatches(read, referenceBases, referenceOffset, bisulfiteSequence, matchAmbiguousRef)`,
/// restricted to `matchAmbiguousRef = false`, which is what every Picard caller passes.
///
/// Three things decide the answer and none is about arithmetic:
///
///   * the walk is over **alignment blocks**, so inserted and clipped read bases are not compared
///     at all and deleted reference bases are stepped over;
///   * the comparison is [`bases_equal`], so `N` in the read against `N` in the reference is a
///     **match**, and any byte outside the IUPAC table matches any other such byte;
///   * `referenceOffset` is subtracted from the reference block start, so the caller can pass a
///     slice of the contig rather than the whole thing. Picard's GC-bias collector passes 0 and
///     the whole contig.
///
/// htsjdk wraps the whole loop in `try { } catch (Exception e)` and rethrows as `SAMException`,
/// which turns an out-of-range reference into an error rather than a silent wrong answer. Here
/// that is the slice index panicking, which has the same effect and the same cause.
#[inline]
pub fn count_mismatches(
    read_bases: &[u8],
    blocks: &[crate::alignment_block::AlignmentBlock],
    reference_bases: &[u8],
    reference_offset: i32,
    negative_strand: bool,
    bisulfite_sequence: bool,
) -> i32 {
    let mut mismatches = 0;
    for block in blocks {
        let read_block_start = (block.read_start - 1) as usize;
        let reference_block_start = (block.reference_start - 1 - reference_offset) as usize;
        for i in 0..block.length as usize {
            let read = read_bases[read_block_start + i];
            let reference = reference_bases[reference_block_start + i];
            let matches = if bisulfite_sequence {
                bisulfite_bases_equal(negative_strand, read, reference)
            } else {
                bases_equal(read, reference)
            };
            if !matches {
                mismatches += 1;
            }
        }
    }
    mismatches
}

/// `SequenceUtil.sumQualitiesOfMismatches(read, ref, referenceOffset, bisulfiteSequence)`.
///
/// The same walk as [`count_mismatches`], summing the read's base qualities at the mismatched
/// positions instead of counting them. Two things make it a different function rather than a
/// parameter of that one:
///
///   * it reads `getBaseQualities()`, so a read with no qualities has nothing to sum and the
///     caller is expected not to ask (`AbstractAlignmentMerger.fixUq` checks `NULL_QUALS` first);
///   * and it has a guard `count_mismatches` does not, refusing a reference offset at or after the
///     alignment start, which is [`QualitySumError::AlignmentStartBeforeOffset`].
///
/// The qualities are summed as `int`, so nothing saturates before 2^31.
// The Java takes a SAMRecord and reads five things off it; this takes the five.
#[allow(clippy::too_many_arguments)]
pub fn sum_qualities_of_mismatches(
    read_bases: &[u8],
    base_qualities: &[u8],
    blocks: &[crate::alignment_block::AlignmentBlock],
    alignment_start: i32,
    reference_bases: &[u8],
    reference_offset: i32,
    negative_strand: bool,
    bisulfite_sequence: bool,
) -> Result<i32, QualitySumError> {
    if alignment_start <= reference_offset {
        return Err(QualitySumError::AlignmentStartBeforeOffset {
            alignment_start,
            reference_offset,
        });
    }
    let mut qualities: i32 = 0;
    for block in blocks {
        let read_block_start = (block.read_start - 1) as usize;
        let reference_block_start = (block.reference_start - 1 - reference_offset) as usize;
        for i in 0..block.length as usize {
            let read = read_bases[read_block_start + i];
            let reference = reference_bases[reference_block_start + i];
            let matches = if bisulfite_sequence {
                bisulfite_bases_equal(negative_strand, read, reference)
            } else {
                bases_equal(read, reference)
            };
            if !matches {
                qualities += i32::from(base_qualities[read_block_start + i]);
            }
        }
    }
    Ok(qualities)
}

/// The one refusal [`sum_qualities_of_mismatches`] raises, which htsjdk throws as an
/// `IllegalArgumentException`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualitySumError {
    AlignmentStartBeforeOffset {
        alignment_start: i32,
        reference_offset: i32,
    },
}

impl QualitySumError {
    pub fn class(&self) -> &'static str {
        "java.lang.IllegalArgumentException"
    }

    pub fn message(&self) -> String {
        match self {
            QualitySumError::AlignmentStartBeforeOffset {
                alignment_start,
                reference_offset,
            } => format!(
                "read.getAlignmentStart({alignment_start}) <= referenceOffset({reference_offset})"
            ),
        }
    }
}

/// `SequenceUtil.calculateSamNmTag(read, ref, referenceOffset, bisulfiteSequence)`: the mismatches
/// plus every inserted and deleted base.
///
/// It is NOT [`crate::md_nm::calculate_md_and_nm`]'s `NM`. That one walks the cigar itself and
/// treats a read base of `0` as a match; this one goes through [`count_mismatches`], which does
/// not, and it is the one `fixNmMdAndUq` reaches for a bisulfite read.
// Likewise: the record's bases, its blocks and its cigar are three parameters here.
#[allow(clippy::too_many_arguments)]
pub fn calculate_sam_nm_tag(
    read_bases: &[u8],
    blocks: &[crate::alignment_block::AlignmentBlock],
    cigar: &crate::cigar::Cigar,
    reference_bases: &[u8],
    reference_offset: i32,
    negative_strand: bool,
    bisulfite_sequence: bool,
) -> i32 {
    count_mismatches(
        read_bases,
        blocks,
        reference_bases,
        reference_offset,
        negative_strand,
        bisulfite_sequence,
    ) + count_inserted_bases(cigar)
        + count_deleted_bases(cigar)
}

/// `SequenceUtil.countInsertedBases(cigar)`: the summed length of `I` elements.
pub fn count_inserted_bases(cigar: &crate::cigar::Cigar) -> i32 {
    cigar
        .elements
        .iter()
        .filter(|e| e.op == crate::cigar::Op::I)
        .map(|e| e.length as i32)
        .sum()
}

/// `SequenceUtil.countDeletedBases(cigar)`: the summed length of `D` elements.
///
/// `N` is **not** counted. A spliced read's skipped reference is not a deletion here, which
/// matters for RNA-seq alignments where `N` runs are long and common.
pub fn count_deleted_bases(cigar: &crate::cigar::Cigar) -> i32 {
    cigar
        .elements
        .iter()
        .filter(|e| e.op == crate::cigar::Op::D)
        .map(|e| e.length as i32)
        .sum()
}

/// `SequenceUtil.complement(b)`: the Watson-Crick complement of a single base byte.
///
/// Only the eight `acgt`/`ACGT` bytes are mapped; **every other byte is returned unchanged**,
/// including `N`, the IUPAC ambiguity codes, and any non-base byte. Case is preserved (a lowercase
/// base complements to a lowercase base), which matters because htsjdk does not uppercase read
/// bases and a reverse-complemented soft-masked base must stay soft-masked.
pub const fn complement(b: u8) -> u8 {
    match b {
        b'a' => b't',
        b'c' => b'g',
        b'g' => b'c',
        b't' => b'a',
        b'A' => b'T',
        b'C' => b'G',
        b'G' => b'C',
        b'T' => b'A',
        other => other,
    }
}

/// `SequenceUtil.reverse(array, offset, len)`: reverse a window of `len` bytes starting at `offset`,
/// in place.
///
/// A zero-length window is a no-op, matching the Java loop that never executes.
pub fn reverse(array: &mut [u8], offset: usize, len: usize) {
    if len == 0 {
        return;
    }
    let (mut i, mut j) = (offset, offset + len - 1);
    while i < j {
        array.swap(i, j);
        i += 1;
        j -= 1;
    }
    // The Java `if (len % 2 == 1) array[i] = array[i];` is a deliberate no-op on the middle byte.
}

/// `SequenceUtil.reverseComplement(bases, offset, len)`: reverse and complement a window in place.
///
/// On an odd-length window the middle byte is complemented in place, which a reverse-then-complement
/// written as two passes would also do but which is easy to drop when fusing them into one pass.
pub fn reverse_complement_range(bases: &mut [u8], offset: usize, len: usize) {
    // [`complement`] of every byte, looked up rather than matched so the loop vectorises.
    const COMPLEMENT: [u8; 256] = {
        let mut table = [0u8; 256];
        let mut b = 0;
        while b < 256 {
            table[b] = complement(b as u8);
            b += 1;
        }
        table
    };
    if len == 0 {
        return;
    }
    let window = &mut bases[offset..offset + len];
    window.reverse();
    for b in window {
        *b = COMPLEMENT[*b as usize];
    }
}

/// `SequenceUtil.reverseComplement(bases)`: reverse-complement the whole slice in place.
pub fn reverse_complement(bases: &mut [u8]) {
    let len = bases.len();
    reverse_complement_range(bases, 0, len);
}

/// `SequenceUtil.reverseQualities(quals)`: reverse the whole slice in place, without complementing.
pub fn reverse_qualities(quals: &mut [u8]) {
    let len = quals.len();
    reverse(quals, 0, len);
}

#[cfg(test)]
mod complement_tests {
    use super::*;

    #[test]
    fn complement_maps_only_acgt_and_preserves_case() {
        assert_eq!(complement(b'A'), b'T');
        assert_eq!(complement(b'T'), b'A');
        assert_eq!(complement(b'C'), b'G');
        assert_eq!(complement(b'G'), b'C');
        assert_eq!(complement(b'a'), b't');
        assert_eq!(complement(b'g'), b'c');
        // Everything else is unchanged: N, IUPAC codes, and non-bases.
        assert_eq!(complement(b'N'), b'N');
        assert_eq!(complement(b'n'), b'n');
        assert_eq!(complement(b'R'), b'R');
        assert_eq!(complement(b'.'), b'.');
        assert_eq!(complement(0), 0);
    }

    #[test]
    fn reverse_complement_of_a_known_sequence() {
        // revcomp(ACGTN) = NACGT (reverse gives NTGCA, complement gives NACGT).
        let mut b = b"ACGTN".to_vec();
        reverse_complement(&mut b);
        assert_eq!(&b, b"NACGT");
    }

    /// A mixed-case sequence with an `N` and a non-base, verified against
    /// `htsjdk.samtools.util.SequenceUtil.reverseComplement` at 4.2.0.
    #[test]
    fn reverse_complement_matches_htsjdk_on_mixed_case() {
        let mut b = b"aAcCgGtTnN.".to_vec();
        reverse_complement(&mut b);
        assert_eq!(&b, b".NnAaCcGgTt");
    }

    #[test]
    fn odd_length_complements_the_middle_base() {
        // A three-base palindromic-length window: the centre must be complemented, not left as is.
        let mut b = b"GAT".to_vec();
        reverse_complement(&mut b);
        // reverse(GAT)=TAG, complement=ATC.
        assert_eq!(&b, b"ATC");
        // The middle 'A' became 'T' rather than staying 'A'.
        assert_eq!(b[1], b'T');
    }

    #[test]
    fn reverse_leaves_the_middle_element_in_place() {
        let mut q = vec![1u8, 2, 3, 4, 5];
        reverse(&mut q, 0, 5);
        assert_eq!(q, vec![5, 4, 3, 2, 1]);
    }

    #[test]
    fn a_windowed_reverse_complement_touches_only_the_window() {
        // Reverse-complement the middle four bases, leaving the flanks untouched.
        let mut b = b"xxACGTxx".to_vec();
        reverse_complement_range(&mut b, 2, 4);
        assert_eq!(&b, b"xxACGTxx"); // ACGT is its own reverse complement
        let mut b2 = b"xxAACCxx".to_vec();
        reverse_complement_range(&mut b2, 2, 4);
        // revcomp(AACC)=GGTT, flanks unchanged.
        assert_eq!(&b2, b"xxGGTTxx");
    }

    #[test]
    fn an_empty_slice_is_a_no_op() {
        let mut b: Vec<u8> = Vec::new();
        reverse_complement(&mut b);
        reverse_qualities(&mut b);
        assert!(b.is_empty());
    }
}

#[cfg(test)]
mod counter_tests {
    use super::*;
    use crate::alignment_block::alignment_blocks;
    use crate::cigar::{Cigar, CigarElement, Op};

    fn cigar(spec: &[(u32, Op)]) -> Cigar {
        Cigar::new(
            spec.iter()
                .map(|&(length, op)| CigarElement { length, op })
                .collect(),
        )
    }

    #[test]
    fn mismatches_are_counted_only_inside_alignment_blocks() {
        let c = cigar(&[(4, Op::M), (2, Op::I), (4, Op::M)]);
        let blocks = alignment_blocks(&c, 1);
        // Read bases 4..6 are the insertion and are never compared, however wrong they look.
        let read = b"AAAAGGAAAA";
        let reference = b"AAAAAAAA";
        assert_eq!(
            count_mismatches(read, &blocks, reference, 0, false, false),
            0,
            "the inserted G's are not compared to anything"
        );
    }

    /// A deletion steps the reference forward without consuming read bases.
    #[test]
    fn a_deletion_steps_the_reference() {
        let c = cigar(&[(4, Op::M), (3, Op::D), (4, Op::M)]);
        let blocks = alignment_blocks(&c, 1);
        let read = b"AAAAAAAA";
        let reference = b"AAAAGGGAAAA";
        assert_eq!(
            count_mismatches(read, &blocks, reference, 0, false, false),
            0
        );
    }

    /// `N` against `N` is a match, because the comparison is mask equality.
    #[test]
    fn n_matches_n() {
        let c = cigar(&[(4, Op::M)]);
        let blocks = alignment_blocks(&c, 1);
        assert_eq!(
            count_mismatches(b"ANNA", &blocks, b"ANNA", 0, false, false),
            0
        );
        assert_eq!(
            count_mismatches(b"ANNA", &blocks, b"AAAA", 0, false, false),
            2,
            "N against A is a mismatch"
        );
    }

    #[test]
    fn the_reference_offset_shifts_the_reference_index() {
        let c = cigar(&[(4, Op::M)]);
        let blocks = alignment_blocks(&c, 101);
        let reference = b"GGGGAAAA";
        // Without the offset the read would be compared against reference[100..], out of range.
        assert_eq!(
            count_mismatches(b"AAAA", &blocks, reference, 96, false, false),
            0
        );
    }

    /// Bisulfite: C→T on the forward strand and G→A on the reverse are conversions, not
    /// mismatches, and each applies on one strand only.
    #[test]
    fn bisulfite_conversions_are_not_mismatches_on_their_own_strand() {
        let c = cigar(&[(4, Op::M)]);
        let blocks = alignment_blocks(&c, 1);
        assert_eq!(
            count_mismatches(b"TTTT", &blocks, b"CCCC", 0, false, true),
            0,
            "C read as T on the forward strand"
        );
        assert_eq!(
            count_mismatches(b"TTTT", &blocks, b"CCCC", 0, true, true),
            4,
            "the same pair on the reverse strand is a mismatch"
        );
        assert_eq!(
            count_mismatches(b"AAAA", &blocks, b"GGGG", 0, true, true),
            0,
            "G read as A on the reverse strand"
        );
    }

    #[test]
    fn without_bisulfite_a_conversion_is_a_mismatch() {
        let c = cigar(&[(4, Op::M)]);
        let blocks = alignment_blocks(&c, 1);
        assert_eq!(
            count_mismatches(b"TTTT", &blocks, b"CCCC", 0, false, false),
            4
        );
    }

    /// `N` in the CIGAR is a skip, not a deletion, and the counters keep them apart.
    #[test]
    fn skips_are_not_deletions() {
        let c = cigar(&[(4, Op::M), (100, Op::N), (4, Op::M), (3, Op::D), (2, Op::I)]);
        assert_eq!(count_deleted_bases(&c), 3, "the N run is not counted");
        assert_eq!(count_inserted_bases(&c), 2);
    }

    #[test]
    fn a_cigar_with_no_indels_counts_zero() {
        let c = cigar(&[(10, Op::M), (5, Op::S)]);
        assert_eq!(count_inserted_bases(&c), 0);
        assert_eq!(count_deleted_bases(&c), 0);
    }
}
