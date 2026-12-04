//! Reading a CRAM into SAM records: `CRAMFileReader`, `CRAMIterator` and the normalisation in
//! `Slice.normalizeCRAMRecords` and `CRAMCompressionRecord.toSAMRecord`, at htsjdk 4.2.0.
//!
//! [`crate::file`] walks the containers and [`crate::record_read`] decodes one record; this is
//! what turns a slice's raw records into the records a tool sees: mates linked, names generated,
//! bases restored against the reference, scores resolved, tags decoded.
//!
//! # The reference is fetched per slice, and lazily
//!
//! The header is read when the file is opened and a record is decoded only when its container is
//! reached, so a missing reference is not an error until the first mapped slice asks for bases.
//! That is why [`CramReader::next_container`] takes the reference and the constructor does not:
//! a tool that has already written output when the reference fails has written it in Picard too.
//!
//! # A reference region is a copy of the slice's span
//!
//! `CRAMReferenceRegion` holds the bases from the slice's alignment start for its span, uppercased,
//! and the MD5 the slice header carries is checked against exactly those bytes, truncated to what
//! the contig has.

use crate::compression_header::CompressionHeader;
use crate::external_codecs::SliceBlockBytes;
use crate::file::{
    decompress, read_container, read_container_deferred, read_preamble, ContainerWalk,
    DeferredBlock, FileError,
};
use crate::read_features::{alignment_end, restore_bases_and_tags, ReadFeature};
use crate::record_flags::{MF_MATE_NEG_STRAND, MF_MATE_UNMAPPED};
use crate::record_read::{read_record, CramRecord, RecordReadError, RecordReaders, SliceContext};
use crate::slice_header::SliceHeader;
use crate::substitution_matrix::SubstitutionMatrix;
use htsjdk_bam::cigar::Cigar;
use htsjdk_bam::header::SamHeader;
use htsjdk_bam::record::BamRecord;
use htsjdk_bam::tag::{Tag, TagValue, Tags};
use md5::{Digest, Md5};
use std::sync::Arc;

/// `CRAMCompressionRecord.DEFAULT_QUALITY_SCORE`, `'?' - '!'`.
const DEFAULT_QUALITY_SCORE: u8 = b'?' - b'!';
/// `CRAMCompressionRecord.MISSING_QUALITY_SCORE`, `-1`.
const MISSING_QUALITY_SCORE: u8 = 0xFF;
/// `CRAMCompressionRecord.NO_READGROUP_ID`.
const NO_READGROUP_ID: i32 = -1;

/// Where reference bases come from: `CRAMReferenceSource.getReferenceBases(record, false)`.
pub trait ReferenceSource {
    /// The whole sequence, uppercased, or `None` when the source has no such sequence.
    fn sequence_bases(&mut self, name: &str) -> Option<Arc<Vec<u8>>>;

    /// Bases `start..start + length` of the sequence, zero-based and cut at its end, with the
    /// sequence's length: `getReferenceBasesByRegion`'s copy, for a source that need not hold
    /// the whole sequence to give it. `None` as [`Self::sequence_bases`].
    fn region_bases(
        &mut self,
        name: &str,
        start: usize,
        length: usize,
    ) -> Option<(Vec<u8>, usize)> {
        let all = self.sequence_bases(name)?;
        let from = start.min(all.len());
        let end = all.len().min(start.saturating_add(length));
        Some((all[from..end.max(from)].to_vec(), all.len()))
    }

    /// What the source throws instead of answering, for one that never has a sequence:
    /// `CRAMLazyReferenceSource`'s `IllegalArgumentException`. `None` for a source that answers
    /// `null` and leaves the caller to refuse.
    fn refusal(&self, _name: &str) -> Option<String> {
        None
    }

    /// `getReferenceBasesByRegion`'s fetch, which a reader makes for each slice: `index` is the
    /// contig's index in that reader's dictionary. By name unless the source says otherwise;
    /// [`FastaReference`] keeps 5.0.0's one-contig cache, keyed on the index alone.
    fn region_bases_by_index(
        &mut self,
        _index: i32,
        name: &str,
        start: usize,
        length: usize,
    ) -> Option<(Vec<u8>, usize)> {
        self.region_bases(name, start, length)
    }
}

/// `CRAMLazyReferenceSource`, which `ReferenceSource.getDefaultCRAMReferenceSource` gives a
/// writer made with no reference: every request throws.
pub struct LazyReference;

impl ReferenceSource for LazyReference {
    fn sequence_bases(&mut self, _name: &str) -> Option<Arc<Vec<u8>>> {
        None
    }

    fn refusal(&self, name: &str) -> Option<String> {
        Some(format!(
            "A reference must be supplied that includes the reference sequence for {name}."
        ))
    }
}

/// `CRAMLazyReferenceSource`: what a reader without a reference gets, and it has nothing.
pub struct NoReference;

impl ReferenceSource for NoReference {
    fn sequence_bases(&mut self, _name: &str) -> Option<Arc<Vec<u8>>> {
        None
    }
}

/// `ReferenceSource(File)` over an indexed FASTA.
///
/// `ReferenceSequenceFileFactory` hands back an unindexed file when there is no `.fai`, and
/// `findBasesByName` answers nothing for one, so a FASTA without its index finds no sequence.
///
/// One source handed to several readers is what one `SamReaderFactory.referenceSequence(fa)`
/// is in 5.0.0: its last contig is cached by index, so readers whose `@SQ` orders differ are
/// handed each other's contig, and the slice's MD5 check refuses it.
///
/// htsjdk holds the last sequence it handed out and lets the garbage collector take the others,
/// so what it keeps is not part of any answer. Here a reader moving forward through a sequence
/// reads it in aligned windows of [`FastaReference::WINDOW`] bases, of which the least recently
/// used are dropped past [`FastaReference::WINDOW_BUDGET`]; a reader that steps back within a
/// sequence (an unsorted file) and a writer get the whole sequence, of which the least recently
/// used are dropped past the budget, never the last one used. Either way the bases are the
/// sequence's, uppercased, so the answers are the same.
pub struct FastaReference {
    fasta: Option<htsjdk_bam::fasta_index::IndexedFasta<htsjdk_bam::fasta_index::PositionalFile>>,
    /// Most recently used last.
    cache: Vec<Cached>,
    budget: usize,
    /// `backingContigIndex`, with the name its bases were fetched under.
    backing: Option<(i32, String)>,
}

/// Bases `start..` of a sequence, uppercased; the whole sequence when `start` is 0 and `whole`.
struct Cached {
    name: String,
    start: usize,
    whole: bool,
    bases: Arc<Vec<u8>>,
}

impl FastaReference {
    /// The bases of a window, which starts at a multiple of it.
    pub const WINDOW: usize = 1 << 20;
    /// How many bases of windows are kept.
    pub const WINDOW_BUDGET: usize = 32 << 20;
    /// How many bases of whole sequences are kept, unless the last one alone is more.
    pub const DEFAULT_BUDGET: usize = 1 << 30;

    pub fn open(path: &std::path::Path) -> Self {
        Self {
            fasta: htsjdk_bam::fasta_index::IndexedFasta::open(path).ok(),
            cache: Vec::new(),
            budget: Self::DEFAULT_BUDGET,
            backing: None,
        }
    }

    /// The same reference keeping at most `bases` bases of whole sequences besides the last.
    pub fn with_budget(mut self, bases: usize) -> Self {
        self.budget = bases;
        self
    }

    /// The bases of 1-based `[start, stop]`, uppercased as `addToCache` does in place.
    fn read(&mut self, name: &str, start: i64, stop: i64) -> Option<Vec<u8>> {
        // `getSequence`, which throws for a contig the index lacks; `findBasesByName` swallows it.
        // shortcut: a FASTA damaged outside the windows read is not refused, where htsjdk reading
        // the whole sequence would be; a reader would need to read it all to find out.
        let mut bases = self.fasta.as_mut()?.query(name, start, stop).ok()?;
        bases.make_ascii_uppercase();
        Some(bases)
    }

    /// Keeps `entry` as the most recent, dropping the oldest of its kind past that kind's budget.
    fn keep(&mut self, entry: Cached) -> Arc<Vec<u8>> {
        let bases = Arc::clone(&entry.bases);
        let (whole, budget) = match entry.whole {
            true => (true, self.budget),
            false => (false, Self::WINDOW_BUDGET.min(self.budget)),
        };
        self.cache.push(entry);
        let held = |cache: &[Cached]| -> usize {
            cache
                .iter()
                .filter(|c| c.whole == whole)
                .map(|c| c.bases.len())
                .sum()
        };
        let mut over = held(&self.cache).saturating_sub(budget);
        while over > 0 {
            // The newest, just pushed, is never the oldest of its kind while another is held.
            let Some(at) = self.cache[..self.cache.len() - 1]
                .iter()
                .position(|c| c.whole == whole)
            else {
                break;
            };
            over = over.saturating_sub(self.cache.remove(at).bases.len());
        }
        bases
    }

    fn touch(&mut self, at: usize) -> &Cached {
        let entry = self.cache.remove(at);
        self.cache.push(entry);
        self.cache.last().unwrap()
    }
}

impl ReferenceSource for FastaReference {
    fn sequence_bases(&mut self, name: &str) -> Option<Arc<Vec<u8>>> {
        if let Some(at) = self.cache.iter().position(|c| c.whole && c.name == name) {
            return Some(Arc::clone(&self.touch(at).bases));
        }
        let size = self.fasta.as_ref()?.index().get(name)?.size as i64;
        let bases = self.read(name, 1, size)?;
        Some(self.keep(Cached {
            name: name.to_string(),
            start: 0,
            whole: true,
            bases: Arc::new(bases),
        }))
    }

    fn region_bases(
        &mut self,
        name: &str,
        start: usize,
        length: usize,
    ) -> Option<(Vec<u8>, usize)> {
        let size = self.fasta.as_ref()?.index().get(name)?.size as usize;
        let from = start.min(size);
        let end = size.min(start.saturating_add(length)).max(from);
        let covers =
            |c: &Cached| c.name == name && c.start <= from && end <= c.start + c.bases.len();
        let window = match self.cache.iter().position(covers) {
            Some(at) => self.touch(at),
            None if self
                .cache
                .iter()
                .any(|c| !c.whole && c.name == name && c.start > from) =>
            {
                // A step back: the file is not sorted, and windows would be read over and over.
                self.sequence_bases(name)?;
                self.cache.last().unwrap()
            }
            None => {
                let first = from / Self::WINDOW * Self::WINDOW;
                let stop = size.min(end.max(first + Self::WINDOW));
                let bases = self.read(name, first as i64 + 1, stop as i64)?;
                self.keep(Cached {
                    name: name.to_string(),
                    start: first,
                    whole: first == 0 && stop == size,
                    bases: Arc::new(bases),
                });
                self.cache.last().unwrap()
            }
        };
        let bases = window.bases[from - window.start..end - window.start].to_vec();
        Some((bases, size))
    }

    /// `ReferenceSource.getBackingBases`: the last contig fetched, if its index matches.
    fn region_bases_by_index(
        &mut self,
        index: i32,
        name: &str,
        start: usize,
        length: usize,
    ) -> Option<(Vec<u8>, usize)> {
        let name = match &self.backing {
            Some((at, held)) if *at == index => held.clone(),
            _ => name.to_string(),
        };
        let answer = self.region_bases(&name, start, length)?;
        self.backing = Some((index, name));
        Some(answer)
    }
}

/// What reading refuses, with the Java class that carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CramError {
    File(FileError),
    Record(RecordReadError),
    /// `IllegalArgumentException` from `CRAMReferenceRegion` and `ReferenceSource`.
    IllegalArgument(String),
    /// `CRAMException`.
    Cram(String),
    /// Anything else the reference throws on the way to a record, by class and message.
    Other {
        class: &'static str,
        message: String,
    },
}

impl CramError {
    /// The fully qualified class of what the reference throws.
    pub fn java_exception(&self) -> &'static str {
        match self {
            CramError::File(error) => error.java_exception(),
            CramError::Record(error) => error.java_exception(),
            CramError::IllegalArgument(_) => "java.lang.IllegalArgumentException",
            CramError::Cram(_) => "htsjdk.samtools.cram.CRAMException",
            CramError::Other { class, .. } => class,
        }
    }

    pub fn message(&self) -> String {
        match self {
            CramError::File(error) => error.message(),
            CramError::Record(error) => error.message(),
            CramError::IllegalArgument(message) | CramError::Cram(message) => message.clone(),
            CramError::Other { message, .. } => message.clone(),
        }
    }

    /// `Exception in thread "main"`'s line: the class, then the message.
    pub fn java_line(&self) -> String {
        format!("{}: {}", self.java_exception(), self.message())
    }
}

impl From<FileError> for CramError {
    fn from(error: FileError) -> Self {
        CramError::File(error)
    }
}

impl From<RecordReadError> for CramError {
    fn from(error: RecordReadError) -> Self {
        CramError::Record(error)
    }
}

/// `CRAMReferenceRegion`: the bases of one stretch of one contig.
#[derive(Default)]
struct ReferenceRegion {
    reference_index: Option<i32>,
    bases: Vec<u8>,
    /// Zero-based.
    start: i32,
    length: i32,
    valid: bool,
}

impl ReferenceRegion {
    /// `fetchReferenceBasesByRegion(referenceIndex, zeroBasedStart, length)`.
    fn fetch(
        &mut self,
        header: &SamHeader,
        source: &mut dyn ReferenceSource,
        reference_index: i32,
        zero_based_start: i32,
        length: i32,
    ) -> Result<(), CramError> {
        if zero_based_start < 0 {
            return Err(CramError::IllegalArgument("start must be >= 0".into()));
        }
        if self.valid
            && self.reference_index == Some(reference_index)
            && zero_based_start == self.start
            && length == self.length
        {
            return Ok(());
        }
        let sequence = usize::try_from(reference_index)
            .ok()
            .and_then(|index| header.sequences.get(index))
            .ok_or_else(|| {
                CramError::IllegalArgument(format!(
                    "Reference sequence index {reference_index} not found"
                ))
            })?;
        self.reference_index = Some(reference_index);
        if zero_based_start >= sequence.length {
            return Err(CramError::IllegalArgument(format!(
                "Requested start {zero_based_start} is beyond the sequence length {}",
                sequence.name
            )));
        }
        if let Some(message) = source.refusal(&sequence.name) {
            return Err(CramError::IllegalArgument(message));
        }
        let Some((bases, size)) = source.region_bases_by_index(
            reference_index,
            &sequence.name,
            zero_based_start as usize,
            length.max(0) as usize,
        ) else {
            self.valid = false;
            return Err(CramError::IllegalArgument(format!(
                "Failure getting reference bases for sequence {}",
                sequence.name
            )));
        };
        // `ReferenceSource.getReferenceBasesByRegion`, against the bases rather than the
        // dictionary's length.
        if zero_based_start as usize >= size {
            return Err(CramError::IllegalArgument(format!(
                "Requested start {zero_based_start} is beyond the sequence length {}",
                sequence.name
            )));
        }
        self.bases = bases;
        self.start = zero_based_start;
        self.length = self.bases.len() as i32;
        self.valid = true;
        Ok(())
    }
}

/// Where a reader's containers come from.
enum Source<'a> {
    /// The whole file in memory.
    Bytes { cram: &'a [u8], at: usize },
    /// A stream, of which only what the next container needs is held.
    Stream(Streamed<'a>),
}

/// The bytes of a stream from the next unread container on, read ahead only as far as asked.
struct Streamed<'a> {
    input: Box<dyn std::io::Read + 'a>,
    buffer: Vec<u8>,
    eof: bool,
}

impl Streamed<'_> {
    /// Read until the buffer holds `want` bytes or the stream ends.
    fn fill(&mut self, want: usize) -> Result<(), CramError> {
        while !self.eof && self.buffer.len() < want {
            let have = self.buffer.len();
            self.buffer.resize(want, 0);
            match self.input.read(&mut self.buffer[have..]) {
                Ok(0) => {
                    self.buffer.truncate(have);
                    self.eof = true;
                }
                Ok(read) => self.buffer.truncate(have + read),
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                    self.buffer.truncate(have)
                }
                Err(error) => {
                    self.buffer.truncate(have);
                    return Err(CramError::Other {
                        class: "htsjdk.samtools.util.RuntimeIOException",
                        message: error.to_string(),
                    });
                }
            }
        }
        Ok(())
    }

    /// `parse` over the buffer, answering what it answers over the whole rest of the stream.
    ///
    /// A parse is accepted when what it consumed lies inside the buffer, which is then a prefix of
    /// the rest of the stream holding every byte the parse read; otherwise, and on a refusal, the
    /// buffer grows and the parse runs again, until the stream has nothing left. So a refusal is
    /// the one the in-memory reader gives over the same bytes, and the consumed bytes are dropped.
    fn parse<T>(
        &mut self,
        parse: impl Fn(&[u8]) -> Result<(T, usize), FileError>,
    ) -> Result<T, CramError> {
        // A data container is a few megabytes; a header container, a few kilobytes.
        let mut want = 1 << 20;
        loop {
            self.fill(want)?;
            match parse(&self.buffer) {
                Ok((value, end)) if end <= self.buffer.len() || self.eof => {
                    self.buffer.drain(..end.min(self.buffer.len()));
                    return Ok(value);
                }
                Err(error) if self.eof => return Err(error.into()),
                Ok((_, end)) => want = end.max(self.buffer.len() * 2),
                Err(_) => want = self.buffer.len() * 2,
            }
        }
    }
}

/// A CRAM being read: the header at once, the records a container at a time.
pub struct CramReader<'a> {
    source: Source<'a>,
    major: u8,
    finished: bool,
    /// The SAM header text as the file holds it.
    pub header_text: String,
    pub header: SamHeader,
    region: ReferenceRegion,
    /// Containers read and decoded ahead of the one the caller is given, in file order.
    ahead: std::collections::VecDeque<Pending>,
}

impl<'a> CramReader<'a> {
    /// `CRAMFileReader`'s constructor: the definition and the SAM header container.
    pub fn new(cram: &'a [u8]) -> Result<Self, CramError> {
        let (definition, block, at) = read_preamble(cram)?;
        Self::opened(Source::Bytes { cram, at }, definition.major, &block)
    }

    /// [`Self::new`] over a stream, which holds one container at a time rather than the file:
    /// the same records and the same refusals, at the memory of the largest container.
    pub fn from_read(input: impl std::io::Read + 'a) -> Result<Self, CramError> {
        let mut streamed = Streamed {
            input: Box::new(input),
            buffer: Vec::new(),
            eof: false,
        };
        let (definition, block) = streamed.parse(|bytes| {
            read_preamble(bytes).map(|(definition, block, at)| ((definition, block), at))
        })?;
        Self::opened(Source::Stream(streamed), definition.major, &block)
    }

    fn opened(source: Source<'a>, major: u8, block: &[u8]) -> Result<Self, CramError> {
        let header_text = header_text(block)?;
        let header = htsjdk_bam::reader::parse_header_text(&header_text);
        Ok(Self {
            source,
            major,
            finished: false,
            header_text,
            header,
            region: ReferenceRegion::default(),
            ahead: std::collections::VecDeque::new(),
        })
    }

    /// The next container's records, or `None` after the EOF container or the end of the bytes.
    ///
    /// Containers are read ahead, as many as rayon has threads, each handed to a worker as soon
    /// as its structure is read, which decompresses its blocks and decodes its records; what
    /// needs the reference (restoring bases, the MD5, mates) stays on this thread, in file order.
    /// Every answer is the one reading them one at a time gives, and comes when that reading
    /// would give it: the records of the containers before a refusal first, and a panic where
    /// the refusal would be. After a block that does not decompress the reader stands where that
    /// reading stands, before the container, so the next call refuses it again.
    pub fn next_container(
        &mut self,
        reference: &mut dyn ReferenceSource,
    ) -> Result<Option<Vec<BamRecord>>, CramError> {
        self.read_ahead();
        let ahead = match self.ahead.pop_front() {
            None => return Ok(None),
            Some(Pending::Ready(ahead)) => ahead,
            Some(Pending::Decoding { answer, .. }) => {
                match answer.recv().expect("a worker answers every container") {
                    Ok(ahead) => ahead,
                    Err(panic) => std::panic::resume_unwind(panic),
                }
            }
        };
        match ahead {
            Ahead::Decoded(decoded) => self.container_records(*decoded, reference).map(Some),
            Ahead::Refused { error } => {
                // Read whole, a streamed container can still pass where its structure alone
                // failed on what had been read of it then; it is then taken as the loop takes it.
                let container = self.refusal(error)?;
                if container.header.is_eof() && container.slices.is_empty() {
                    self.finished = true;
                    return Ok(None);
                }
                if container.slices.is_empty() {
                    return self.next_container(reference);
                }
                let decoded = decode_walked(container);
                self.container_records(decoded, reference).map(Some)
            }
        }
    }

    /// Read containers until the window is full, the file ends or one is refused, each handed
    /// to a worker as it is read. The loop is the one-at-a-time reader's, with the decoding
    /// taken out of it.
    fn read_ahead(&mut self) {
        // Past eight the reader's own thread is the bound: more only holds more records.
        let threads = rayon::current_num_threads().clamp(1, 8);
        while self.ahead.len() < threads {
            if let Some(Pending::Ready(Ahead::Refused { .. })) = self.ahead.back() {
                return;
            }
            let major = self.major;
            let (container, deferred, bytes) = match &mut self.source {
                Source::Bytes { cram, at } => {
                    if self.finished || *at >= cram.len() {
                        self.finished = true;
                        return;
                    }
                    // A panic while reading the structure is the refusal's to give, in its turn.
                    let walked =
                        std::panic::catch_unwind(|| read_container_deferred(cram, *at, major));
                    match walked.unwrap_or(Err(FileError::Truncated)) {
                        Ok((container, mut deferred, end)) => {
                            // The container's own bytes, so that a worker can hold them.
                            let start = *at;
                            for block in &mut deferred {
                                block.range = block.range.start - start..block.range.end - start;
                            }
                            *at = end;
                            let bytes: Arc<[u8]> = cram[start..end.min(cram.len())].into();
                            (container, deferred, bytes)
                        }
                        Err(_) => {
                            self.ahead
                                .push_back(Pending::Ready(Ahead::Refused { error: None }));
                            return;
                        }
                    }
                }
                Source::Stream(streamed) => {
                    let filled = if self.finished {
                        Ok(())
                    } else {
                        streamed.fill(1)
                    };
                    if let Err(error) = filled {
                        self.ahead
                            .push_back(Pending::Ready(Ahead::Refused { error: Some(error) }));
                        return;
                    }
                    if self.finished || streamed.buffer.is_empty() {
                        self.finished = true;
                        return;
                    }
                    let walked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        streamed.parse(|bytes| {
                            read_container_deferred(bytes, 0, major).map(
                                |(container, deferred, end)| {
                                    let kept: Arc<[u8]> = bytes[..end.min(bytes.len())].into();
                                    ((container, deferred, kept), end)
                                },
                            )
                        })
                    }));
                    match walked {
                        Ok(Ok(parsed)) => parsed,
                        Ok(Err(error)) => {
                            // A refusal of the bytes is only given once the stream has ended;
                            // before, the stream itself failed.
                            let error = (!streamed.eof).then_some(error);
                            self.ahead
                                .push_back(Pending::Ready(Ahead::Refused { error }));
                            return;
                        }
                        Err(_) => {
                            self.ahead
                                .push_back(Pending::Ready(Ahead::Refused { error: None }));
                            return;
                        }
                    }
                }
            };
            // htsjdk 5.0.0 stops at the first EOF container, whatever follows it (6.0.0's #1876
            // reads past); the containers read ahead of it are still handed over first.
            if container.header.is_eof() && container.slices.is_empty() {
                self.finished = true;
                return;
            }
            if container.slices.is_empty() {
                continue;
            }
            let streamed = matches!(self.source, Source::Stream(_)).then(|| bytes.clone());
            let read = Read {
                container,
                deferred,
                bytes,
            };
            if threads == 1 {
                self.ahead.push_back(Pending::Ready(decode_container(read)));
            } else {
                let (sender, answer) = std::sync::mpsc::sync_channel(1);
                rayon::spawn(move || {
                    let decoded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        decode_container(read)
                    }));
                    // The reader may be gone, and the answer with it.
                    let _ = sender.send(decoded);
                });
                self.ahead.push_back(Pending::Decoding { answer, streamed });
            }
        }
    }

    /// The refusal of the container the reader stands before, as reading it whole gives it:
    /// a block before the point the structure failed at may fail first. A stream's own failure
    /// is given as it was.
    fn refusal(&mut self, error: Option<CramError>) -> Result<ContainerWalk, CramError> {
        let major = self.major;
        match (&mut self.source, error) {
            (_, Some(error)) => Err(error),
            (Source::Bytes { cram, at }, None) => {
                let (container, end) = read_container(cram, *at, major)?;
                *at = end;
                Ok(container)
            }
            (Source::Stream(streamed), None) => {
                streamed.parse(|bytes| read_container(bytes, 0, major))
            }
        }
    }

    /// Put the reader back before a container whose block did not decompress, as reading one
    /// at a time leaves it: the containers read after it are dropped and will be read again.
    fn rewind(&mut self, offset: usize, kept: Option<Arc<[u8]>>) {
        let later: Vec<Pending> = self.ahead.drain(..).collect();
        self.finished = false;
        match &mut self.source {
            Source::Bytes { at, .. } => *at = offset,
            Source::Stream(streamed) => {
                let mut bytes = kept.map(|kept| kept.to_vec()).unwrap_or_default();
                for pending in later {
                    match pending {
                        Pending::Decoding {
                            streamed: Some(kept),
                            ..
                        } => bytes.extend_from_slice(&kept),
                        Pending::Ready(Ahead::Decoded(decoded)) => bytes
                            .extend_from_slice(&decoded.kept.unwrap_or_else(|| Arc::from(&[][..]))),
                        _ => {}
                    }
                }
                bytes.extend_from_slice(&streamed.buffer);
                streamed.buffer = bytes;
            }
        }
    }

    /// Every record, in file order: the whole-file read the tools do.
    pub fn read_all(
        &mut self,
        reference: &mut dyn ReferenceSource,
    ) -> Result<Vec<BamRecord>, CramError> {
        let mut records = Vec::new();
        while let Some(batch) = self.next_container(reference)? {
            // Held until the caller is done with all of them, so each record's tags are packed
            // into the block they are written as. A record taken a container at a time is not.
            records.extend(batch.into_iter().map(|mut record| {
                record.tags.compact();
                record
            }));
        }
        Ok(records)
    }

    /// `Container.getSAMRecords`, from what the workers decoded: each step's answer is taken in
    /// the order the one-at-a-time reader meets it.
    fn container_records(
        &mut self,
        decoded: Decoded,
        reference: &mut dyn ReferenceSource,
    ) -> Result<Vec<BamRecord>, CramError> {
        match decoded.blocks {
            Err(panic) => std::panic::resume_unwind(panic),
            Ok(Err(error)) => {
                self.rewind(decoded.offset, decoded.kept);
                return Err(error.into());
            }
            Ok(Ok(())) => {}
        }
        let compression = decoded.compression;
        let matrix = SubstitutionMatrix::from_encoded(compression.preservation.substitution_matrix);
        match decoded.readers {
            Some(Err(panic)) => std::panic::resume_unwind(panic),
            Some(Ok(Err(error))) => return Err(error.into()),
            _ => {}
        }
        let mut out = Vec::new();

        for slice in decoded.slices {
            let context = SliceContext {
                reference_context: slice.header.reference_context_id,
                alignment_start: slice.header.alignment_start,
            };
            let blocks = slice.blocks;

            // `deserializeCRAMRecords`, done on a worker.
            let records = match slice.records {
                Err(panic) => std::panic::resume_unwind(panic),
                Ok(records) => records?,
            };

            // `normalizeCRAMRecords`.
            let mut embedded = false;
            if compression.preservation.reference_required {
                if context.reference_context >= 0 {
                    self.region.fetch(
                        &self.header,
                        reference,
                        context.reference_context,
                        slice.header.alignment_start - 1,
                        slice.header.alignment_span,
                    )?;
                    validate_md5(
                        &self.region,
                        slice.header.alignment_span,
                        &slice.header.reference_md5,
                    )?;
                }
            } else if slice.header.embedded_reference_content_id >= 0 {
                if let Some(bases) = blocks
                    .external
                    .get(&slice.header.embedded_reference_content_id)
                {
                    embedded = true;
                    self.region.reference_index = Some(context.reference_context);
                    self.region.bases = bases.clone();
                    self.region.start = slice.header.alignment_start - 1;
                    self.region.length = bases.len() as i32;
                    self.region.valid = true;
                }
            }

            let mut normal = normalize(
                records,
                slice.header.global_record_counter,
                compression.preservation.reference_required
                    && context.is_multi_reference()
                    && !embedded,
                &matrix,
                &mut self.region,
                &self.header,
                reference,
            )?;
            for (record, cigar) in normal.drain(..) {
                out.push(to_bam_record(record, cigar, &self.header)?);
            }
        }
        Ok(out)
    }
}

/// A container whose structure was read, its blocks still compressed: `bytes`, the container's
/// own bytes, holds them at the ranges `deferred` lists.
struct Read {
    container: ContainerWalk,
    deferred: Vec<DeferredBlock>,
    bytes: Arc<[u8]>,
}

/// A container in the window: decoded, or on a worker. A streamed one keeps its bytes, to put
/// back if a container before it has a block that does not decompress.
enum Pending {
    Ready(Ahead),
    Decoding {
        answer: std::sync::mpsc::Receiver<std::thread::Result<Ahead>>,
        streamed: Option<Arc<[u8]>>,
    },
}

/// A container read ahead.
enum Ahead {
    Decoded(Box<Decoded>),
    /// Its structure was refused; `error` is the stream's own failure, where there was one.
    Refused {
        error: Option<CramError>,
    },
}

/// What a worker made of a container, each step's answer kept, a panic included, so that the
/// reader's thread can meet them in order. A step after one that failed is not run.
struct Decoded {
    offset: usize,
    /// A streamed container's bytes, to put back if a block does not decompress.
    kept: Option<Arc<[u8]>>,
    blocks: std::thread::Result<Result<(), FileError>>,
    compression: CompressionHeader,
    readers: Option<std::thread::Result<Result<(), RecordReadError>>>,
    slices: Vec<DecodedSlice>,
}

struct DecodedSlice {
    header: SliceHeader,
    blocks: SliceBlockBytes,
    records: std::thread::Result<Result<Vec<CramRecord>, RecordReadError>>,
}

/// One container's blocks decompressed and its slices' records decoded, as the one-at-a-time
/// reader does them: the blocks in file order, the record readers, then each slice's records.
fn decode_container(read: Read) -> Ahead {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    let Read {
        mut container,
        deferred,
        bytes,
    } = read;
    let compression = container
        .compression_header
        .take()
        .expect("a data container has a compression header");
    let mut decoded = Decoded {
        offset: container.offset,
        kept: None,
        blocks: Ok(Ok(())),
        compression,
        readers: None,
        slices: Vec::new(),
    };

    // `read_container`'s decompression, block by block in its order.
    let contents = catch_unwind(AssertUnwindSafe(|| {
        deferred
            .iter()
            .map(|block| {
                decompress(
                    block.method,
                    &bytes[block.range.clone()],
                    block.uncompressed_size,
                )
            })
            .collect::<Result<Vec<Vec<u8>>, FileError>>()
    }));
    decoded.kept = Some(bytes);
    let contents = match contents {
        Ok(Ok(contents)) => contents.into_iter(),
        Ok(Err(error)) => {
            decoded.blocks = Ok(Err(error));
            return Ahead::Decoded(Box::new(decoded));
        }
        Err(panic) => {
            decoded.blocks = Err(panic);
            return Ahead::Decoded(Box::new(decoded));
        }
    };
    Ahead::Decoded(Box::new(decode_records(decoded, container, contents)))
}

/// A container [`read_container`] read whole, decoded as [`decode_container`] decodes one.
fn decode_walked(mut container: ContainerWalk) -> Decoded {
    let compression = container
        .compression_header
        .take()
        .expect("a data container has a compression header");
    let contents: Vec<Vec<u8>> = container
        .slices
        .iter_mut()
        .flat_map(|slice| {
            slice
                .blocks
                .iter_mut()
                .map(|block| std::mem::take(&mut block.content))
        })
        .collect();
    let decoded = Decoded {
        offset: container.offset,
        kept: None,
        blocks: Ok(Ok(())),
        compression,
        readers: None,
        slices: Vec::new(),
    };
    decode_records(decoded, container, contents.into_iter())
}

/// The record readers, then each slice's records, from the blocks' contents in file order.
fn decode_records(
    mut decoded: Decoded,
    container: ContainerWalk,
    mut contents: impl Iterator<Item = Vec<u8>>,
) -> Decoded {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    let readers = catch_unwind(AssertUnwindSafe(|| {
        RecordReaders::new(&decoded.compression.encodings)
            .map(|readers| readers.with_tags(&decoded.compression))
    }));
    let readers = match readers {
        Ok(Ok(readers)) => {
            decoded.readers = Some(Ok(Ok(())));
            readers
        }
        Ok(Err(error)) => {
            decoded.readers = Some(Ok(Err(error)));
            return decoded;
        }
        Err(panic) => {
            decoded.readers = Some(Err(panic));
            return decoded;
        }
    };

    for slice in container.slices {
        // `SliceWalk::block_bytes`, the contents moved rather than copied.
        let mut blocks = SliceBlockBytes::default();
        for block in slice.blocks {
            let content = contents.next().expect("one content per block");
            match block.content_type {
                crate::block::ContentType::Core => blocks.core = content,
                _ => {
                    blocks.external.insert(block.content_id, content);
                }
            }
        }
        let header = slice.header;
        let records = catch_unwind(AssertUnwindSafe(|| {
            let context = SliceContext {
                reference_context: header.reference_context_id,
                alignment_start: header.alignment_start,
            };
            let mut streams = crate::external_codecs::SliceReadStreams::new(&blocks);
            let mut records = Vec::with_capacity(header.record_count.max(0) as usize);
            let mut previous = header.alignment_start;
            for _ in 0..header.record_count.max(0) {
                let record = read_record(
                    &readers,
                    &decoded.compression,
                    &context,
                    &mut streams,
                    previous,
                )?;
                previous = record.alignment_start;
                records.push(record);
            }
            Ok(records)
        }));
        let failed = !matches!(records, Ok(Ok(_)));
        // Past its records, a slice's blocks are only wanted for an embedded reference: the
        // others go now rather than wait in the window.
        let embedded = header.embedded_reference_content_id;
        blocks.core = Vec::new();
        blocks.external.retain(|&id, _| id == embedded);
        decoded.slices.push(DecodedSlice {
            header,
            blocks,
            records,
        });
        if failed {
            break;
        }
    }
    decoded
}

/// The FILE_HEADER block's content: a little-endian length, then that many bytes of text.
fn header_text(block: &[u8]) -> Result<String, CramError> {
    let length = block
        .get(..4)
        .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(CramError::File(FileError::Truncated))?;
    let text = block
        .get(4..4 + length.max(0) as usize)
        .ok_or(CramError::File(FileError::Truncated))?;
    Ok(latin1(text))
}

/// Bytes read a byte to a character, as `new String(bytes, ISO_8859_1)`; ASCII is copied whole.
fn latin1(bytes: &[u8]) -> String {
    if bytes.is_ascii() {
        // ASCII is UTF-8 as it stands.
        return String::from_utf8(bytes.to_vec()).unwrap();
    }
    bytes.iter().map(|&b| b as char).collect()
}

/// `Slice.validateReferenceBases`, for a single-reference slice whose reference is required.
fn validate_md5(region: &ReferenceRegion, span: i32, expected: &[u8; 16]) -> Result<(), CramError> {
    let span = (span.max(0) as usize).min(region.bases.len());
    let actual: [u8; 16] = Md5::digest(&region.bases[..span]).into();
    if &actual != expected {
        let hex: String = expected.iter().map(|b| format!("{b:02x}")).collect();
        return Err(CramError::Cram(format!(
            "The MD5 for the reference failed to validate against the expected value {hex}. \
             This indicates that the supplied reference is not the one originally used to create the CRAM.."
        )));
    }
    Ok(())
}

/// A raw record and what normalisation adds to it.
struct Normal {
    record: CramRecord,
    /// The cigar the fused restore built, which `toSAMRecord` prefers to rebuilding one.
    cigar: Option<Cigar>,
    sequential_index: i64,
    next: Option<usize>,
    previous: Option<usize>,
    alignment_end: i32,
}

/// `Slice.normalizeCRAMRecords`, after the slice's reference region is in place.
#[allow(clippy::too_many_arguments)]
fn normalize(
    records: Vec<CramRecord>,
    global_record_counter: i64,
    per_record_reference: bool,
    matrix: &SubstitutionMatrix,
    region: &mut ReferenceRegion,
    header: &SamHeader,
    reference: &mut dyn ReferenceSource,
) -> Result<Vec<(CramRecord, Option<Cigar>)>, CramError> {
    let mut normal: Vec<Normal> = records
        .into_iter()
        .enumerate()
        .map(|(i, record)| {
            let end = if record.alignment_start != 0 {
                alignment_end(
                    &record.read_features,
                    record.alignment_start,
                    record.read_length,
                )
            } else {
                0
            };
            Normal {
                record,
                cigar: None,
                sequential_index: global_record_counter + i as i64,
                next: None,
                previous: None,
                alignment_end: end,
            }
        })
        .collect();

    // Mate pairing first.
    for i in 0..normal.len() {
        let flags = normal[i].record.flags;
        if flags.is_read_paired() && !flags.is_detached() && flags.has_mate_downstream() {
            let target = normal[i].sequential_index
                + i64::from(normal[i].record.records_to_next_fragment)
                + 1
                - global_record_counter;
            let target = usize::try_from(target)
                .ok()
                .filter(|&t| t < normal.len())
                .ok_or_else(|| CramError::Other {
                    class: "java.lang.IndexOutOfBoundsException",
                    message: format!("Index {target} out of bounds for length {}", normal.len()),
                })?;
            normal[i].next = Some(target);
            normal[target].previous = Some(i);
        }
    }
    for i in 0..normal.len() {
        if normal[i].previous.is_none() && normal[i].next.is_some() {
            restore_mate_info(&mut normal, i);
        }
    }

    // Generated names, propagated to the neighbours.
    for i in 0..normal.len() {
        if normal[i].record.read_name.is_none() {
            let name = normal[i].sequential_index.to_string();
            if let Some(next) = normal[i].next {
                normal[next].record.read_name = Some(name.clone());
            }
            if let Some(previous) = normal[i].previous {
                normal[previous].record.read_name = Some(name.clone());
            }
            normal[i].record.read_name = Some(name);
        }
    }

    // Bases, the cigar, and MD and NM where the record does not carry its own.
    for item in normal.iter_mut() {
        let record = &mut item.record;
        if record.flags.is_segment_unmapped() {
            continue;
        }
        if per_record_reference && !record.flags.is_unknown_bases() {
            region.fetch(
                header,
                reference,
                record.reference_index,
                record.alignment_start - 1,
                item.alignment_end - record.alignment_start + 1,
            )?;
        }
        // htslib's `cF` tag, written by `embed_ref=2`, says which of the two not to generate.
        let mut suppress_md = false;
        let mut suppress_nm = false;
        if let Some(i) = record
            .tags
            .iter()
            .rposition(|(id, _)| id[0] == b'c' && id[1] == b'F')
        {
            let (id, bytes) = record.tags.remove(i);
            let cf = match tag_value(id[2], &bytes) {
                Ok(TagValue::Int(v)) => v as i32,
                _ => 0,
            };
            suppress_md = cf & 1 != 0;
            suppress_nm = cf & 2 != 0;
        }
        let has = |name: &[u8; 2]| {
            record
                .tags
                .iter()
                .any(|(id, _)| id[0] == name[0] && id[1] == name[1])
        };
        let need_md = !has(b"MD") && !suppress_md;
        let need_nm = !has(b"NM") && !suppress_nm;
        let compute = (need_md || need_nm) && record.read_length > 0 && region.valid;

        let result = restore_bases_and_tags(
            &record.read_features,
            record.flags.is_unknown_bases(),
            record.alignment_start,
            record.read_length,
            region.valid.then_some(region.bases.as_slice()),
            region.start,
            matrix,
            compute,
        )
        .map_err(|error| CramError::Other {
            class: error.java_exception(),
            message: error.message(),
        })?;
        record.read_bases = result.read_bases;
        item.cigar = Some(result.cigar);
        if compute {
            if need_md {
                if let Some(md) = result.md {
                    let mut bytes = md.into_bytes();
                    bytes.push(0);
                    record.tags.push((*b"MDZ", bytes));
                }
            }
            if need_nm {
                if let Some(nm) = result.nm.filter(|&n| n >= 0) {
                    record.tags.push(integer_tag(*b"NM", nm));
                }
            }
        }
    }

    // Scores.
    for item in normal.iter_mut() {
        resolve_quality_scores(&mut item.record);
    }

    Ok(normal.into_iter().map(|n| (n.record, n.cigar)).collect())
}

/// `CRAMCompressionRecord.restoreMateInfo`, from the first segment of a chain.
fn restore_mate_info(normal: &mut [Normal], first: usize) {
    let mut current = first;
    while let Some(next) = normal[current].next {
        set_next_mate(normal, current, next);
        current = next;
    }
    let last = current;
    set_next_mate(normal, last, first);

    let template_length = compute_insert_size(&normal[first], &normal[last]);
    normal[first].record.template_size = template_length;
    normal[last].record.template_size = template_length.wrapping_neg();
}

/// `setNextMate`.
fn set_next_mate(normal: &mut [Normal], of: usize, next: usize) {
    let (start, unmapped, negative, reference) = {
        let n = &normal[next].record;
        (
            n.alignment_start,
            n.flags.is_segment_unmapped(),
            n.flags.is_negative_strand(),
            n.reference_index,
        )
    };
    let record = &mut normal[of].record;
    record.mate_alignment_start = start;
    set_bit(&mut record.flags.mate, MF_MATE_UNMAPPED, unmapped);
    set_bit(&mut record.flags.mate, MF_MATE_NEG_STRAND, negative);
    record.mate_reference_index = reference;
    if reference == -1 {
        record.mate_alignment_start = 0;
    }
}

fn set_bit(word: &mut i32, bit: i32, on: bool) {
    if on {
        *word |= bit;
    } else {
        *word &= !bit;
    }
}

/// `CRAMCompressionRecord.computeInsertSize` at htsjdk 5.0.0, which is htslib's: leftmost
/// mapped base to rightmost across both mates, positive for the leftmost read and ties broken by
/// first-of-pair.
fn compute_insert_size(first: &Normal, second: &Normal) -> i32 {
    let (a, b) = (&first.record, &second.record);
    if a.flags.is_segment_unmapped()
        || b.flags.is_segment_unmapped()
        || a.reference_index != b.reference_index
    {
        return 0;
    }
    let left = a.alignment_start.min(b.alignment_start);
    let right = first.alignment_end.max(second.alignment_end);
    let magnitude = right.wrapping_sub(left).wrapping_add(1);
    if a.alignment_start < b.alignment_start {
        return magnitude;
    }
    if a.alignment_start > b.alignment_start {
        return magnitude.wrapping_neg();
    }
    if a.flags.is_first_segment() {
        return magnitude;
    }
    magnitude.wrapping_neg()
}

/// A tag written as `ReadTag.deriveTypeFromValue` types an integer: the smallest type that holds
/// it, signed before unsigned at each width.
fn integer_tag(name: [u8; 2], value: i32) -> ([u8; 3], Vec<u8>) {
    let v = i64::from(value);
    let (kind, bytes) = if v > 0xFFFF {
        (b'i', value.to_le_bytes().to_vec())
    } else if v > i64::from(i16::MAX) {
        (b'S', (value as u16).to_le_bytes().to_vec())
    } else if v > 0xFF {
        (b's', (value as i16).to_le_bytes().to_vec())
    } else if v > i64::from(i8::MAX) {
        (b'C', vec![value as u8])
    } else if v >= i64::from(i8::MIN) {
        (b'c', vec![value as i8 as u8])
    } else if v >= i64::from(i16::MIN) {
        (b's', (value as i16).to_le_bytes().to_vec())
    } else {
        (b'i', value.to_le_bytes().to_vec())
    };
    ([name[0], name[1], kind], bytes)
}

/// `resolveQualityScores`.
fn resolve_quality_scores(record: &mut CramRecord) {
    let length = record.read_length.max(0) as usize;
    if !record.flags.is_force_preserve_quality_scores() {
        let mut missing = true;
        let mut scores = vec![DEFAULT_QUALITY_SCORE; length];
        for feature in &record.read_features {
            match feature {
                ReadFeature::BaseQualityScore { position, quality } => {
                    put(&mut scores, *position - 1, *quality as u8);
                    missing = false;
                }
                ReadFeature::Scores {
                    position,
                    scores: run,
                } => {
                    for (offset, score) in run.iter().enumerate() {
                        put(&mut scores, *position - 1 + offset as i32, *score);
                    }
                    missing = false;
                }
                ReadFeature::ReadBase {
                    position, quality, ..
                } => {
                    put(&mut scores, *position - 1, *quality as u8);
                    missing = false;
                }
                _ => {}
            }
        }
        record.quality_scores = if missing { Vec::new() } else { scores };
    } else {
        let mut missing = 0;
        for score in record.quality_scores.iter_mut() {
            if *score == MISSING_QUALITY_SCORE {
                *score = DEFAULT_QUALITY_SCORE;
                missing += 1;
            }
        }
        if missing == record.quality_scores.len() {
            record.quality_scores = Vec::new();
        }
    }
}

fn put(scores: &mut [u8], at: i32, value: u8) {
    if let Some(slot) = usize::try_from(at).ok().and_then(|i| scores.get_mut(i)) {
        *slot = value;
    }
}

/// `toSAMRecord`.
fn to_bam_record(
    record: CramRecord,
    cigar: Option<Cigar>,
    header: &SamHeader,
) -> Result<BamRecord, CramError> {
    let flags = record.flags;
    let mut bam_flags: u16 = 0;
    let mut set = |on: bool, bit: u16| {
        if on {
            bam_flags |= bit;
        }
    };
    let paired = flags.is_read_paired();
    set(paired, 0x1);
    set(flags.bam & 0x2 != 0, 0x2);
    set(flags.is_segment_unmapped(), 0x4);
    set(flags.is_negative_strand(), 0x10);
    set(flags.is_first_segment(), 0x40);
    set(flags.is_last_segment(), 0x80);
    set(flags.is_secondary_alignment(), 0x100);
    set(flags.bam & 0x200 != 0, 0x200);
    set(flags.bam & 0x400 != 0, 0x400);
    set(flags.bam & 0x800 != 0, 0x800);

    let mut out = BamRecord {
        read_name: record.read_name.unwrap_or_default(),
        ..BamRecord::default()
    };
    if record.reference_index == -1 {
        out.reference_index = -1;
        out.alignment_start = 0;
        // `SAMRecord.NO_MAPPING_QUALITY`, which is 0; 255 is the unknown one.
        out.mapping_quality = 0;
    } else {
        out.reference_index = record.reference_index;
        out.alignment_start = record.alignment_start;
        out.mapping_quality = record.mapping_quality as u8;
    }
    out.cigar = if flags.is_segment_unmapped() {
        Cigar::default()
    } else {
        cigar.unwrap_or_else(|| {
            crate::read_features::cigar_for_read_features(&record.read_features, record.read_length)
        })
    };
    if paired {
        out.mate_reference_index = record.mate_reference_index;
        out.mate_alignment_start = record.mate_alignment_start.max(0);
        if record.mate_alignment_start <= 0 {
            out.mate_alignment_start = 0;
        }
        if flags.mate & MF_MATE_NEG_STRAND != 0 {
            bam_flags |= 0x20;
        }
        if flags.mate & MF_MATE_UNMAPPED != 0 {
            bam_flags |= 0x8;
        }
    } else {
        out.mate_reference_index = -1;
        out.mate_alignment_start = 0;
    }
    out.flags = bam_flags;
    out.inferred_insert_size = record.template_size;
    out.read_bases = record.read_bases;
    out.base_qualities = record.quality_scores;

    let mut tags = Tags::new();
    for (id, bytes) in &record.tags {
        let value = tag_value(id[2], bytes).map_err(|message| CramError::Other {
            class: "htsjdk.samtools.SAMFormatException",
            message,
        })?;
        tags.insert(Tag::new(&[id[0], id[1]]), value);
    }
    if record.read_group_id != NO_READGROUP_ID {
        let group = usize::try_from(record.read_group_id)
            .ok()
            .and_then(|i| header.read_groups.get(i))
            .ok_or_else(|| CramError::Other {
                class: "java.lang.IndexOutOfBoundsException",
                message: format!(
                    "Index {} out of bounds for length {}",
                    record.read_group_id,
                    header.read_groups.len()
                ),
            })?;
        tags.insert(Tag::new(b"RG"), TagValue::Str(group.id.clone()));
    }
    out.tags = tags;
    Ok(out)
}

/// `ReadTag.readSingleValue`, then what `setAttribute` keeps of it: an array's unsigned flag is
/// lost, because `setAttribute(tag, byte[])` stores a signed array.
fn tag_value(kind: u8, bytes: &[u8]) -> Result<TagValue, String> {
    let int = |n: usize| -> Result<&[u8], String> {
        bytes
            .get(..n)
            .ok_or_else(|| "java.nio.BufferUnderflowException".to_string())
    };
    Ok(match kind {
        b'Z' => {
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            TagValue::Str(latin1(&bytes[..end]))
        }
        b'A' => TagValue::Char(*int(1)?.first().unwrap()),
        b'I' => {
            let b = int(4)?;
            TagValue::Int(i64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
        }
        b'i' => {
            let b = int(4)?;
            TagValue::Int(i64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])))
        }
        b's' => {
            let b = int(2)?;
            TagValue::Int(i64::from(i16::from_le_bytes([b[0], b[1]])))
        }
        b'S' => {
            let b = int(2)?;
            TagValue::Int(i64::from(u16::from_le_bytes([b[0], b[1]])))
        }
        b'c' => TagValue::Int(i64::from(int(1)?[0] as i8)),
        b'C' => TagValue::Int(i64::from(int(1)?[0])),
        b'f' => {
            let b = int(4)?;
            TagValue::Float(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        }
        b'H' => {
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            let hex = &bytes[..end];
            let mut values = Vec::with_capacity(hex.len() / 2);
            for pair in hex.chunks(2) {
                let text = std::str::from_utf8(pair).map_err(|e| e.to_string())?;
                values.push(u8::from_str_radix(text, 16).map_err(|e| e.to_string())? as i8);
            }
            TagValue::ByteArray {
                values,
                unsigned: false,
            }
        }
        b'B' => {
            let kind = *int(1)?.first().unwrap();
            let count = {
                let b = bytes.get(1..5).ok_or("java.nio.BufferUnderflowException")?;
                i32::from_le_bytes([b[0], b[1], b[2], b[3]]).max(0) as usize
            };
            let body = &bytes[5..];
            let need = |width: usize| -> Result<&[u8], String> {
                body.get(..count * width)
                    .ok_or_else(|| "java.nio.BufferUnderflowException".to_string())
            };
            match kind.to_ascii_lowercase() {
                b'c' => TagValue::ByteArray {
                    values: need(1)?.iter().map(|&b| b as i8).collect(),
                    unsigned: false,
                },
                b's' => TagValue::ShortArray {
                    values: need(2)?
                        .chunks(2)
                        .map(|b| i16::from_le_bytes([b[0], b[1]]))
                        .collect(),
                    unsigned: false,
                },
                b'i' => TagValue::IntArray {
                    values: need(4)?
                        .chunks(4)
                        .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                        .collect(),
                    unsigned: false,
                },
                b'f' => TagValue::FloatArray(
                    need(4)?
                        .chunks(4)
                        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                        .collect(),
                ),
                other => return Err(format!("Unrecognized tag array type: {}", other as char)),
            }
        }
        other => return Err(format!("Unrecognized tag type: {}", other as char)),
    })
}

#[cfg(test)]
mod fasta_reference_tests {
    use super::{FastaReference, ReferenceSource};

    /// Windows, whole sequences and evictions answer as the whole sequence, uppercased, sliced:
    /// over a sequence longer than a window and two short ones, requests alternating between them,
    /// under budgets that keep everything, one window, or nothing but the last.
    #[test]
    fn every_region_is_the_whole_sequence_s() {
        let dir = std::env::temp_dir().join(format!("fasta-reference-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut state = 99u64;
        let mut next = move |bound: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % bound
        };
        let sizes = [
            ("long", FastaReference::WINDOW * 5 / 2 + 7),
            ("a", 3001),
            ("b", 59),
        ];
        let (mut fasta, mut fai, mut whole) = (Vec::new(), String::new(), Vec::new());
        for (name, size) in sizes {
            fasta.extend_from_slice(format!(">{name}\n").as_bytes());
            let location = fasta.len();
            let bases: Vec<u8> = (0..size)
                .map(|_| b"ACGTNacgtn"[next(10) as usize])
                .collect();
            for line in bases.chunks(60) {
                fasta.extend_from_slice(line);
                fasta.push(b'\n');
            }
            fai.push_str(&format!("{name}\t{size}\t{location}\t60\t61\n"));
            whole.push((name, bases.to_ascii_uppercase()));
        }
        let path = dir.join("ref.fa");
        std::fs::write(&path, &fasta).unwrap();
        std::fs::write(dir.join("ref.fa.fai"), fai).unwrap();

        for budget in [usize::MAX, FastaReference::WINDOW, 0] {
            let mut reference = FastaReference::open(&path).with_budget(budget);
            for i in 0..400 {
                let (name, bases) = &whole[next(3) as usize];
                let start = next(bases.len() as u64 + 10) as usize;
                let length = next(if i % 7 == 0 {
                    3 * FastaReference::WINDOW as u64
                } else {
                    5000
                }) as usize;
                let end = bases.len().min(start + length).max(start.min(bases.len()));
                let want = bases[start.min(bases.len())..end].to_vec();
                assert_eq!(
                    reference.region_bases(name, start, length),
                    Some((want, bases.len())),
                    "{name} {start} {length}, budget {budget}"
                );
                if i % 50 == 0 {
                    assert_eq!(
                        reference.sequence_bases(name).unwrap().as_slice(),
                        &bases[..]
                    );
                }
            }
            assert_eq!(reference.region_bases("missing", 0, 10), None);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
