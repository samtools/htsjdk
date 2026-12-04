//! The BAM file reader.
//!
//! Ported from `htsjdk.samtools.BAMFileReader.readHeader` and its record iteration, the inverse
//! of [`crate::writer`].
//!
//! One thing here is a decision rather than a transcription, and it is worth naming because a
//! reader is where fidelity is easy to over-claim. A BAM carries its sequence dictionary
//! **twice**: once inside the SAM text header and once in the binary block after it. htsjdk
//! reads the binary one and uses the text one for everything else, and it does **not** check
//! that they agree. So a file whose two dictionaries disagree is accepted, and which one a
//! consumer sees depends on which accessor it calls. This port reproduces that rather than
//! validating, and surfaces both so a caller can compare them if it wants to.

use crate::header::{Attributes, ProgramRecord, ReadGroup, SamHeader, SequenceRecord};
use crate::record::{BamRecord, DecodeError};
use crate::writer::BAM_MAGIC;

/// Why a BAM could not be read.
#[derive(Debug, Clone, PartialEq)]
pub enum ReadError {
    /// The first four bytes are not `BAM\1`.
    NotABam([u8; 4]),
    Truncated {
        need: usize,
        have: usize,
    },
    /// A length field that cannot be honoured.
    BadLength(i32),
    Record(DecodeError),
}

/// A BAM's header, as it is actually stored: the text, and the binary dictionary separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BamHeader {
    /// The `@`-prefixed SAM text, parsed.
    pub text: SamHeader,
    /// The binary sequence dictionary, which htsjdk reads and never reconciles with the text.
    pub binary_sequences: Vec<(String, i32)>,
    /// The raw header text, kept so a writer can reproduce it byte for byte without
    /// re-encoding through the parser.
    pub raw_text: String,
}

/// Reads a decompressed BAM stream.
#[derive(Debug)]
pub struct BamReader<'a> {
    data: &'a [u8],
    pos: usize,
    pub header: BamHeader,
    /// Set by [`BamReader::with_empty_blocks`]: how many records 5.0.0 hands out before it stops,
    /// and the error it then throws, if it throws one.
    stop: Option<(usize, Option<ReadError>)>,
    yielded: usize,
}

impl<'a> BamReader<'a> {
    /// `BAMFileReader.readHeader`.
    pub fn new(data: &'a [u8]) -> Result<Self, ReadError> {
        let need = |p: usize, n: usize, have: usize| -> Result<(), ReadError> {
            if p + n > have {
                Err(ReadError::Truncated { need: p + n, have })
            } else {
                Ok(())
            }
        };
        need(0, 4, data.len())?;
        if data[0..4] != BAM_MAGIC {
            return Err(ReadError::NotABam([data[0], data[1], data[2], data[3]]));
        }

        need(4, 4, data.len())?;
        let text_len = i32::from_le_bytes(data[4..8].try_into().unwrap());
        if text_len < 0 {
            return Err(ReadError::BadLength(text_len));
        }
        let text_len = text_len as usize;
        need(8, text_len, data.len())?;
        // One byte per UTF-16 unit on the way out, so one char per byte on the way back.
        let raw_text: String = data[8..8 + text_len].iter().map(|&b| b as char).collect();
        let mut p = 8 + text_len;

        need(p, 4, data.len())?;
        let n_ref = i32::from_le_bytes(data[p..p + 4].try_into().unwrap());
        if n_ref < 0 {
            return Err(ReadError::BadLength(n_ref));
        }
        p += 4;

        let mut binary_sequences = Vec::with_capacity(n_ref as usize);
        for _ in 0..n_ref {
            need(p, 4, data.len())?;
            let name_len = i32::from_le_bytes(data[p..p + 4].try_into().unwrap());
            if name_len < 1 {
                return Err(ReadError::BadLength(name_len));
            }
            let name_len = name_len as usize;
            p += 4;
            need(p, name_len + 4, data.len())?;
            // The stored length includes the terminator, which is not part of the name.
            let name: String = data[p..p + name_len - 1]
                .iter()
                .map(|&b| b as char)
                .collect();
            p += name_len;
            let len = i32::from_le_bytes(data[p..p + 4].try_into().unwrap());
            p += 4;
            binary_sequences.push((name, len));
        }

        Ok(BamReader {
            data,
            pos: p,
            header: BamHeader {
                text: parse_header_text(&raw_text),
                binary_sequences,
                raw_text,
            },
            stop: None,
            yielded: 0,
        })
    }

    /// [`BamReader::new`], reading the way htsjdk 5.0.0's `SamReader` reads a BAM file whose
    /// BGZF stream has empty blocks before its end; `runs` is
    /// [`htsjdk_bgzf::empty_block_runs`] of the compressed file `data` was inflated from.
    ///
    /// 5.0.0 reads each header and record field with its own `read` call (see
    /// [`htsjdk_bgzf::EmptyBlocks`]). So an empty block inside a field is invisible, two in a row
    /// inside one end it early, and one where a call starts ends it there. Where a record's
    /// length is read that ends the records silently; anywhere else it is a premature EOF, and
    /// the iterator, which reads a record ahead, throws it without handing out the record
    /// before. The seek to the first record reads past one empty block there, and refuses two
    /// unless they end the file.
    pub fn with_empty_blocks(
        data: &'a [u8],
        runs: &[htsjdk_bgzf::EmptyBlocks],
    ) -> Result<Self, ReadError> {
        // A call reading [from, to) gets -1 from 5.0.0.
        let fails = |from: usize, to: usize| htsjdk_bgzf::read_fully_ends_early(runs, from, to);
        let eof = |from: usize, to: usize| ReadError::Truncated {
            need: to,
            have: from,
        };
        let int_at = |p: usize| {
            data.get(p..p + 4)
                .map_or(0, |b| i32::from_le_bytes(b.try_into().unwrap()))
        };

        // `BAMFileReader.readHeader`'s calls, in order.
        let text_len = int_at(4).max(0) as usize;
        let mut calls = vec![(0, 4), (4, 8), (8, 8 + text_len)];
        let mut p = 8 + text_len;
        calls.push((p, p + 4));
        let n_ref = int_at(p).max(0);
        p += 4;
        for _ in 0..n_ref {
            let n = int_at(p).max(1) as usize;
            calls.extend([(p, p + 4), (p + 4, p + 3 + n), (p + 3 + n, p + 4 + n)]);
            calls.push((p + 4 + n, p + 8 + n));
            p += 8 + n;
            if p > data.len() {
                break;
            }
        }
        if let Some(&(from, to)) = calls.iter().find(|&&(from, to)| fails(from, to)) {
            return Err(eof(from, to));
        }
        let mut reader = Self::new(data)?;
        let start = reader.pos;

        // `seek(mFirstRecordPointer)`: past one empty block, and two only into the end of file.
        if let Some(run) = runs.iter().find(|r| r.offset == start) {
            if run.count >= 2 {
                reader.stop = Some((
                    0,
                    (!(run.last && run.count <= 3)).then(|| eof(start, start + 4)),
                ));
                return Ok(reader);
            }
        }
        let fails_after_seek = |from: usize, to: usize| {
            if from == start {
                runs.iter()
                    .any(|r| r.offset > from && r.offset < to && r.count >= 2)
            } else {
                fails(from, to)
            }
        };

        const FIELDS: [usize; 12] = [4, 8, 12, 13, 14, 16, 18, 20, 24, 28, 32, 36];
        let mut at = start;
        let mut records = 0usize;
        while at < data.len() {
            if fails_after_seek(at, at + 4) {
                reader.stop = Some((records, None));
                break;
            }
            let end = at + 4 + int_at(at).max(0) as usize;
            let mut from = at + 4;
            let mut failed = None;
            for to in FIELDS[1..].iter().map(|f| at + f).chain([end]) {
                if fails_after_seek(from, to) {
                    failed = Some(eof(from, to));
                    break;
                }
                from = to;
            }
            if failed.is_some() {
                reader.stop = Some((records.saturating_sub(1), failed));
                break;
            }
            at = end;
            records += 1;
        }
        Ok(reader)
    }

    /// Byte offset where the records begin.
    pub fn records_start(&self) -> usize {
        self.pos
    }
}

impl Iterator for BamReader<'_> {
    type Item = Result<BamRecord, ReadError>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some((visible, error)) = &mut self.stop {
            if self.yielded >= *visible {
                self.pos = self.data.len();
                return error.take().map(Err);
            }
        }
        if self.pos >= self.data.len() {
            return None;
        }
        match BamRecord::decode(&self.data[self.pos..]) {
            Ok(None) => None,
            Ok(Some((record, used))) => {
                self.pos += used;
                self.yielded += 1;
                Some(Ok(record))
            }
            Err(e) => {
                // Stop rather than spin on the same bad bytes.
                self.pos = self.data.len();
                Some(Err(ReadError::Record(e)))
            }
        }
    }
}

/// A failure of [`BamStreamReader`]: the input itself, or what [`BamReader`] would report.
#[derive(Debug)]
pub enum BamStreamError {
    Io(std::io::Error),
    Read(ReadError),
}

impl From<std::io::Error> for BamStreamError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// [`BamReader`] over a decompressed stream rather than a whole file in memory: the header,
/// then one record at a time, decoded as [`BamReader`] decodes them, so that only the header,
/// the current record and the one after it are held.
///
/// Wrap a `.bam` in `htsjdk_bgzf::BgzfReader`, or open a file with
/// [`BamStreamReader::from_file`]. Each header and record field is read as `BAMFileReader` and
/// `BAMRecordCodec` read it, one `BinaryCodec.readBytes` each, and the iterator decodes a record
/// ahead, as `BAMFileIterator` does, so where 5.0.0 meets an empty BGZF block the records end, or
/// fail, where its do (suite `bam-empty-block`).
#[derive(Debug)]
pub struct BamStreamReader<R> {
    pub(crate) input: R,
    /// The record being read.
    buf: Vec<u8>,
    /// The record after the one handed out, once the first is read.
    ahead: Option<Option<Result<BamRecord, BamStreamError>>>,
    failed: bool,
    pub header: BamHeader,
}

/// The fields of a record after its length, as `BAMRecordCodec.decode` reads them: the offsets
/// where each read ends, from the record's first byte.
const RECORD_FIELDS: [usize; 11] = [8, 12, 13, 14, 16, 18, 20, 24, 28, 32, 36];

impl<R: std::io::BufRead> BamStreamReader<R> {
    /// `BAMFileReader.readHeader`, refusing what [`BamReader::new`] refuses.
    pub fn new(mut input: R) -> Result<Self, BamStreamError> {
        let mut buf = Vec::new();
        let int = |buf: &[u8], at: usize| {
            buf.get(at..at + 4)
                .map_or(0, |b| i32::from_le_bytes(b.try_into().unwrap()))
        };
        // `BAMFileReader.readHeader`'s reads, in order; a short one leaves the rest to
        // `BamReader::new`'s refusal of what was read.
        let mut complete =
            read_field(&mut input, &mut buf, 4)? == 4 && read_field(&mut input, &mut buf, 4)? == 4;
        if complete {
            let text = int(&buf, 4).max(0) as usize;
            complete = read_field(&mut input, &mut buf, text)? == text
                && read_field(&mut input, &mut buf, 4)? == 4;
        }
        if complete {
            let references = int(&buf, buf.len() - 4).max(0);
            for _ in 0..references {
                if read_field(&mut input, &mut buf, 4)? != 4 {
                    break;
                }
                let name = int(&buf, buf.len() - 4).max(1) as usize;
                if read_field(&mut input, &mut buf, name - 1)? != name - 1
                    || read_field(&mut input, &mut buf, 1)? != 1
                    || read_field(&mut input, &mut buf, 4)? != 4
                {
                    break;
                }
            }
        }
        let reader = BamReader::new(&buf).map_err(BamStreamError::Read)?;
        Ok(Self {
            input,
            buf: Vec::new(),
            ahead: None,
            failed: false,
            header: reader.header,
        })
    }

    /// `BAMRecordCodec.decode`: `None` where the record's length cannot be read whole.
    pub(crate) fn read_record(&mut self) -> Option<Result<BamRecord, BamStreamError>> {
        match self.read_bytes()? {
            Ok(()) => match BamRecord::decode(&self.buf) {
                Ok(None) => None,
                Ok(Some((record, _))) => Some(Ok(record)),
                Err(e) => Some(Err(BamStreamError::Read(ReadError::Record(e)))),
            },
            Err(error) => Some(Err(error)),
        }
    }

    /// [`Self::read_record`] decoded into `record`.
    fn read_record_into(&mut self, record: &mut BamRecord) -> Option<Result<(), BamStreamError>> {
        match self.read_bytes()? {
            Ok(()) => match record.decode_into(&self.buf) {
                Ok(None) => None,
                Ok(Some(_)) => Some(Ok(())),
                Err(e) => Some(Err(BamStreamError::Read(ReadError::Record(e)))),
            },
            Err(error) => Some(Err(error)),
        }
    }

    /// The next record's bytes into `buf`, as `BAMRecordCodec.decode` reads them: `None` where its
    /// length cannot be read whole.
    fn read_bytes(&mut self) -> Option<Result<(), BamStreamError>> {
        self.buf.clear();
        match read_field(&mut self.input, &mut self.buf, 4) {
            Err(error) => return Some(Err(error.into())),
            Ok(4) => {}
            Ok(_) => return None,
        }
        let length = i32::from_le_bytes(self.buf[..4].try_into().unwrap());
        // Shorter than the fixed fields is refused before any is read, by `decode` below.
        if length >= 32 {
            let end = 4 + length as usize;
            // A record whole in the block at hand meets no block boundary, so its fields' reads
            // are one copy.
            match self.input.fill_buf() {
                Err(error) => return Some(Err(error.into())),
                Ok(at_hand) if at_hand.len() >= end - 4 => {
                    self.buf.extend_from_slice(&at_hand[..end - 4]);
                    self.input.consume(end - 4);
                    return Some(Ok(()));
                }
                // That was the first field's read finding nothing: it ends there.
                Ok([]) => return Some(Ok(())),
                Ok(_) => {}
            }
            let mut from = 4;
            for to in RECORD_FIELDS.into_iter().chain([end]) {
                match read_field(&mut self.input, &mut self.buf, to - from) {
                    Err(error) => return Some(Err(error.into())),
                    Ok(n) if n < to - from => break,
                    Ok(_) => from = to,
                }
            }
        }
        Some(Ok(()))
    }
}

impl<S: std::io::Read + std::io::Seek> BamStreamReader<htsjdk_bgzf::BgzfReader<S>> {
    /// [`Self::new`] on a file, as `SamReaderFactory` opens one: the iterator then seeks to the
    /// first record's pointer, which reads past an empty block there, as `BAMFileReader` does.
    pub fn from_file(input: htsjdk_bgzf::BgzfReader<S>) -> Result<Self, BamStreamError> {
        let mut reader = Self::new(input)?;
        let first = reader.input.virtual_pos();
        reader
            .input
            .seek_virtual(first)
            .map_err(|e| BamStreamError::Io(e.into()))?;
        Ok(reader)
    }
}

/// `BinaryCodec.readBytes` of `n` bytes, appended to `buf`: its `read` calls, each copying until
/// `n` is reached or `input` has nothing at hand, and the first that finds nothing ending it.
/// Answers how many bytes landed, `n` unless the input ended first.
fn read_field(
    input: &mut impl std::io::BufRead,
    buf: &mut Vec<u8>,
    n: usize,
) -> std::io::Result<usize> {
    let mut got = 0;
    while got < n {
        let mut this_call = 0;
        while got < n {
            let at_hand = input.fill_buf()?;
            if at_hand.is_empty() {
                break;
            }
            let k = at_hand.len().min(n - got);
            buf.extend_from_slice(&at_hand[..k]);
            input.consume(k);
            got += k;
            this_call += k;
        }
        if this_call == 0 {
            break;
        }
    }
    Ok(got)
}

impl<R: std::io::BufRead> BamStreamReader<R> {
    /// The next record into `record`, as [`Iterator::next`] hands it out, reusing the
    /// allocations of the record it held: a reader that looks at one record at a time and then the
    /// next allocates only each record's tags. `record` itself is decoded into on the call after,
    /// so what it held is gone.
    pub fn read_into(&mut self, record: &mut BamRecord) -> Option<Result<(), BamStreamError>> {
        if self.failed {
            return None;
        }
        // The record read ahead changes places with `record`, whose allocations then hold the one
        // after it.
        let mut after = match self.ahead.take() {
            Some(None) => return None,
            Some(Some(Err(error))) => {
                self.failed = true;
                return Some(Err(error));
            }
            Some(Some(Ok(mut ahead))) => {
                std::mem::swap(record, &mut ahead);
                ahead
            }
            None => {
                if let Err(error) = self.read_record_into(record)? {
                    self.failed = true;
                    return Some(Err(error));
                }
                BamRecord::default()
            }
        };
        // `BAMFileIterator.next` reads the one after before handing this one out, and throws its
        // failure in this one's place.
        match self.read_record_into(&mut after) {
            None => self.ahead = Some(None),
            Some(Ok(())) => self.ahead = Some(Some(Ok(after))),
            Some(Err(error)) => {
                self.failed = true;
                return Some(Err(error));
            }
        }
        Some(Ok(()))
    }
}

impl<R: std::io::BufRead> Iterator for BamStreamReader<R> {
    type Item = Result<BamRecord, BamStreamError>;

    /// `BAMFileIterator.next`: the record read ahead, once the one after it is read; a failure
    /// there is thrown in its place.
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        let current = match self.ahead.take() {
            Some(ahead) => ahead,
            None => self.read_record(),
        };
        match current {
            None => None,
            Some(Err(error)) => {
                self.failed = true;
                Some(Err(error))
            }
            Some(Ok(record)) => {
                let next = self.read_record();
                if let Some(Err(error)) = next {
                    self.failed = true;
                    return Some(Err(error));
                }
                self.ahead = Some(next);
                Some(Ok(record))
            }
        }
    }
}

/// `SAMTextHeaderCodec.parseHeaderRecord`, reduced to what a well-formed header needs.
///
/// Unknown `@` line types are dropped rather than rejected, which is what htsjdk does at
/// default stringency. Attribute order is preserved, because it is the write order; see
/// decision 0009.
pub fn parse_header_text(text: &str) -> SamHeader {
    let mut header = SamHeader {
        attributes: Attributes::new(),
        sequences: Vec::new(),
        read_groups: Vec::new(),
        programs: Vec::new(),
        comments: Vec::new(),
    };

    for line in text.lines() {
        if !line.starts_with('@') {
            continue;
        }
        let mut fields = line.split('\t');
        let kind = fields.next().unwrap_or("");
        // A `@CO` line is free text after the tab, not tag:value pairs.
        if kind == "@CO" {
            header.comments.push(line.to_string());
            continue;
        }
        let pairs: Vec<(&str, &str)> = fields.filter_map(|f| f.split_once(':')).collect();
        let take = |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);

        match kind {
            "@HD" => {
                for (k, v) in &pairs {
                    header.attributes.set(k, v);
                }
            }
            "@SQ" => {
                let name = take("SN").unwrap_or("").to_string();
                let length = take("LN").and_then(|v| v.parse().ok()).unwrap_or(0);
                let mut seq = SequenceRecord::new(&name, length);
                for (k, v) in &pairs {
                    if *k != "SN" && *k != "LN" {
                        seq.attributes.set(k, v);
                    }
                }
                header.sequences.push(seq);
            }
            "@RG" => {
                let mut rg = ReadGroup::new(take("ID").unwrap_or(""));
                for (k, v) in &pairs {
                    if *k == "DT" {
                        // `parseRGLine` stores `decodeDate(DT).toString()`, a UTC ISO 8601 date.
                        let date = crate::iso8601_date::normalize(v);
                        rg.attributes.set(k, date.as_deref().unwrap_or(v));
                    } else if *k != "ID" {
                        rg.attributes.set(k, v);
                    }
                }
                header.read_groups.push(rg);
            }
            "@PG" => {
                let mut pg = ProgramRecord::new(take("ID").unwrap_or(""));
                for (k, v) in &pairs {
                    if *k != "ID" {
                        pg.attributes.set(k, v);
                    }
                }
                header.programs.push(pg);
            }
            _ => {}
        }
    }
    header
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cigar::{Cigar, CigarElement, Op};
    use crate::writer::BamWriter;

    fn sample() -> (SamHeader, Vec<BamRecord>) {
        let mut h = SamHeader::new();
        h.set_sort_order("coordinate");
        let mut s = SequenceRecord::new("chr1", 250_000_000);
        s.attributes.set("AS", "GRCh38");
        h.sequences.push(s);
        h.sequences.push(SequenceRecord::new("chr2", 200_000_000));
        let mut rg = ReadGroup::new("rg1");
        rg.attributes.set("SM", "sample1");
        rg.attributes.set("PL", "ILLUMINA");
        h.read_groups.push(rg);
        h.add_comment("a comment");

        let records: Vec<BamRecord> = (0..200)
            .map(|i| BamRecord {
                read_name: format!("read{i}"),
                flags: 0,
                reference_index: 0,
                alignment_start: 100 + i * 13,
                mapping_quality: 60,
                cigar: Cigar::new(vec![CigarElement {
                    length: 10,
                    op: Op::M,
                }]),
                mate_reference_index: -1,
                mate_alignment_start: 0,
                inferred_insert_size: 0,
                read_bases: b"ACGTACGTAC".to_vec(),
                base_qualities: vec![30; 10],
                tags: Default::default(),
                sam_text: None,
            })
            .collect();
        (h, records)
    }

    fn write(h: &SamHeader, records: &[BamRecord]) -> Vec<u8> {
        let mut w = BamWriter::new(Vec::new(), h).unwrap();
        for r in records {
            w.write(r).unwrap();
        }
        htsjdk_bgzf::decompress_all(&w.finish().unwrap()).unwrap()
    }

    #[test]
    fn a_written_file_reads_back_identically() {
        let (h, records) = sample();
        let bytes = write(&h, &records);
        let reader = BamReader::new(&bytes).unwrap();
        assert_eq!(reader.header.text, h);
        let back: Vec<BamRecord> = reader.map(|r| r.unwrap()).collect();
        assert_eq!(back, records);
    }

    #[test]
    fn the_raw_header_text_is_preserved_verbatim() {
        let (h, records) = sample();
        let bytes = write(&h, &records);
        let reader = BamReader::new(&bytes).unwrap();
        assert_eq!(
            reader.header.raw_text,
            h.encode(),
            "the raw text must survive so a writer can reproduce it without re-encoding"
        );
    }

    /// The dictionary is stored twice and htsjdk never reconciles the two. Both are surfaced.
    #[test]
    fn both_copies_of_the_dictionary_are_available() {
        let (h, records) = sample();
        let bytes = write(&h, &records);
        let reader = BamReader::new(&bytes).unwrap();
        assert_eq!(
            reader.header.binary_sequences,
            vec![
                ("chr1".to_string(), 250_000_000),
                ("chr2".to_string(), 200_000_000)
            ]
        );
        let from_text: Vec<(String, i32)> = reader
            .header
            .text
            .sequences
            .iter()
            .map(|s| (s.name.clone(), s.length))
            .collect();
        assert_eq!(reader.header.binary_sequences, from_text);
    }

    /// A file whose two dictionaries disagree is accepted, exactly as htsjdk accepts it. This
    /// is reproduced rather than validated, and the test exists so the choice is visible.
    #[test]
    fn disagreeing_dictionaries_are_accepted_not_rejected() {
        let (h, records) = sample();
        let mut bytes = write(&h, &records);
        // Corrupt the binary copy's first sequence length, leaving the text alone.
        let text_len = i32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let name_len_at = 8 + text_len + 4;
        let name_len =
            i32::from_le_bytes(bytes[name_len_at..name_len_at + 4].try_into().unwrap()) as usize;
        let len_at = name_len_at + 4 + name_len;
        bytes[len_at..len_at + 4].copy_from_slice(&12345i32.to_le_bytes());

        let reader = BamReader::new(&bytes).unwrap();
        assert_eq!(reader.header.binary_sequences[0].1, 12345);
        assert_eq!(
            reader.header.text.sequences[0].length, 250_000_000,
            "the two copies disagree, and htsjdk does not check"
        );
    }

    #[test]
    fn a_file_that_is_not_a_bam_is_refused() {
        assert_eq!(
            BamReader::new(b"SAM\x01rest").unwrap_err(),
            ReadError::NotABam([b'S', b'A', b'M', 1])
        );
    }

    #[test]
    fn a_truncated_header_is_refused() {
        let (h, records) = sample();
        let bytes = write(&h, &records);
        for cut in [2usize, 6, 10, 20] {
            assert!(
                matches!(
                    BamReader::new(&bytes[..cut]),
                    Err(ReadError::Truncated { .. })
                ),
                "a header cut at {cut} must be refused"
            );
        }
    }

    /// The stream reader, fed a byte at a time or whole, answers what [`BamReader`] answers:
    /// the header, the records, and the refusal of a file cut anywhere -- but for the record
    /// before a refusal, which `BAMFileIterator`, a record ahead, never hands out.
    #[test]
    fn the_stream_reader_reads_what_the_whole_file_reader_reads() {
        struct Trickle<'a>(&'a [u8]);
        impl std::io::Read for Trickle<'_> {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                let n = out.len().min(self.0.len()).min(1);
                out[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        let (h, records) = sample();
        let bytes = write(&h, &records);
        let mut bad_length = bytes.clone();
        let first = BamReader::new(&bytes).unwrap().records_start();
        bad_length[first..first + 4].copy_from_slice(&(-5i32).to_le_bytes());
        let mut inputs: Vec<Vec<u8>> = (0..=bytes.len()).map(|cut| bytes[..cut].to_vec()).collect();
        inputs.push(bad_length);
        inputs.push(b"SAM\x01rest".to_vec());
        for input in &inputs {
            let whole = BamReader::new(input).map(|r| {
                let header = r.header.clone();
                let mut records = r.collect::<Vec<_>>();
                if records.len() >= 2 && records.last().unwrap().is_err() {
                    let _ = records.remove(records.len() - 2);
                }
                (header, records)
            });
            for trickle in [false, true] {
                let stream = if trickle {
                    BamStreamReader::new(Box::new(std::io::BufReader::new(Trickle(input)))
                        as Box<dyn std::io::BufRead>)
                } else {
                    BamStreamReader::new(Box::new(input.as_slice()) as Box<dyn std::io::BufRead>)
                };
                let stream = stream.map_err(|e| match e {
                    BamStreamError::Read(e) => e,
                    BamStreamError::Io(e) => panic!("{e}"),
                });
                let stream = stream.map(|r| {
                    let header = r.header.clone();
                    let records: Vec<_> = r
                        .map(|r| {
                            r.map_err(|e| match e {
                                BamStreamError::Read(e) => e,
                                BamStreamError::Io(e) => panic!("{e}"),
                            })
                        })
                        .collect();
                    (header, records)
                });
                assert_eq!(stream, whole, "{} bytes, trickled: {trickle}", input.len());
            }
        }
    }

    #[test]
    fn an_empty_file_yields_no_records() {
        let (h, _) = sample();
        let bytes = write(&h, &[]);
        let reader = BamReader::new(&bytes).unwrap();
        assert_eq!(reader.count(), 0);
    }

    #[test]
    fn header_text_parsing_keeps_attribute_order() {
        let h = parse_header_text("@HD\tVN:1.6\tSO:coordinate\n@RG\tID:x\tSM:s\tLB:l\tPL:p\n");
        let keys: Vec<&str> = h.read_groups[0].attributes.iter().map(|(k, _)| k).collect();
        assert_eq!(keys, vec!["SM", "LB", "PL"]);
        assert_eq!(h.attributes.get("SO"), Some("coordinate"));
    }

    /// `parseRGLine` rewrites `DT` in UTC, and keeps a date it cannot parse as written.
    #[test]
    fn a_read_group_date_is_rewritten_in_utc() {
        let h = parse_header_text("@RG\tID:a\tDT:2014-12-12T00:00:00-0500\n@RG\tID:b\tDT:soon\n");
        assert_eq!(
            h.read_groups[0].attributes.get("DT"),
            Some("2014-12-12T05:00:00+0000")
        );
        assert_eq!(h.read_groups[1].attributes.get("DT"), Some("soon"));
    }

    /// A `@CO` line is free text, not tag:value pairs, and a colon in it must not be parsed.
    #[test]
    fn comments_are_kept_as_free_text() {
        let h = parse_header_text("@HD\tVN:1.6\n@CO\tnote: this has a colon\n");
        assert_eq!(h.comments, vec!["@CO\tnote: this has a colon"]);
    }

    #[test]
    fn an_unknown_header_line_is_dropped_not_fatal() {
        let h = parse_header_text("@HD\tVN:1.6\n@ZZ\tsomething\n@SQ\tSN:c\tLN:5\n");
        assert_eq!(h.sequences.len(), 1);
    }
}
