//! `htsjdk.tribble.readers.TabixReader` of htsjdk 5.0.0: a `.tbi` read whole, and the lines of a
//! bgzipped text file that overlap a region, which is what `TabixFeatureReader` decodes into
//! features.
//!
//! The quirks are the reader's own and are kept:
//!
//! * A line is its bytes up to `\n`, read one `BlockCompressedInputStream.read()` at a time and
//!   decoded as Latin-1. So a line cut short by the end of the file is dropped, and so is one cut
//!   by an empty BGZF block, where `read()` answers -1.
//! * A line's interval comes from the preset (`getIntv`): VCF takes REF's length, or an INFO
//!   `END=` found at the start of INFO or after a `;`; BED and the generic presets an end column;
//!   SAM its CIGAR. A missing column leaves the interval at contig 0, 0 to 0.
//! * The iterator stops at the first line on another contig or at or past the region's end, and
//!   skips the lines it does not overlap.
//! * The chunk list is the C tabix's, not `BAMFileSpan`'s: chunks ending at or below the linear
//!   index's minimum are dropped (a start past the linear index takes its last entry), then
//!   sorted, contained ones dropped, overlaps cut and chunks in one block merged.
//!
//! Suite `tabix-query` (`tools/tabix-conformance/TabixQueryDump.java`).

use std::collections::HashMap;
use std::io::{self, BufRead, Read, Seek};

use htsjdk_bgzf::BgzfReader;

/// A refusal, by the Java exception htsjdk throws.
#[derive(Debug)]
pub enum TabixReadError {
    Io(io::Error),
    /// `Integer.parseInt` of this text.
    NumberFormat(String),
    /// `String.substring(begin, end)` out of range: a SAM line that ends at its CIGAR (end -1),
    /// or a region whose first hyphen comes before its colon.
    StringIndexOutOfBounds {
        begin: i64,
        end: i64,
        length: usize,
    },
    /// A `.tbi` that ends before its declared content. htsjdk reads zeroes there and fails
    /// somewhere further on; this refuses at once.
    /// shortcut: one refusal for every truncation, upgrade if a caller compares those messages.
    TruncatedIndex,
}

impl TabixReadError {
    pub fn java_class(&self) -> &'static str {
        match self {
            TabixReadError::Io(_) | TabixReadError::TruncatedIndex => "IOException",
            TabixReadError::NumberFormat(_) => "NumberFormatException",
            TabixReadError::StringIndexOutOfBounds { .. } => "StringIndexOutOfBoundsException",
        }
    }

    pub fn message(&self) -> String {
        match self {
            TabixReadError::Io(e) => e.to_string(),
            TabixReadError::NumberFormat(text) => format!("For input string: \"{text}\""),
            TabixReadError::StringIndexOutOfBounds { begin, end, length } => {
                format!("begin {begin}, end {end}, length {length}")
            }
            TabixReadError::TruncatedIndex => "truncated tabix index".into(),
        }
    }
}

impl std::fmt::Display for TabixReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.java_class(), self.message())
    }
}

impl std::error::Error for TabixReadError {}

impl From<io::Error> for TabixReadError {
    fn from(e: io::Error) -> Self {
        TabixReadError::Io(e)
    }
}

/// `TIndex`: the bins by number (a repeated number keeps the last, as `HashMap.put` does) and
/// the linear index.
#[derive(Debug, Clone)]
struct TIndex {
    bins: HashMap<i32, Vec<(u64, u64)>>,
    linear: Vec<u64>,
}

/// `less64`: Java's unsigned comparison of two longs, which on `u64` is `<`.
fn less64(u: u64, v: u64) -> bool {
    u < v
}

/// Latin-1, as `(char) is.read()` builds the line.
pub fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// `Integer.parseInt` of a column.
fn parse_int(text: &[u8]) -> Result<i32, TabixReadError> {
    std::str::from_utf8(text)
        .ok()
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| TabixReadError::NumberFormat(latin1(text)))
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack
        .get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|at| at + from)
}

/// `reg2bins`.
fn reg2bins(beg: i32, end: i32) -> Vec<i32> {
    let mut list = Vec::new();
    if beg >= end {
        return list;
    }
    let end = end.min(1 << 29) - 1;
    list.push(0);
    for (offset, shift) in [(1, 26), (9, 23), (73, 20), (585, 17), (4681, 14)] {
        list.extend((offset + (beg >> shift))..=(offset + (end >> shift)));
    }
    list
}

/// A `.bgz` text file opened with its `.tbi`, as `new TabixReader(path)`.
pub struct TabixReader<S: Read> {
    input: BgzfReader<S>,
    preset: i32,
    sc: i32,
    bc: i32,
    ec: i32,
    meta: i32,
    sequences: Vec<String>,
    chr2tid: HashMap<String, i32>,
    index: Vec<TIndex>,
}

impl<S: Read + Seek> TabixReader<S> {
    /// `readIndex`: `tbi` is the `.tbi` file's bytes, BGZF-compressed as they are on disk.
    pub fn new(input: BgzfReader<S>, tbi: &[u8]) -> Result<Self, TabixReadError> {
        let plain = htsjdk_bgzf::decompress_all(tbi)
            .map_err(|e| TabixReadError::Io(io::Error::new(io::ErrorKind::InvalidData, e)))?;
        let mut at = 4usize; // "TBI\1", unchecked as htsjdk leaves it
        let mut take = |n: usize| -> Result<&[u8], TabixReadError> {
            let bytes = plain
                .get(at..at + n)
                .ok_or(TabixReadError::TruncatedIndex)?;
            at += n;
            Ok(bytes)
        };
        fn int(bytes: &[u8]) -> i32 {
            i32::from_le_bytes(bytes.try_into().unwrap())
        }
        fn long(bytes: &[u8]) -> u64 {
            u64::from_le_bytes(bytes.try_into().unwrap())
        }
        let n_seq = int(take(4)?);
        let preset = int(take(4)?);
        let sc = int(take(4)?);
        let bc = int(take(4)?);
        let ec = int(take(4)?);
        let meta = int(take(4)?);
        take(4)?; // unused
        let names_len = int(take(4)?).max(0) as usize;
        let names = take(names_len)?;
        let mut sequences = Vec::new();
        let mut chr2tid = HashMap::new();
        let mut j = 0;
        for (i, &b) in names.iter().enumerate() {
            if b == 0 {
                // `new String(b)`: the platform charset, UTF-8.
                let contig = String::from_utf8_lossy(&names[j..i]).into_owned();
                chr2tid.insert(contig.clone(), sequences.len() as i32);
                sequences.push(contig);
                j = i + 1;
            }
        }
        // One content per declared sequence, as `new TIndex[mSeq.length]` sizes it.
        let mut index = Vec::with_capacity(n_seq.max(0) as usize);
        for _ in 0..n_seq.max(0) {
            let n_bin = int(take(4)?);
            let mut bins = HashMap::new();
            for _ in 0..n_bin.max(0) {
                let bin = int(take(4)?);
                let n_chunk = int(take(4)?).max(0) as usize;
                let mut chunks = Vec::with_capacity(n_chunk);
                for _ in 0..n_chunk {
                    let u = long(take(8)?);
                    chunks.push((u, long(take(8)?)));
                }
                bins.insert(bin, chunks);
            }
            let n_linear = int(take(4)?).max(0) as usize;
            let linear = (0..n_linear)
                .map(|_| take(8).map(long))
                .collect::<Result<_, _>>()?;
            index.push(TIndex { bins, linear });
        }
        Ok(Self {
            input,
            preset,
            sc,
            bc,
            ec,
            meta,
            sequences,
            chr2tid,
            index,
        })
    }

    /// `chr2tid`: -1 for a contig the index does not name.
    pub fn chr2tid(&self, chr: &str) -> i32 {
        self.chr2tid.get(chr).copied().unwrap_or(-1)
    }

    /// The contigs in the index, in its order (`getChromosomes` is the same names as a set).
    pub fn sequences(&self) -> &[String] {
        &self.sequences
    }

    /// `parseReg`: `chr`, `chr:beg` or `chr:beg-end`, 1-based in and `[tid, beg, end]` out,
    /// 0-based half-open; an unknown contig is tid -1.
    pub fn parse_reg(&self, reg: &str) -> Result<[i32; 3], TabixReadError> {
        let colon = reg.find(':');
        let hyphen = reg.find('-');
        let chr = colon.map_or(reg, |c| &reg[..c]);
        let beg = match colon {
            Some(c) => {
                let stop = hyphen.unwrap_or(reg.len());
                if stop < c + 1 {
                    return Err(TabixReadError::StringIndexOutOfBounds {
                        begin: c as i64 + 1,
                        end: stop as i64,
                        length: reg.encode_utf16().count(),
                    });
                }
                parse_int(&reg.as_bytes()[c + 1..stop])?.wrapping_sub(1)
            }
            None => 0,
        };
        let end = match hyphen {
            Some(h) => parse_int(&reg.as_bytes()[h + 1..])?,
            None => i32::MAX,
        };
        Ok([self.chr2tid(chr), beg, end])
    }

    /// `readLine()`: the next line's bytes without its `\n`; `None` at the end of the file or of
    /// what `read()` can reach.
    pub fn read_line(&mut self) -> io::Result<Option<Vec<u8>>> {
        read_line(&mut self.input)
    }

    /// `query(tid, beg, end)`, 0-based half-open.
    pub fn query(&mut self, tid: i32, beg: i32, end: i32) -> TabixLines<'_, S> {
        let chunks = self.chunks(tid, beg, end);
        TabixLines {
            reader: self,
            chunks,
            i: -1,
            curr_off: 0,
            tid,
            beg,
            end,
            done: false,
        }
    }

    /// `query(String reg)`.
    pub fn query_region(&mut self, reg: &str) -> Result<TabixLines<'_, S>, TabixReadError> {
        let [tid, beg, end] = self.parse_reg(reg)?;
        Ok(self.query(tid, beg, end))
    }

    /// `query(String chr, int start, int end)`, the bounds as given: 0-based half-open.
    pub fn query_name(&mut self, chr: &str, start: i32, end: i32) -> TabixLines<'_, S> {
        let tid = self.chr2tid(chr);
        self.query(tid, start, end)
    }

    /// The chunk list of `query`, empty for its `EOF_ITERATOR`.
    fn chunks(&self, tid: i32, beg: i32, end: i32) -> Vec<(u64, u64)> {
        if tid < 0 || beg < 0 || end <= 0 || tid as usize >= self.index.len() {
            return Vec::new();
        }
        let idx = &self.index[tid as usize];
        let bins = reg2bins(beg, end);
        let min_off = match idx.linear.len() {
            0 => 0,
            n => idx.linear[((beg >> 14) as usize).min(n - 1)],
        };
        let mut off: Vec<(u64, u64)> = bins
            .iter()
            .filter_map(|b| idx.bins.get(b))
            .flatten()
            .filter(|&&(_, v)| less64(min_off, v))
            .copied()
            .collect();
        if off.is_empty() {
            return off;
        }
        // `Arrays.sort` on `compareTo`, the start alone, stable.
        off.sort_by_key(|&(u, _)| u);
        // Drop the chunks the one before contains.
        let mut l = 0;
        for i in 1..off.len() {
            if less64(off[l].1, off[i].1) {
                l += 1;
                off[l] = off[i];
            }
        }
        off.truncate(l + 1);
        // Cut overlaps between neighbours.
        for i in 1..off.len() {
            if !less64(off[i - 1].1, off[i].0) {
                off[i - 1].1 = off[i].0;
            }
        }
        // Merge chunks that end in the block the next starts in.
        let mut l = 0;
        for i in 1..off.len() {
            if off[l].1 >> 16 == off[i].0 >> 16 {
                off[l].1 = off[i].1;
            } else {
                l += 1;
                off[l] = off[i];
            }
        }
        off.truncate(l + 1);
        off
    }

    /// `getIntv`: the line's contig, and its interval 0-based half-open.
    fn interval(&self, s: &[u8]) -> Result<(i32, i32, i32), TabixReadError> {
        let (mut tid, mut beg, mut end) = (0i32, 0i32, 0i32);
        let mut col = 0;
        let mut from = 0;
        loop {
            let stop = s[from..].iter().position(|&b| b == b'\t').map(|p| p + from);
            let field = &s[from..stop.unwrap_or(s.len())];
            col += 1;
            if col == self.sc {
                tid = self.chr2tid(&latin1(field));
            } else if col == self.bc {
                beg = parse_int(field)?;
                end = beg;
                if self.preset & 0x10000 != 0 {
                    end = end.wrapping_add(1);
                } else {
                    beg = beg.wrapping_sub(1);
                }
                beg = beg.max(0);
                end = end.max(1);
            } else {
                match self.preset & 0xffff {
                    0 => {
                        if col == self.ec {
                            end = parse_int(field)?;
                        }
                    }
                    1 if col == 6 => {
                        let Some(stop) = stop else {
                            return Err(TabixReadError::StringIndexOutOfBounds {
                                begin: from as i64,
                                end: -1,
                                length: s.len(),
                            });
                        };
                        let cigar = &s[from..stop];
                        let (mut l, mut j) = (0i32, 0);
                        for (i, &c) in cigar.iter().enumerate() {
                            if c > b'9' {
                                if matches!(c, b'M' | b'D' | b'N') {
                                    l = l.wrapping_add(parse_int(&cigar[j..i])?);
                                }
                                j = i + 1;
                            }
                        }
                        end = beg.wrapping_add(l);
                    }
                    2 if col == 4 => {
                        if !field.is_empty() {
                            end = beg.wrapping_add(field.len() as i32);
                        }
                    }
                    2 if col == 8 => {
                        let e_off = match find(field, b"END=", 0) {
                            Some(0) => Some(4),
                            Some(_) => find(field, b";END=", 0).map(|i| i + 5),
                            None => None,
                        };
                        if let Some(e_off) = e_off {
                            end = match find(field, b";", e_off) {
                                Some(i) if i > e_off => parse_int(&field[e_off..i])?,
                                _ => parse_int(&field[e_off..])?,
                            };
                        }
                    }
                    _ => {}
                }
            }
            match stop {
                None => break,
                Some(stop) => from = stop + 1,
            }
        }
        Ok((tid, beg, end))
    }
}

/// `readLine(is, bufferCapacity)` over `BlockCompressedInputStream.read()`.
fn read_line(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        // One `available()` per exhausted block, as `read()` makes it.
        let at_hand = input.fill_buf()?;
        if at_hand.is_empty() {
            return Ok(None);
        }
        match at_hand.iter().position(|&b| b == b'\n') {
            Some(p) => {
                line.extend_from_slice(&at_hand[..p]);
                input.consume(p + 1);
                return Ok(Some(line));
            }
            None => {
                let n = at_hand.len();
                line.extend_from_slice(at_hand);
                input.consume(n);
            }
        }
    }
}

/// `TabixReader.IteratorImpl`: the lines of one query, as bytes.
pub struct TabixLines<'a, S: Read> {
    reader: &'a mut TabixReader<S>,
    chunks: Vec<(u64, u64)>,
    i: isize,
    curr_off: u64,
    tid: i32,
    beg: i32,
    end: i32,
    done: bool,
}

impl<S: Read + Seek> TabixLines<'_, S> {
    fn advance(&mut self) -> Result<Option<Vec<u8>>, TabixReadError> {
        if self.chunks.is_empty() {
            return Ok(None);
        }
        loop {
            if self.curr_off == 0 || !less64(self.curr_off, self.chunks[self.i as usize].1) {
                if self.i == self.chunks.len() as isize - 1 {
                    return Ok(None);
                }
                let next = self.chunks[(self.i + 1) as usize];
                if self.i < 0 || self.chunks[self.i as usize].1 != next.0 {
                    self.reader
                        .input
                        .seek_virtual(next.0)
                        .map_err(|e| TabixReadError::Io(e.into()))?;
                    self.curr_off = self.reader.input.virtual_pos();
                }
                self.i += 1;
            }
            let Some(line) = read_line(&mut self.reader.input)? else {
                return Ok(None);
            };
            self.curr_off = self.reader.input.virtual_pos();
            if line.is_empty() || line[0] as i32 == self.reader.meta {
                continue;
            }
            let (tid, beg, end) = self.reader.interval(&line)?;
            if tid != self.tid || beg >= self.end {
                return Ok(None);
            }
            if end > self.beg && beg < self.end {
                return Ok(Some(line));
            }
        }
    }
}

impl<S: Read + Seek> Iterator for TabixLines<'_, S> {
    type Item = Result<Vec<u8>, TabixReadError>;

    /// `next()`; the first refusal ends the iteration.
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.advance() {
            Ok(Some(line)) => Some(Ok(line)),
            Ok(None) => {
                self.done = true;
                None
            }
            Err(e) => {
                self.done = true;
                Some(Err(e))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `reg2bins` lists the bins of every level the region touches, the end clamped to 2^29.
    #[test]
    fn the_bins_are_the_c_tabix_ones() {
        assert_eq!(reg2bins(0, 1), vec![0, 1, 9, 73, 585, 4681]);
        assert_eq!(reg2bins(5, 5), Vec::<i32>::new());
        assert_eq!(reg2bins(16383, 16385), vec![0, 1, 9, 73, 585, 4681, 4682]);
        assert_eq!(reg2bins(0, i32::MAX).len(), 1 + 8 + 64 + 512 + 4096 + 32768);
    }
}
