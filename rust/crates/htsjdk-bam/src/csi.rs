//! `htsjdk.samtools.CSIIndex` of htsjdk 5.0.0: a `.csi` read whole, and the spans a query reads
//! through it. htsjdk reads CSI and does not write it.
//!
//! CSI has no linear index. A query's minimum offset is the `l_offset` of the lowest-level bin
//! holding its start, else of the nearest sibling to that bin's left, else of its parent, up to
//! bin 0. `getStartOfLastLinearBin`, where `queryUnmapped` starts, is the `l_offset` of the last
//! bin in the file, pseudo-bins included: htslib writes 0 there, so on such a file 5.0.0 reads
//! the header as records. Suite `bam-csi-query`.

use crate::index::Chunk;
use crate::query::optimize_chunk_list;

/// A refusal of the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsiError {
    /// Not `CSI\1`: `RuntimeIOException`.
    Magic,
    /// The file ends before its declared content.
    Truncated,
    /// A `SAMException` of the bin arithmetic, its message.
    Sam(String),
}

impl std::fmt::Display for CsiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CsiError::Magic => f.write_str("Invalid file header in BAM CSI index"),
            CsiError::Truncated => f.write_str("truncated CSI index"),
            CsiError::Sam(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for CsiError {}

/// One bin: its number, `l_offset` and chunks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsiBin {
    pub bin: u32,
    pub l_offset: u64,
    pub chunks: Vec<Chunk>,
}

/// A whole `.csi`, decompressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsiIndex {
    pub min_shift: i32,
    /// htslib's depth plus one: htsjdk counts bin 0's level.
    pub bin_depth: i32,
    pub aux: Vec<u8>,
    /// Each reference's bins in file order, pseudo-bins included.
    pub references: Vec<Vec<CsiBin>>,
}

impl CsiIndex {
    /// The `.csi` file's bytes, BGZF as on disk.
    pub fn read(csi: &[u8]) -> Result<Self, CsiError> {
        let plain = htsjdk_bgzf::decompress_all(csi).map_err(|_| CsiError::Truncated)?;
        let mut at = 0usize;
        let mut take = |n: usize| -> Result<&[u8], CsiError> {
            let bytes = plain.get(at..at + n).ok_or(CsiError::Truncated)?;
            at += n;
            Ok(bytes)
        };
        fn int(b: &[u8]) -> i32 {
            i32::from_le_bytes(b.try_into().unwrap())
        }
        fn long(b: &[u8]) -> u64 {
            u64::from_le_bytes(b.try_into().unwrap())
        }
        if take(4)? != b"CSI\x01" {
            return Err(CsiError::Magic);
        }
        let min_shift = int(take(4)?);
        let bin_depth = int(take(4)?) + 1;
        let l_aux = int(take(4)?).max(0) as usize;
        let aux = take(l_aux)?.to_vec();
        let n_ref = int(take(4)?).max(0);
        let mut references = Vec::with_capacity(n_ref as usize);
        for _ in 0..n_ref {
            let n_bin = int(take(4)?).max(0);
            let mut bins = Vec::with_capacity(n_bin as usize);
            for _ in 0..n_bin {
                let bin = int(take(4)?) as u32;
                let l_offset = long(take(8)?);
                let n_chunk = int(take(4)?).max(0);
                let chunks = (0..n_chunk)
                    .map(|_| {
                        let start = long(take(8)?);
                        Ok(Chunk {
                            start,
                            end: long(take(8)?),
                        })
                    })
                    .collect::<Result<_, CsiError>>()?;
                bins.push(CsiBin {
                    bin,
                    l_offset,
                    chunks,
                });
            }
            references.push(bins);
        }
        Ok(Self {
            min_shift,
            bin_depth,
            aux,
            references,
        })
    }

    /// `getMaxBins`.
    pub fn max_bins(&self) -> i32 {
        ((1i32 << (3 * self.bin_depth)) - 1) / 7
    }

    fn first_bin_in_level(&self, level: i32) -> i32 {
        ((1i32 << (3 * level)) - 1) / 7
    }

    /// `getParentBinNumber`.
    fn parent(&self, bin: i32) -> Result<i32, CsiError> {
        if bin >= self.max_bins() {
            return Err(CsiError::Sam(format!(
                "Tried to get parent bin for invalid bin ({bin})."
            )));
        }
        Ok(if bin == 0 { 0 } else { (bin - 1) >> 3 })
    }

    /// `GenomicIndexUtil.regionToBins(start, end, minShift, binDepth)`, as a membership test.
    fn region_bins(
        &self,
        start_pos: i32,
        end_pos: i32,
    ) -> Option<Vec<std::ops::RangeInclusive<i64>>> {
        let max_pos = (1i64 << (self.min_shift + 3 * (self.bin_depth - 1))) - 1;
        let start = if start_pos <= 0 {
            0
        } else {
            (start_pos as i64 - 1) & max_pos
        };
        let end = if end_pos <= 0 {
            max_pos
        } else {
            (end_pos as i64 - 1) & max_pos
        };
        if start > end {
            return None;
        }
        let mut ranges = Vec::with_capacity(self.bin_depth as usize);
        ranges.push(0..=0);
        let mut first = 1i64;
        let mut width = self.min_shift + 3 * (self.bin_depth - 2);
        for level in 1..self.bin_depth {
            ranges.push((start >> width) + first..=(end >> width) + first);
            first += 1 << (3 * level);
            width -= 3;
        }
        Some(ranges)
    }

    /// `getSpanOverlapping(referenceIndex, startPos, endPos)`: `None` where htsjdk answers null.
    /// `reference_length` sizes the bin array as `getMaxBinNumberForReference` does.
    pub fn span_overlapping(
        &self,
        reference: i32,
        start_pos: i32,
        end_pos: i32,
        reference_length: Option<i32>,
    ) -> Result<Option<Vec<Chunk>>, CsiError> {
        let Some(bins) = usize::try_from(reference)
            .ok()
            .and_then(|r| self.references.get(r))
        else {
            return Ok(None);
        };
        let Some(region) = self.region_bins(start_pos, end_pos) else {
            return Ok(None);
        };
        let last_level = self.first_bin_in_level(self.bin_depth - 1);
        // `new BinWithOffset[getMaxBinNumberForReference + 1]`, filled by bin number, the last of
        // a repeated number winning; the pseudo-bin is left out.
        let max_bin = match reference_length {
            Some(length) => last_level + (length >> self.min_shift),
            None => self.max_bins(),
        };
        let mut array: Vec<Option<&CsiBin>> = vec![None; (max_bin.max(-1) + 1) as usize];
        for bin in bins {
            if bin.bin as i64 == self.max_bins() as i64 + 1 {
                continue;
            }
            let slot = array.get_mut(bin.bin as usize).ok_or_else(|| {
                CsiError::Sam(format!(
                    "Index {} out of bounds for length {}",
                    bin.bin,
                    max_bin + 1
                ))
            })?;
            *slot = Some(bin);
        }
        let in_region = |n: u32| region.iter().any(|r| r.contains(&(n as i64)));
        let get = |n: i32| {
            usize::try_from(n)
                .ok()
                .and_then(|n| array.get(n).copied().flatten())
        };

        let mut initial = last_level + ((start_pos - 1) >> self.min_shift);
        let mut target;
        loop {
            target = get(initial);
            if target.is_some() {
                break;
            }
            let first_sibling = (self.parent(initial)? << 3) + 1;
            if initial > first_sibling {
                initial -= 1;
            } else {
                initial = self.parent(initial)?;
            }
            if initial == 0 {
                break;
            }
        }
        if initial == 0 {
            target = get(0);
        }
        let minimum = target.map_or(0, |bin| bin.l_offset);

        // `getAllChunks`: the region's bins' chunks, in bin-number order.
        let chunks: Vec<Chunk> = array
            .iter()
            .flatten()
            .filter(|bin| in_region(bin.bin))
            .flat_map(|bin| bin.chunks.iter().copied())
            .collect();
        Ok(Some(optimize_chunk_list(&chunks, minimum)))
    }

    /// `getStartOfLastLinearBin`: the last bin's `l_offset` in the file, -1 for none.
    pub fn start_of_last_linear_bin(&self) -> i64 {
        self.references
            .iter()
            .flatten()
            .next_back()
            .map_or(-1, |bin| bin.l_offset as i64)
    }
}
