//! Indexed BAM queries end to end, as `BAMFileReader` of htsjdk 5.0.0 answers them: `query`,
//! `queryAlignmentStart` and `queryUnmapped`, over a `.bam` read through [`BgzfReader`] and its
//! `.bai`.
//!
//! A query is the index's chunks for each interval (`getSpanOverlapping`), merged
//! (`BAMFileSpan.merge`, an `optimizeChunkList` from offset zero), then `BAMFileIndexIterator`:
//! seek to a chunk's start, read records while the file pointer is before its end, so the record
//! that straddles the end is read, then the next chunk. `BAMQueryFilteringIterator` then keeps
//! what the interval filter matches. Both iterators read one record ahead, so a record that fails
//! to decode is reported in place of the one before it, as 5.0.0 throws it from `next`.
//! Only the chunks' blocks are read and inflated.
//!
//! Records are not validated: this is the reader at `ValidationStringency.SILENT`.
//! Suite `bam-query` (`BamQueryDump.java`).

use std::io::{Read, Seek};

use htsjdk_bgzf::BgzfReader;

use crate::csi::CsiIndex;
use crate::index::{BamIndex, Chunk};
use crate::iterator_filter::{FilteringIteratorState, MultipleIntervalsFilter};
use crate::query::{
    chunks_overlapping, intervals_optimized_error, optimize_chunk_list, QueryInterval,
};
use crate::reader::{BamStreamError, BamStreamReader};
use crate::record::BamRecord;

/// A refusal before any record is read.
#[derive(Debug)]
pub enum QueryError {
    /// `QueryInterval.assertIntervalsOptimized`'s `IllegalArgumentException`, its message.
    NotOptimized(String),
    /// What `CSIIndex`'s bin arithmetic throws, its message.
    Csi(crate::csi::CsiError),
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QueryError::NotOptimized(message) => f.write_str(message),
            QueryError::Csi(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for QueryError {}

/// A `.bam` opened with its index, as `SamReaderFactory.open(SamInputResource.of(bam).index(bai))`.
pub struct IndexedBamReader<S: Read> {
    stream: BamStreamReader<BgzfReader<S>>,
    index: Index,
    /// `mFirstRecordPointer`.
    first_record: u64,
}

impl<S: Read + Seek> IndexedBamReader<S> {
    /// The header is read now; `index` is the parsed `.bai` ([`crate::index::read_bai`]).
    pub fn new(input: BgzfReader<S>, index: BamIndex) -> Result<Self, BamStreamError> {
        Self::open(input, Index::Bai(index))
    }

    /// [`Self::new`] with a `.csi` ([`CsiIndex::read`]) for the index, as `CSIIndex` answers.
    pub fn with_csi(input: BgzfReader<S>, index: CsiIndex) -> Result<Self, BamStreamError> {
        Self::open(input, Index::Csi(index))
    }

    fn open(input: BgzfReader<S>, index: Index) -> Result<Self, BamStreamError> {
        let stream = BamStreamReader::new(input)?;
        let first_record = stream.input.virtual_pos();
        Ok(Self {
            stream,
            index,
            first_record,
        })
    }

    pub fn header(&self) -> &crate::reader::BamHeader {
        &self.stream.header
    }

    /// `query(intervals, contained)`: the intervals must already be optimized
    /// ([`crate::query::optimize_intervals`]).
    pub fn query(
        &mut self,
        intervals: &[QueryInterval],
        contained: bool,
    ) -> Result<BamQuery<'_, S>, QueryError> {
        if let Some(message) = intervals_optimized_error(intervals) {
            return Err(QueryError::NotOptimized(message));
        }
        let mut chunks: Vec<Chunk> = Vec::new();
        for interval in intervals {
            if let Some(span) =
                self.span_overlapping(interval.reference_index, interval.start, interval.end)?
            {
                chunks.extend(span);
            }
        }
        // `BAMFileSpan.merge` of no spans is null, as is a merge with no chunks in it.
        let pointers =
            (!intervals.is_empty()).then(|| coordinates(&optimize_chunk_list(&chunks, 0)));
        Ok(BamQuery::bounded(
            &mut self.stream,
            pointers,
            Filter::Intervals(MultipleIntervalsFilter::new(intervals.to_vec(), contained)),
        ))
    }

    /// `queryOverlapping` / `queryContained` of one interval.
    pub fn query_one(
        &mut self,
        interval: QueryInterval,
        contained: bool,
    ) -> Result<BamQuery<'_, S>, QueryError> {
        self.query(&[interval], contained)
    }

    /// `queryAlignmentStart`, by reference index: the records of that reference starting exactly
    /// at `start`. A name the header does not hold is htsjdk's empty iterator, the caller's to make.
    pub fn query_alignment_start(
        &mut self,
        reference_index: i32,
        start: i32,
    ) -> Result<BamQuery<'_, S>, QueryError> {
        let pointers = self
            .span_overlapping(reference_index, start, 0)?
            .map(|chunks| coordinates(&chunks));
        Ok(BamQuery::bounded(
            &mut self.stream,
            pointers,
            Filter::StartingAt {
                reference_index,
                start,
            },
        ))
    }

    /// `queryUnmapped`: from `getStartOfLastLinearBin` (or the first record when there is
    /// none), skipping placed records up to the first unplaced one.
    pub fn query_unmapped(&mut self) -> BamQuery<'_, S> {
        let last = match &self.index {
            // The last linear index entry of the last reference that has one.
            Index::Bai(index) => index
                .references
                .iter()
                .filter_map(|reference| reference.linear_index.last())
                .next_back()
                .map_or(-1, |&offset| offset as i64),
            Index::Csi(index) => index.start_of_last_linear_bin(),
        };
        let start = if last == -1 {
            self.first_record
        } else {
            last as u64
        };
        BamQuery::unmapped(&mut self.stream, start)
    }

    /// `BAMIndex.getSpanOverlapping`: `None` for a reference the index does not hold or a region
    /// no bin answers.
    fn span_overlapping(
        &self,
        reference_index: i32,
        start: i32,
        end: i32,
    ) -> Result<Option<Vec<Chunk>>, QueryError> {
        let Ok(at) = usize::try_from(reference_index) else {
            return Ok(None);
        };
        match &self.index {
            Index::Bai(index) => Ok(index.references.get(at).and_then(|reference| {
                chunks_overlapping(&reference.bins, &reference.linear_index, start, end)
            })),
            // shortcut: the bin array is sized from the binary dictionary, where htsjdk takes the
            // header's; the two differ only for a BAM whose text and binary dictionaries disagree.
            Index::Csi(index) => index
                .span_overlapping(
                    reference_index,
                    start,
                    end,
                    self.stream
                        .header
                        .binary_sequences
                        .get(at)
                        .map(|(_, len)| *len),
                )
                .map_err(QueryError::Csi),
        }
    }
}

enum Index {
    Bai(BamIndex),
    Csi(CsiIndex),
}

/// `BAMFileSpan.toCoordinateArray`.
fn coordinates(chunks: &[Chunk]) -> Vec<u64> {
    chunks.iter().flat_map(|c| [c.start, c.end]).collect()
}

enum Filter {
    /// `BAMQueryMultipleIntervalsIteratorFilter`.
    Intervals(MultipleIntervalsFilter),
    /// `BAMStartingAtIteratorFilter`.
    StartingAt { reference_index: i32, start: i32 },
    /// `BAMFileIndexUnmappedIterator`: no filter, and no chunk bounds.
    None,
}

impl Filter {
    fn compare(&mut self, record: &BamRecord) -> FilteringIteratorState {
        use FilteringIteratorState::*;
        match self {
            Filter::Intervals(filter) => filter.compare_to_filter(record),
            Filter::StartingAt {
                reference_index,
                start,
            } => {
                let r = record.reference_index;
                if r < 0 || r > *reference_index {
                    StopIteration
                } else if r < *reference_index {
                    ContinueIteration
                } else if record.alignment_start > *start {
                    StopIteration
                } else if record.alignment_start == *start {
                    MatchesFilter
                } else {
                    ContinueIteration
                }
            }
            Filter::None => MatchesFilter,
        }
    }
}

type Next = Option<Result<BamRecord, BamStreamError>>;

/// The records of one query, in file order. Each query seeks, so one at a time per reader.
pub struct BamQuery<'a, S: Read> {
    stream: &'a mut BamStreamReader<BgzfReader<S>>,
    /// `mFilePointers`; `None` is htsjdk's null, which answers nothing.
    pointers: Option<Vec<u64>>,
    at: usize,
    /// `mFilePointerLimit`, -1 until the first chunk; `None` for the unbounded unmapped read.
    limit: Option<i64>,
    filter: Filter,
    /// `BAMFileIterator.mNextRecord`, once read.
    file_ahead: Option<Next>,
    /// `BAMQueryFilteringIterator.mNextRecord`, once read.
    out_ahead: Option<Next>,
    failed: bool,
}

impl<'a, S: Read + Seek> BamQuery<'a, S> {
    fn bounded(
        stream: &'a mut BamStreamReader<BgzfReader<S>>,
        pointers: Option<Vec<u64>>,
        filter: Filter,
    ) -> Self {
        Self {
            stream,
            pointers,
            at: 0,
            limit: Some(-1),
            filter,
            file_ahead: None,
            out_ahead: None,
            failed: false,
        }
    }

    fn unmapped(stream: &'a mut BamStreamReader<BgzfReader<S>>, start: u64) -> Self {
        let mut query = Self {
            stream,
            pointers: None,
            at: 0,
            limit: None,
            filter: Filter::None,
            file_ahead: None,
            out_ahead: None,
            failed: false,
        };
        let mut first = match query.stream.input.seek_virtual(start) {
            Err(e) => Some(Err(BamStreamError::Io(e.into()))),
            Ok(()) => query.stream.read_record(),
        };
        // The constructor's `while (hasNext() && peek().getReferenceIndex() != -1) advance()`.
        while let Some(Ok(record)) = &first {
            if record.reference_index == -1 {
                break;
            }
            first = query.stream.read_record();
        }
        query.file_ahead = Some(first);
        query
    }

    /// `BAMFileIndexIterator.getNextRecord`.
    fn raw(&mut self) -> Next {
        while let Some(limit) = self.limit {
            if (self.stream.input.virtual_pos() as i64) < limit {
                break;
            }
            let pointers = self.pointers.as_ref()?;
            if self.at >= pointers.len() {
                return None;
            }
            let (start, end) = (pointers[self.at], pointers[self.at + 1]);
            self.at += 2;
            if let Err(e) = self.stream.input.seek_virtual(start) {
                return Some(Err(BamStreamError::Io(e.into())));
            }
            self.limit = Some(end as i64);
        }
        self.stream.read_record()
    }

    /// `BAMFileIterator.next`: the record read ahead, once the one after it is read.
    fn file_next(&mut self) -> Next {
        let current = match self.file_ahead.take() {
            Some(ahead) => ahead,
            None => self.raw(),
        };
        let record = current?;
        let record = match record {
            Err(e) => return Some(Err(e)),
            Ok(record) => record,
        };
        let next = self.raw();
        if let Some(Err(e)) = next {
            return Some(Err(e));
        }
        self.file_ahead = Some(next);
        Some(Ok(record))
    }

    /// `BAMQueryFilteringIterator.advance`.
    fn filtered(&mut self) -> Next {
        loop {
            let record = match self.file_next()? {
                Err(e) => return Some(Err(e)),
                Ok(record) => record,
            };
            match self.filter.compare(&record) {
                FilteringIteratorState::MatchesFilter => return Some(Ok(record)),
                FilteringIteratorState::StopIteration => return None,
                FilteringIteratorState::ContinueIteration => {}
            }
        }
    }
}

impl<S: Read + Seek> Iterator for BamQuery<'_, S> {
    type Item = Result<BamRecord, BamStreamError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        let item = if matches!(self.filter, Filter::None) {
            self.file_next()
        } else {
            // `BAMQueryFilteringIterator.next`: its own record ahead, read before this one is
            // handed out.
            let current = match self.out_ahead.take() {
                Some(ahead) => ahead,
                None => self.filtered(),
            };
            match current {
                Some(Ok(record)) => {
                    let next = self.filtered();
                    if let Some(Err(e)) = next {
                        Some(Err(e))
                    } else {
                        self.out_ahead = Some(next);
                        Some(Ok(record))
                    }
                }
                other => other,
            }
        };
        if matches!(item, Some(Err(_))) {
            self.failed = true;
        }
        item
    }
}
