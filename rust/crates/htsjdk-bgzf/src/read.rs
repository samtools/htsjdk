//! BGZF read path, matching htsjdk's `BlockCompressedInputStream`.
//!
//! Ported from htsjdk 4.2.0:
//! `src/main/java/htsjdk/samtools/util/BlockCompressedInputStream.java`
//! (`processNextBlock`, `inflateBlock`, `isValidBlockHeader`) and
//! `src/main/java/htsjdk/samtools/util/BlockGunzipper.java` (`unzipBlock`).
//!
//! Fidelity here is about *acceptance*, not bytes: the port must accept exactly the files
//! htsjdk accepts and reject exactly the ones it rejects. In particular CRC checking is
//! **off by default**, matching `BlockGunzipper.checkCrcs = false`. A reader that always
//! verified CRCs would reject files htsjdk reads happily.

use std::collections::VecDeque;
use std::io::{self, BufRead, Read, Seek, SeekFrom};
use std::sync::mpsc;

use flate2::{Decompress, FlushDecompress};

use crate::inflate::Inflater;
use crate::{
    vfp, BGZF_ID1, BGZF_ID2, BLOCK_FOOTER_LENGTH, BLOCK_HEADER_LENGTH, GZIP_CM_DEFLATE, GZIP_FLG,
    GZIP_ID1, GZIP_ID2, GZIP_XLEN, MAX_COMPRESSED_BLOCK_SIZE,
};

/// Why a BGZF stream was rejected. Messages mirror htsjdk's wording.
#[derive(Debug)]
pub enum BgzfError {
    InvalidGzipHeader,
    BlockSizeDisagreement {
        declared: usize,
        actual: usize,
    },
    UnexpectedBlockLength(usize),
    IncorrectHeaderSize,
    PrematureEnd,
    CrcMismatch {
        expected: u32,
        actual: u32,
    },
    Inflate(String),
    /// `seek` to a pointer past its block's end: htsjdk's `Invalid file pointer: `.
    InvalidFilePointer(u64),
    /// The underlying stream refused a seek.
    Io(io::Error),
}

impl std::fmt::Display for BgzfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidGzipHeader => write!(f, "Invalid GZIP header"),
            Self::BlockSizeDisagreement { declared, actual } => {
                write!(
                    f,
                    "GZIP blocksize disagreement: declared {declared}, actual {actual}"
                )
            }
            Self::UnexpectedBlockLength(n) => write!(f, "Unexpected compressed block length: {n}"),
            Self::IncorrectHeaderSize => write!(f, "Incorrect header size for file"),
            Self::PrematureEnd => write!(f, "Premature end of file"),
            Self::CrcMismatch { expected, actual } => {
                write!(f, "CRC mismatch: expected {expected:#x}, got {actual:#x}")
            }
            Self::Inflate(m) => write!(f, "inflate failed: {m}"),
            Self::InvalidFilePointer(pos) => write!(f, "Invalid file pointer: {pos}"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for BgzfError {}

impl From<BgzfError> for io::Error {
    fn from(e: BgzfError) -> Self {
        io::Error::new(io::ErrorKind::InvalidData, e)
    }
}

/// Ports `isValidBlockHeader`. Note it checks that the FEXTRA bit is *set*, not that FLG
/// equals 4, and that XLEN is exactly 6.
pub fn is_valid_block_header(h: &[u8]) -> bool {
    h.len() >= BLOCK_HEADER_LENGTH
        && h[0] == GZIP_ID1
        && h[1] == GZIP_ID2
        && (h[3] & GZIP_FLG) != 0
        && h[10] == GZIP_XLEN as u8
        && h[12] == BGZF_ID1
        && h[13] == BGZF_ID2
}

/// One decompressed block plus where it came from.
#[derive(Debug, Clone)]
pub struct DecompressedBlock {
    /// Byte offset of this block's first byte in the compressed stream.
    pub block_address: u64,
    /// Framed size of the compressed block.
    pub block_compressed_size: usize,
    pub data: Vec<u8>,
}

/// Reads a BGZF stream the way htsjdk does.
pub struct BgzfReader<R: Read> {
    inner: R,
    current: Vec<u8>,
    offset: usize,
    /// Bytes taken from `inner` by the serial path. Read ahead, `inner` is further on.
    stream_offset: u64,
    /// Where the serial reader's `stream_offset` would stand: the end of the last block handed
    /// out, which is what [`Self::virtual_pos`] answers with at the end of a block.
    handed_offset: u64,
    block_address: u64,
    /// Whether a block was ever installed: htsjdk's `mCurrentBlock != null`.
    has_block: bool,
    check_crcs: bool,
    eof: bool,
    /// Pass over empty blocks rather than answer the end at one, as `GZIPInputStream` does.
    read_through: bool,
    /// The compressed block, reused between blocks.
    ///
    /// A BGZF stream is a long run of blocks of at most 64 KiB, and allocating -- and ZEROING --
    /// one buffer per block is a megabyte of `memset` for every sixteen blocks. htsjdk allocates
    /// `compressedBuffer` once in `BlockCompressedInputStream`'s constructor for the same reason.
    scratch: Vec<u8>,
    /// The last block's buffer, inflated into again, as htsjdk's `getBufferForReuse`.
    spare: Vec<u8>,
    /// The inflater, reused between blocks. `BlockGunzipper` holds one `Inflater` for the life of
    /// the stream and calls `reset()`; constructing one per block allocates zlib's window each
    /// time.
    inflater: Option<Inflater>,
    /// zlib's, built when a block first needs an answer [`Inflater`] does not give, which is any
    /// damaged block and anything unusual.
    zlib: Option<Decompress>,
    ahead: Option<ReadAhead>,
}

impl<R: Read> BgzfReader<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            current: Vec::new(),
            offset: 0,
            stream_offset: 0,
            handed_offset: 0,
            block_address: 0,
            has_block: false,
            check_crcs: false, // matches BlockGunzipper's default
            eof: false,
            read_through: false,
            scratch: Vec::new(),
            spare: Vec::new(),
            inflater: None,
            zlib: None,
            ahead: None,
        }
    }

    /// [`Self::new`], with blocks inflated ahead of the reader on `threads` threads of its own
    /// (none for 0 or 1), at most `16 * threads` blocks ahead: about 2 MiB a thread. Every answer
    /// is the serial reader's, in its order and at its place: a later block's refusal is given
    /// only when the reader reaches it, and `inner` is never read past a framing refusal or the
    /// end. Only `inner`'s own position runs ahead.
    pub fn with_threads(inner: R, threads: usize) -> Self {
        let mut reader = Self::new(inner);
        if threads > 1 {
            reader.ahead = Some(ReadAhead::new(threads));
        }
        reader
    }

    /// Read through empty blocks, as `java.util.zip.GZIPInputStream` reads through gzip members:
    /// what tribble's whole-file reader of a `.vcf.gz` (`TribbleIndexedFeatureReader`'s
    /// `WFIterator`) stands on, where htsjdk reads the BGZF with that and not with
    /// `BlockCompressedInputStream`. Off by default: then a `read` that starts at the end of a
    /// block whose next block is empty answers 0, the end, as `BlockCompressedInputStream.read`
    /// answers -1, and one that meets an empty block after copying stops short there.
    pub fn set_read_through(&mut self, read_through: bool) {
        self.read_through = read_through;
    }

    /// Ports `setCheckCrcs`. Off by default, as in htsjdk.
    pub fn set_check_crcs(&mut self, check: bool) {
        self.check_crcs = check;
    }

    /// Ports `getFilePointer`: the virtual pointer of the next byte to be returned.
    ///
    /// htsjdk advances to the next block address when the current block is exhausted, so that
    /// a pointer never dangles past the end of a block.
    pub fn virtual_pos(&self) -> u64 {
        if self.offset >= self.current.len() && !self.current.is_empty() {
            vfp::make_file_pointer(self.handed_offset, 0).unwrap_or(0)
        } else {
            vfp::make_file_pointer(self.block_address, self.offset as u32).unwrap_or(0)
        }
    }

    /// Reads and decompresses the next block, or returns `None` at end of stream.
    ///
    /// Ports `processNextBlock` plus `BlockGunzipper.unzipBlock`.
    pub fn next_block(&mut self) -> Result<Option<DecompressedBlock>, BgzfError> {
        if self.ahead.is_some() {
            return self.next_block_ahead();
        }
        let out = std::mem::take(&mut self.spare);
        let answer = self.next_block_serial(out);
        self.handed_offset = self.stream_offset;
        answer
    }

    fn next_block_serial(&mut self, out: Vec<u8>) -> Result<Option<DecompressedBlock>, BgzfError> {
        let mut rest = std::mem::take(&mut self.scratch);
        let framed = read_frame(&mut self.inner, &mut self.stream_offset, &mut rest);
        let answer = match framed {
            Ok(Some((block_address, block_length))) => inflate_frame(
                &mut self.inflater,
                &mut self.zlib,
                &rest[..block_length - BLOCK_HEADER_LENGTH],
                out,
                self.check_crcs,
            )
            .map(|data| {
                Some(DecompressedBlock {
                    block_address,
                    block_compressed_size: block_length,
                    data,
                })
            }),
            Ok(None) => Ok(None),
            Err(error) => Err(error),
        };
        // The buffer goes back before any refusal is returned, so a stream that fails mid-way does
        // not leave the reader without one.
        self.scratch = rest;
        answer
    }

    /// The next block from the read-ahead queue, after topping the queue up.
    fn next_block_ahead(&mut self) -> Result<Option<DecompressedBlock>, BgzfError> {
        if self.ahead.as_ref().expect("reading ahead").ready.is_empty() {
            self.read_ahead();
            let ahead = self.ahead.as_mut().expect("reading ahead");
            match ahead.pending.pop_front().expect("read_ahead queues one") {
                Pending::Ready(answer, end) => {
                    ahead.stalled = false;
                    ahead.ready.push_back((answer, end));
                }
                Pending::Inflating(receiver) => {
                    for (answer, end, compressed) in
                        receiver.recv().expect("a worker answers every batch")
                    {
                        ahead.free.push(compressed);
                        ahead.ready.push_back((answer.map(Some), end));
                    }
                }
            }
        }
        let ahead = self.ahead.as_mut().expect("reading ahead");
        let (answer, end) = ahead.ready.pop_front().expect("a batch holds a block");
        self.handed_offset = end;
        answer
    }

    /// Frames blocks off `inner` until the window is full, in batches handed to the workers,
    /// stopping at the end or at a framing refusal, which wait in the queue for their turn.
    fn read_ahead(&mut self) {
        let ahead = self.ahead.as_mut().expect("reading ahead");
        while !ahead.stalled && ahead.pending.len() < ahead.window {
            let mut batch = Vec::with_capacity(BATCH);
            let mut last = None;
            while batch.len() < BATCH {
                let mut compressed = ahead.free.pop().unwrap_or_default();
                match read_frame(&mut self.inner, &mut self.stream_offset, &mut compressed) {
                    Ok(Some((block_address, block_length))) => batch.push(Frame {
                        block_address,
                        block_length,
                        end: self.stream_offset,
                        compressed,
                        out: ahead.outputs.pop().unwrap_or_default(),
                    }),
                    other => {
                        ahead.free.push(compressed);
                        last = Some(Pending::Ready(other.map(|_| None), self.stream_offset));
                        break;
                    }
                }
            }
            if !batch.is_empty() {
                let (answer, receiver) = mpsc::sync_channel(1);
                let job = Job {
                    frames: batch,
                    check_crcs: self.check_crcs,
                    answer,
                };
                ahead
                    .jobs
                    .as_ref()
                    .expect("workers")
                    .send(job)
                    .expect("workers live");
                ahead.pending.push_back(Pending::Inflating(receiver));
            }
            if let Some(last) = last {
                ahead.pending.push_back(last);
                ahead.stalled = true;
            }
        }
    }

    /// Hands a consumed block's buffer back, to be inflated into again.
    fn recycle(&mut self, mut used: Vec<u8>) {
        used.clear();
        match &mut self.ahead {
            Some(ahead) if ahead.outputs.len() < ahead.window * BATCH => ahead.outputs.push(used),
            Some(_) => {}
            None => self.spare = used,
        }
    }

    fn install(&mut self, block: DecompressedBlock) {
        self.block_address = block.block_address;
        self.has_block = true;
        let used = std::mem::replace(&mut self.current, block.data);
        self.recycle(used);
        self.offset = 0;
    }

    fn install_empty(&mut self, address: u64) {
        self.install(DecompressedBlock {
            block_address: address,
            block_compressed_size: 0,
            data: Vec::new(),
        });
    }

    /// `available()`: a used-up block, or none yet, is replaced by the next one, empty or not
    /// (the end is an empty block at the stream's offset); a refusal holds the refused block,
    /// empty, as `readBlock` does before it rethrows.
    fn available(&mut self) -> io::Result<usize> {
        if self.read_through {
            self.fill()?;
        } else if !self.has_block || self.offset >= self.current.len() {
            let address = self.handed_offset;
            let next = self
                .next_block()
                .inspect_err(|_| self.install_empty(address));
            match next? {
                Some(block) => self.install(block),
                None => {
                    let address = self.handed_offset;
                    self.install_empty(address);
                }
            }
        }
        Ok(self.current.len().saturating_sub(self.offset))
    }

    fn fill(&mut self) -> io::Result<()> {
        while self.offset >= self.current.len() {
            let address = self.handed_offset;
            let next = self.next_block().inspect_err(|_| {
                // `readBlock` holds the refused block, empty, before it rethrows.
                self.install_empty(address);
            });
            match next? {
                None => {
                    // `processNextBlock` answers the end with an empty block at the stream's
                    // offset, so a pointer taken at the end is the end's, not a terminator's.
                    let address = self.handed_offset;
                    self.install_empty(address);
                    self.eof = true;
                    return Ok(());
                }
                Some(b) => {
                    // A zero-length block is the terminator; keep going in case more follows,
                    // which is what htsjdk does for concatenated BGZF files.
                    self.block_address = b.block_address;
                    self.has_block = true;
                    let used = std::mem::replace(&mut self.current, b.data);
                    self.recycle(used);
                    self.offset = 0;
                    if self.current.is_empty() && self.handed_offset == 0 {
                        self.eof = true;
                        return Ok(());
                    }
                    if self.current.is_empty() {
                        continue;
                    }
                }
            }
        }
        Ok(())
    }
}

impl<R: Read + Seek> BgzfReader<R> {
    /// Ports `BlockCompressedInputStream.seek`: stands the reader at the virtual file pointer
    /// `pos`. A pointer into the block the reader holds moves within it; any other reads that
    /// block from its address. As in htsjdk, an offset may equal the block's length only where
    /// what follows is the end of the file or the terminator block, and a framing refusal of
    /// the block sought is passed over for the block after it, which `available()` then reads.
    pub fn seek_virtual(&mut self, pos: u64) -> Result<(), BgzfError> {
        let compressed = vfp::block_address(pos);
        let wanted = vfp::block_offset(pos) as usize;
        let available = if self.has_block && self.block_address == compressed {
            self.current.len()
        } else {
            if let Some(ahead) = &mut self.ahead {
                ahead.clear();
            }
            self.inner
                .seek(SeekFrom::Start(compressed))
                .map_err(BgzfError::Io)?;
            self.stream_offset = compressed;
            self.handed_offset = compressed;
            self.eof = false;
            let out = std::mem::take(&mut self.spare);
            match self.next_block_serial(out) {
                Ok(Some(b)) => self.install(b),
                Ok(None) => self.install_empty(compressed),
                // `processNextBlock` answers these with a block that holds the exception, and
                // `seek` never looks at it: `available()` reads the next block.
                Err(BgzfError::IncorrectHeaderSize)
                | Err(BgzfError::UnexpectedBlockLength(_))
                | Err(BgzfError::PrematureEnd) => self.install_empty(compressed),
                Err(error) => return Err(error),
            }
            self.handed_offset = self.stream_offset;
            if self.current.is_empty() {
                // `available()`: an exhausted block reads the next one, refusals thrown.
                let out = std::mem::take(&mut self.spare);
                let address = self.stream_offset;
                match self.next_block_serial(out)? {
                    Some(b) => self.install(b),
                    None => self.install_empty(address),
                }
                self.handed_offset = self.stream_offset;
            }
            self.current.len()
        };
        if wanted > available || (wanted == available && !self.at_eof()?) {
            return Err(BgzfError::InvalidFilePointer(pos));
        }
        self.offset = wanted;
        Ok(())
    }

    /// `BlockCompressedInputStream.eof()`: the file is read to its end, or all that is left
    /// after the current block is the 28-byte terminator.
    fn at_eof(&mut self) -> Result<bool, BgzfError> {
        let length = self.inner.seek(SeekFrom::End(0)).map_err(BgzfError::Io)?;
        self.inner
            .seek(SeekFrom::Start(self.stream_offset))
            .map_err(BgzfError::Io)?;
        Ok(self.stream_offset >= length
            || length.checked_sub(self.handed_offset) == Some(crate::EMPTY_GZIP_BLOCK.len() as u64))
    }
}

impl<R: Read> Read for BgzfReader<R> {
    /// `BlockCompressedInputStream.read(byte[], int, int)`: copies across blocks until `out` is
    /// full or the next block is empty, answering 0 where a call finds nothing.
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        while n < out.len() {
            // Read through, a call answers one block, so a refusal waits for the next call.
            if self.read_through && n > 0 {
                break;
            }
            let available = self.available()?;
            if available == 0 || (self.read_through && self.eof) {
                break;
            }
            let k = available.min(out.len() - n);
            out[n..n + k].copy_from_slice(&self.current[self.offset..self.offset + k]);
            self.offset += k;
            n += k;
        }
        Ok(n)
    }
}

impl<R: Read> BufRead for BgzfReader<R> {
    /// The rest of the current block, read in as `available()` reads it: empty where a `read`
    /// would answer the end.
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.available()?;
        Ok(&self.current[self.offset.min(self.current.len())..])
    }

    fn consume(&mut self, amount: usize) {
        self.offset = (self.offset + amount).min(self.current.len());
    }
}

/// Inflating ahead of the reader, on threads of its own: rayon's idle workers spin, which a
/// reader feeding them one block at a time pays for in CPU.
struct ReadAhead {
    window: usize,
    /// Dropped to stop the workers.
    jobs: Option<mpsc::Sender<Job>>,
    workers: Vec<std::thread::JoinHandle<()>>,
    pending: VecDeque<Pending>,
    /// A received batch's answers, in order.
    ready: VecDeque<(Result<Option<DecompressedBlock>, BgzfError>, u64)>,
    /// The end or a framing refusal is queued: nothing more is framed until it is handed out.
    stalled: bool,
    free: Vec<Vec<u8>>,
    outputs: Vec<Vec<u8>>,
}

/// Blocks a worker inflates per wake-up: one at a time, waking and parking a thread costs about
/// as much as inflating the block.
const BATCH: usize = 8;

/// A block's answer, the stream's offset after it, and its compressed buffer back.
type Answer = (Result<DecompressedBlock, BgzfError>, u64, Vec<u8>);

enum Pending {
    Ready(Result<Option<DecompressedBlock>, BgzfError>, u64),
    Inflating(mpsc::Receiver<Vec<Answer>>),
}

struct Frame {
    block_address: u64,
    block_length: usize,
    end: u64,
    compressed: Vec<u8>,
    out: Vec<u8>,
}

struct Job {
    frames: Vec<Frame>,
    check_crcs: bool,
    answer: mpsc::SyncSender<Vec<Answer>>,
}

impl ReadAhead {
    fn new(threads: usize) -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        let queue = std::sync::Arc::new(std::sync::Mutex::new(queue));
        let workers = (0..threads)
            .map(|_| {
                let queue = queue.clone();
                std::thread::spawn(move || {
                    let (mut inflater, mut zlib) = (None, None);
                    loop {
                        let job = match queue.lock().map(|q| q.recv()) {
                            Ok(Ok(job)) => job,
                            _ => return,
                        };
                        let answers = job
                            .frames
                            .into_iter()
                            .map(|frame| {
                                let data = inflate_frame(
                                    &mut inflater,
                                    &mut zlib,
                                    &frame.compressed[..frame.block_length - BLOCK_HEADER_LENGTH],
                                    frame.out,
                                    job.check_crcs,
                                );
                                let block = data.map(|data| DecompressedBlock {
                                    block_address: frame.block_address,
                                    block_compressed_size: frame.block_length,
                                    data,
                                });
                                (block, frame.end, frame.compressed)
                            })
                            .collect();
                        // The reader may be gone, and the answer with it.
                        let _ = job.answer.send(answers);
                    }
                })
            })
            .collect();
        Self {
            window: 2 * threads,
            jobs: Some(jobs),
            workers,
            pending: VecDeque::new(),
            ready: VecDeque::new(),
            stalled: false,
            free: Vec::new(),
            outputs: Vec::new(),
        }
    }

    /// Drops what was read ahead, before a seek.
    fn clear(&mut self) {
        self.ready.clear();
        for pending in self.pending.drain(..) {
            if let Pending::Inflating(receiver) = pending {
                for (_, _, compressed) in receiver.recv().into_iter().flatten() {
                    self.free.push(compressed);
                }
            }
        }
        self.stalled = false;
    }
}

impl Drop for ReadAhead {
    fn drop(&mut self) {
        self.jobs = None;
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

/// `processNextBlock`'s reading and framing checks: the block's bytes after its header land in
/// `rest[..length - BLOCK_HEADER_LENGTH]`, and the answer is its address and framed length, or
/// `None` where the stream simply ends.
fn read_frame<R: Read>(
    inner: &mut R,
    stream_offset: &mut u64,
    rest: &mut Vec<u8>,
) -> Result<Option<(u64, usize)>, BgzfError> {
    let block_address = *stream_offset;
    let mut header = [0u8; BLOCK_HEADER_LENGTH];

    let got = read_up_to(inner, &mut header).map_err(|_| BgzfError::PrematureEnd)?;
    if got == 0 {
        // htsjdk tolerates a stream that simply ends, with no terminator block.
        return Ok(None);
    }
    *stream_offset += got as u64;
    if got != BLOCK_HEADER_LENGTH {
        return Err(BgzfError::IncorrectHeaderSize);
    }
    let block_length = u16::from_le_bytes([header[16], header[17]]) as usize + 1;
    if !(BLOCK_HEADER_LENGTH..=MAX_COMPRESSED_BLOCK_SIZE).contains(&block_length) {
        return Err(BgzfError::UnexpectedBlockLength(block_length));
    }

    let remaining = block_length - BLOCK_HEADER_LENGTH;
    // Kept at its largest, so it is zeroed once and not once per block.
    if rest.len() < MAX_COMPRESSED_BLOCK_SIZE {
        rest.resize(MAX_COMPRESSED_BLOCK_SIZE, 0);
    }
    let got = read_up_to(inner, &mut rest[..remaining]).map_err(|_| BgzfError::PrematureEnd)?;
    *stream_offset += got as u64;
    if got != remaining {
        return Err(BgzfError::PrematureEnd);
    }
    // `unzipBlock`'s checks, after the whole block is read: a seek lands on whatever an address
    // holds, and htsjdk reads that far before it looks.
    if header[0] != GZIP_ID1
        || header[1] != GZIP_ID2
        || header[2] != GZIP_CM_DEFLATE
        || header[3] != GZIP_FLG
        || u16::from_le_bytes([header[10], header[11]]) != GZIP_XLEN
    {
        return Err(BgzfError::InvalidGzipHeader);
    }
    Ok(Some((block_address, block_length)))
}

/// `BlockGunzipper.unzipBlock` on a block's bytes after its header (deflated data, CRC32, ISIZE),
/// into `data`'s allocation.
fn inflate_frame(
    inflater: &mut Option<Inflater>,
    zlib: &mut Option<Decompress>,
    rest: &[u8],
    mut data: Vec<u8>,
    check_crcs: bool,
) -> Result<Vec<u8>, BgzfError> {
    let remaining = rest.len();
    // Footer: CRC32 then ISIZE, both little-endian.
    let footer = &rest[remaining - BLOCK_FOOTER_LENGTH..remaining];
    let expected_crc = u32::from_le_bytes([footer[0], footer[1], footer[2], footer[3]]);
    let uncompressed_len =
        u32::from_le_bytes([footer[4], footer[5], footer[6], footer[7]]) as usize;

    let deflated = &rest[..remaining - BLOCK_FOOTER_LENGTH];
    data.clear();
    data.reserve_exact(uncompressed_len);
    let inflated = inflater.get_or_insert_with(Inflater::new).inflate_vec(
        deflated,
        &mut data,
        uncompressed_len,
    );
    if !inflated {
        // zlib writes up to the capacity it is given, and its answer on a damaged block depends
        // on it: exactly the declared size, as before buffers were reused.
        data = Vec::with_capacity(uncompressed_len);
        let zlib = zlib.get_or_insert_with(|| Decompress::new(false));
        zlib.reset(false);
        zlib.decompress_vec(deflated, &mut data, FlushDecompress::Finish)
            .map_err(|e| BgzfError::Inflate(e.to_string()))?;
    }

    if data.len() != uncompressed_len {
        return Err(BgzfError::BlockSizeDisagreement {
            declared: uncompressed_len,
            actual: data.len(),
        });
    }

    if check_crcs {
        let actual = crate::crc32(&data);
        if actual != expected_crc {
            return Err(BgzfError::CrcMismatch {
                expected: expected_crc,
                actual,
            });
        }
    }
    Ok(data)
}

/// Reads until the buffer is full or the stream ends, returning how many bytes landed.
fn read_up_to<R: Read>(r: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut total = 0;
    while total < buf.len() {
        match r.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(total)
}

/// Decompresses an entire BGZF stream into one buffer.
///
/// A convenience over [`BgzfReader::next_block`] for callers that want the payload rather than
/// the block structure. It deliberately does not hide the block structure from anything that
/// needs it: the differential harness reports positions in terms of blocks, and losing that
/// would make a divergence in a large BAM unlocatable.
///
/// The blocks are inflated on rayon's workers, each into its own slice of the output, after a
/// serial walk over the headers that applies [`BgzfReader::next_block`]'s checks in its order. The
/// error returned is the one the serial loop would have stopped at: the first failing block's, or
/// the header walk's if every block before it inflated.
pub fn decompress_all(bytes: &[u8]) -> Result<Vec<u8>, BgzfError> {
    use rayon::prelude::*;

    let mut blocks = Vec::new();
    let mut at = 0usize;
    let walk_error = loop {
        match block_frame(&bytes[at..]) {
            Ok(None) => break None,
            Ok(Some(frame)) => {
                blocks.push((at, frame));
                at += frame.0;
            }
            Err(error) => break Some(error),
        }
    };
    // A declared size past BGZF's 64 KiB is a damaged block; the serial reader sizes its buffer
    // from it one block at a time, so it is left to refuse that block in its own way.
    if blocks.len() < 2 || blocks.iter().any(|(_, (_, size))| *size > 1 << 16) {
        return decompress_serial(bytes);
    }

    let total: usize = blocks.iter().map(|(_, (_, size))| size).sum();
    let mut out = vec![0u8; total];
    let mut rest = out.as_mut_slice();
    let mut jobs = Vec::with_capacity(blocks.len());
    for &(start, (length, size)) in &blocks {
        let (slot, tail) = rest.split_at_mut(size);
        rest = tail;
        let deflated = &bytes[start + BLOCK_HEADER_LENGTH..start + length - BLOCK_FOOTER_LENGTH];
        jobs.push((deflated, slot));
    }
    let first_failure = jobs
        .into_par_iter()
        .with_min_len(4)
        .map(|(deflated, slot)| inflate_on_worker(deflated, slot))
        .collect::<Vec<_>>()
        .into_iter()
        .find_map(Result::err);
    match first_failure.or(walk_error) {
        Some(error) => Err(error),
        None => Ok(out),
    }
}

/// One block on a rayon worker, each worker with its own tables. An error is the one the serial
/// loop would have stopped at, because only zlib ever gives one.
fn inflate_on_worker(deflated: &[u8], slot: &mut [u8]) -> Result<(), BgzfError> {
    thread_local! {
        static INFLATER: std::cell::RefCell<Option<Inflater>> = const { std::cell::RefCell::new(None) };
    }
    let inflated = INFLATER.with_borrow_mut(|state| {
        state
            .get_or_insert_with(Inflater::new)
            .inflate(deflated, slot)
    });
    if inflated {
        return Ok(());
    }
    let mut zlib = Decompress::new(false);
    zlib.decompress(deflated, slot, FlushDecompress::Finish)
        .map_err(|e| BgzfError::Inflate(e.to_string()))?;
    let actual = zlib.total_out() as usize;
    if actual != slot.len() {
        return Err(BgzfError::BlockSizeDisagreement {
            declared: slot.len(),
            actual,
        });
    }
    Ok(())
}

/// One block's framing at the start of `bytes`: its compressed length and declared inflated size,
/// with the refusals [`BgzfReader::next_block`] makes before it inflates anything. `None` is the
/// end of the stream.
fn block_frame(bytes: &[u8]) -> Result<Option<(usize, usize)>, BgzfError> {
    if bytes.is_empty() {
        return Ok(None);
    }
    if bytes.len() < BLOCK_HEADER_LENGTH {
        return Err(BgzfError::IncorrectHeaderSize);
    }
    let header = &bytes[..BLOCK_HEADER_LENGTH];
    if header[0] != GZIP_ID1
        || header[1] != GZIP_ID2
        || header[2] != GZIP_CM_DEFLATE
        || header[3] != GZIP_FLG
        || u16::from_le_bytes([header[10], header[11]]) != GZIP_XLEN
    {
        return Err(BgzfError::InvalidGzipHeader);
    }
    let length = u16::from_le_bytes([header[16], header[17]]) as usize + 1;
    if !(BLOCK_HEADER_LENGTH..=MAX_COMPRESSED_BLOCK_SIZE).contains(&length) {
        return Err(BgzfError::UnexpectedBlockLength(length));
    }
    if bytes.len() < length {
        return Err(BgzfError::PrematureEnd);
    }
    let footer = &bytes[length - BLOCK_FOOTER_LENGTH..length];
    let size = u32::from_le_bytes([footer[4], footer[5], footer[6], footer[7]]) as usize;
    Ok(Some((length, size)))
}

/// A run of consecutive empty BGZF blocks.
///
/// htsjdk 5.0.0's `BlockCompressedInputStream.read` returns -1 when a call starts with its block
/// used up and the next block empty, and returns short when it meets one partway; the next call
/// reads past it. What a reader then sees depends on where its calls start, so the inflated
/// bytes alone cannot say: a reader that copies 5.0.0 needs these too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmptyBlocks {
    /// The offset into the inflated stream the run sits at.
    pub offset: usize,
    /// How many empty blocks are in the run.
    pub count: usize,
    /// No block follows the run.
    pub last: bool,
}

/// Whether htsjdk 5.0.0's `BinaryCodec.readBytes` of the inflated bytes `[from, to)`, its
/// `read` calls over a `BlockCompressedInputStream`, meets the end before `to`: a call that starts
/// where empty blocks sit answers -1, and one that stops short at a run of two or more leaves the
/// next call to start at the second. [`BgzfReader`]'s own `read` answers so call by call; this is
/// the same rule for a reader that holds the whole file inflated, with `runs` from
/// [`empty_block_runs`].
pub fn read_fully_ends_early(runs: &[EmptyBlocks], from: usize, to: usize) -> bool {
    to > from
        && runs
            .iter()
            .any(|r| r.offset == from || (r.offset > from && r.offset < to && r.count >= 2))
}

/// Every run of empty blocks in a BGZF stream, read off the block footers without inflating.
/// The walk stops at the first damaged block, which [`decompress_all`] refuses.
pub fn empty_block_runs(bytes: &[u8]) -> Vec<EmptyBlocks> {
    let mut runs: Vec<EmptyBlocks> = Vec::new();
    let (mut at, mut offset) = (0usize, 0usize);
    while let Ok(Some((length, size))) = block_frame(&bytes[at..]) {
        at += length;
        match runs.last_mut() {
            Some(run) if size == 0 && run.offset == offset => run.count += 1,
            _ if size == 0 => runs.push(EmptyBlocks {
                offset,
                count: 1,
                last: true,
            }),
            Some(run) => run.last = false,
            None => {}
        }
        offset += size;
    }
    runs
}

fn decompress_serial(bytes: &[u8]) -> Result<Vec<u8>, BgzfError> {
    let mut reader = BgzfReader::new(bytes);
    let mut out = Vec::new();
    while let Some(block) = reader.next_block()? {
        out.extend_from_slice(&block.data);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn stream(len: usize) -> Vec<u8> {
        let payload: Vec<u8> = (0..len).map(|i| (i * 7 % 251) as u8).collect();
        let mut w = crate::BgzfWriter::new(Vec::new());
        w.write_all(&payload).unwrap();
        w.into_inner().unwrap()
    }

    /// What the reader answered before libdeflate was in front of zlib: one block through zlib alone.
    fn zlib_answer(block: &[u8]) -> Result<Vec<u8>, String> {
        let end = block.len() - BLOCK_FOOTER_LENGTH;
        let size = u32::from_le_bytes(block[end + 4..end + 8].try_into().unwrap()) as usize;
        let mut data = Vec::with_capacity(size);
        Decompress::new(false)
            .decompress_vec(
                &block[BLOCK_HEADER_LENGTH..end],
                &mut data,
                FlushDecompress::Finish,
            )
            .map_err(|e| BgzfError::Inflate(e.to_string()).to_string())?;
        if data.len() != size {
            return Err(BgzfError::BlockSizeDisagreement {
                declared: size,
                actual: data.len(),
            }
            .to_string());
        }
        Ok(data)
    }

    /// Every way of damaging a block answers as zlib alone did: bytes for bytes, message for
    /// message. A flipped CRC is the case that matters most, since htsjdk does not check one: the
    /// reader must still hand over the block.
    #[test]
    fn a_damaged_block_answers_as_zlib_alone_did() {
        let mut seed = 3u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize
        };
        for payload in [
            b"ACGTTGCAACGT".repeat(40),
            (0..600).map(|_| next() as u8).collect::<Vec<u8>>(),
            (0..600).map(|_| b"ACGTN"[next() % 5]).collect::<Vec<u8>>(),
        ] {
            let mut writer = crate::BgzfWriter::new(Vec::new());
            writer.write_all(&payload).unwrap();
            let stream = writer.into_inner().unwrap();
            let (length, _) = block_frame(&stream).unwrap().unwrap();
            for byte in BLOCK_HEADER_LENGTH..length {
                for bit in 0..8 {
                    let mut block = stream[..length].to_vec();
                    block[byte] ^= 1 << bit;
                    // A declared size this damage made absurd would size a buffer in either path.
                    let footer = length - BLOCK_FOOTER_LENGTH;
                    let size =
                        u32::from_le_bytes(block[footer + 4..footer + 8].try_into().unwrap());
                    if size > 1 << 20 {
                        continue;
                    }
                    let got = BgzfReader::new(&block[..])
                        .next_block()
                        .map(|answer| answer.unwrap().data)
                        .map_err(|e| e.to_string());
                    assert_eq!(got, zlib_answer(&block), "byte {byte} bit {bit}");
                }
            }
        }
    }

    /// The parallel path against the serial loop it replaces, on whole and damaged streams.
    #[test]
    fn parallel_inflate_answers_as_the_serial_loop_does() {
        let good = stream(1 << 20);
        assert_eq!(
            decompress_all(&good).unwrap(),
            decompress_serial(&good).unwrap()
        );

        // A corrupted deflate body in the third block, a truncated tail, and both at once: the
        // serial loop stops at the earliest, and so must the parallel one.
        let (first, _) = block_frame(&good).unwrap().unwrap();
        let (second, _) = block_frame(&good[first..]).unwrap().unwrap();
        let mut corrupt = good.clone();
        corrupt[first + second + BLOCK_HEADER_LENGTH + 3] ^= 0xff;
        let truncated = &good[..good.len() - 40];
        let mut both = corrupt.clone();
        both.truncate(both.len() - 40);
        for damaged in [&corrupt[..], truncated, &both[..]] {
            let parallel = decompress_all(damaged).unwrap_err().to_string();
            let serial = decompress_serial(damaged).unwrap_err().to_string();
            assert_eq!(parallel, serial);
        }
    }

    /// What a reader answers, call by call: blocks through `next_block`, then reads of a few
    /// sizes with the pointer after each, refusals included, a few calls past each refusal.
    fn trace(stream: &[u8], threads: usize) -> Vec<String> {
        let mut seen = Vec::new();
        let mut blocks = BgzfReader::with_threads(stream, threads);
        for _ in 0..64 {
            match blocks.next_block() {
                Ok(None) => {
                    seen.push("end".to_string());
                    break;
                }
                Ok(Some(b)) => seen.push(format!(
                    "{} {} {} {:x}",
                    b.block_address,
                    b.block_compressed_size,
                    b.data.len(),
                    b.data
                        .iter()
                        .fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(x as u64))
                )),
                Err(e) => seen.push(format!("refused {e}")),
            }
        }
        let mut reader = BgzfReader::with_threads(stream, threads);
        let mut buffer = vec![0u8; 70_000];
        let mut refusals = 0;
        for call in 0..2000 {
            let size = [1, 999, 70_000, 4][call % 4];
            match reader.read(&mut buffer[..size]) {
                Ok(0) => {
                    seen.push(format!("eof {}", reader.virtual_pos()));
                    break;
                }
                Ok(n) => seen.push(format!("{n} {} {}", buffer[n - 1], reader.virtual_pos())),
                Err(e) => {
                    seen.push(format!("error {e} {}", reader.virtual_pos()));
                    refusals += 1;
                    if refusals == 3 {
                        break;
                    }
                }
            }
        }
        seen
    }

    /// Reading ahead on any number of threads answers as the serial reader does, call for call,
    /// pointers included, on whole, concatenated, cut and damaged streams.
    #[test]
    fn reading_ahead_answers_as_the_serial_reader_does() {
        let good = stream(1 << 20);
        let (first, _) = block_frame(&good).unwrap().unwrap();
        let (second, _) = block_frame(&good[first..]).unwrap().unwrap();
        let third = first + second;
        let mut inflate = good.clone();
        inflate[third + BLOCK_HEADER_LENGTH + 3] ^= 0xff;
        let mut magic = good.clone();
        magic[third] ^= 1;
        let mut length = good.clone();
        length[third + 16] = 3;
        let mut crc = good.clone();
        crc[third + second - 8] ^= 1;
        let concatenated = [good.clone(), good.clone()].concat();
        let cases = [
            good.clone(),
            concatenated,
            good[..good.len() - 40].to_vec(),
            good[..third + 10].to_vec(),
            inflate,
            magic,
            length,
            crc,
            Vec::new(),
            crate::EMPTY_GZIP_BLOCK.to_vec(),
        ];
        for (i, case) in cases.iter().enumerate() {
            let serial = trace(case, 1);
            for threads in [2, 3, 8] {
                assert_eq!(trace(case, threads), serial, "case {i}, {threads} threads");
            }
        }
    }

    /// The rule [`read_fully_ends_early`] states over `empty_block_runs` is the one `BgzfReader`
    /// answers call by call, on random files of random runs read in random fields.
    #[test]
    fn the_rule_over_runs_is_the_readers() {
        use std::io::Write;
        let mut seed = 11u64;
        let mut next = move |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % n
        };
        let raw: Vec<u8> = (0..3000).map(|i| (i % 251) as u8).collect();
        for _ in 0..400 {
            let mut cuts: Vec<usize> = (0..next(5)).map(|_| next(raw.len() + 1)).collect();
            cuts.sort();
            let mut file = Vec::new();
            let mut at = 0;
            for &cut in &cuts {
                let mut w = crate::BgzfWriter::new(Vec::new());
                w.write_all(&raw[at..cut]).unwrap();
                file.extend(w.into_inner_without_terminator().unwrap());
                for _ in 0..1 + next(3) {
                    file.extend_from_slice(&crate::EMPTY_GZIP_BLOCK);
                }
                at = cut;
            }
            let mut w = crate::BgzfWriter::new(Vec::new());
            w.write_all(&raw[at..]).unwrap();
            file.extend(w.into_inner().unwrap());
            let runs = empty_block_runs(&file);

            let mut reader = BgzfReader::new(&file[..]);
            let mut from = 0;
            while from < raw.len() {
                let to = (from + 1 + next(700)).min(raw.len());
                let mut field = vec![0u8; to - from];
                let mut got = 0;
                let ended = loop {
                    if got == field.len() {
                        break false;
                    }
                    match reader.read(&mut field[got..]).unwrap() {
                        0 => break true,
                        n => got += n,
                    }
                };
                assert_eq!(
                    ended,
                    read_fully_ends_early(&runs, from, to),
                    "{cuts:?} [{from}, {to})"
                );
                if ended {
                    break;
                }
                assert_eq!(field, raw[from..to]);
                from = to;
            }
        }
    }
}
