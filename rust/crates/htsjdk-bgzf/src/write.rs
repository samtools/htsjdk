//! BGZF write path, byte-identical to htsjdk's `BlockCompressedOutputStream`.
//!
//! # Which deflater, which is not a detail of the framing
//!
//! `BlockCompressedOutputStream` deflates through a **static** `defaultDeflaterFactory`, and GATK
//! replaces it: everything it writes without `--use-jdk-deflater` is Intel's GKL and not the JDK's
//! zlib. The framing is identical either way and the bytes are not, so a writer that only knew one
//! of them could reproduce htsjdk's own output and none of GATK's. [`Deflater`] is that choice,
//! and [`Deflater::Libdeflate`] is the default because it is what htsjdk 5.0.0's factory returns.
//!
//! Ported from htsjdk 4.2.0
//! `src/main/java/htsjdk/samtools/util/BlockCompressedOutputStream.java`
//! (`deflateBlock`, `writeGzipBlock`, `flush`, `close`), with [`Deflater::Libdeflate`] from htsjdk
//! 5.0.0's `LibdeflateDeflater` and jlibdeflate 0.1.0's native `deflateCompress`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{self, Write};
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc;

use gkl_deflate::{Flavour, ReusableDeflater};

use crate::{
    vfp, BGZF_ID1, BGZF_ID2, BGZF_LEN, BLOCK_FOOTER_LENGTH, BLOCK_HEADER_LENGTH,
    COMPRESSED_BUFFER_SIZE, DEFAULT_COMPRESSION_LEVEL, DEFAULT_UNCOMPRESSED_BLOCK_SIZE,
    EMPTY_GZIP_BLOCK, GZIP_CM_DEFLATE, GZIP_FLG, GZIP_ID1, GZIP_ID2, GZIP_OS_UNKNOWN, GZIP_XFL,
    GZIP_XLEN,
};

/// Which implementation deflates a block, which decides its bytes and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Deflater {
    /// `java.util.zip.Deflater`: htsjdk's factory when libdeflate's native library does not load
    /// or `samjdk.use_libdeflate` is false.
    Jdk,
    /// Intel's GKL, which GATK installs as the default factory: zlib 1.2.13 carrying Intel's
    /// `deflate_medium` patch above level two, and ISA-L igzip at one and two.
    /// Both are ported, so every level answers on every CPU (gkl-deflate's decision 0050).
    Gkl,
    /// libdeflate v1.25, which htsjdk 5.0.0's own `DeflaterFactory` returns whenever its native
    /// library loads (`samjdk.use_libdeflate`, true by default). So it is what Picard 3.5.0 writes
    /// with `USE_JDK_DEFLATER=true`, despite the name: that argument only stops Picard installing
    /// GKL, and the factory left in place is htsjdk's. The default, as it is htsjdk's.
    #[default]
    Libdeflate,
}

/// A libdeflate compressor at one level: `LibdeflateCompressor` in jlibdeflate, which
/// `LibdeflateDeflater` keeps for the life of the stream.
struct LibdeflateState(std::ptr::NonNull<libdeflate_sys::libdeflate_compressor>);

// The compressor is plain heap state that libdeflate never shares; it may move between threads,
// it is just never used from two at once, which `&mut self` already rules out.
unsafe impl Send for LibdeflateState {}

impl LibdeflateState {
    fn new(level: u32) -> io::Result<Self> {
        // SAFETY: any level 0..=12 is valid, and `with_deflater` has already bounded it to 0..=9.
        let raw = unsafe { libdeflate_sys::libdeflate_alloc_compressor(level as std::ffi::c_int) };
        std::ptr::NonNull::new(raw)
            .map(LibdeflateState)
            .ok_or_else(|| io::Error::other("libdeflate could not allocate a compressor"))
    }

    /// `libdeflate_deflate_compress` into exactly `avail` bytes: the length written, or `None` when
    /// it does not fit, which is jlibdeflate's -1 and leaves `LibdeflateDeflater.finished()` false.
    fn compress(&mut self, input: &[u8], out: &mut Vec<u8>, avail: usize) -> Option<usize> {
        out.clear();
        out.resize(avail, 0);
        // SAFETY: both pointers are valid for the lengths passed, and the compressor is ours.
        let written = unsafe {
            libdeflate_sys::libdeflate_deflate_compress(
                self.0.as_ptr(),
                input.as_ptr().cast(),
                input.len(),
                out.as_mut_ptr().cast(),
                avail,
            )
        };
        out.truncate(written);
        (written != 0).then_some(written)
    }
}

impl Drop for LibdeflateState {
    fn drop(&mut self) {
        // SAFETY: allocated by `libdeflate_alloc_compressor` and freed exactly once, here.
        unsafe { libdeflate_sys::libdeflate_free_compressor(self.0.as_ptr()) }
    }
}

/// The per-thread deflater state a block is compressed with: htsjdk's `deflater` field, reused
/// and reset between blocks, plus libdeflate's compressor. Both are built on first use, because a
/// stream only ever touches the one its [`Deflater`] names.
#[derive(Default)]
struct DeflaterStates {
    /// The level both states were built at. A state built at another level is rebuilt rather than
    /// reused, which only matters to a worker thread that serves writers at different levels.
    level: Option<u32>,
    jdk: Option<ReusableDeflater>,
    gkl: Option<ReusableDeflater>,
    libdeflate: Option<LibdeflateState>,
}

impl DeflaterStates {
    fn at_level(&mut self, level: u32) -> &mut Self {
        if self.level != Some(level) {
            *self = Self {
                level: Some(level),
                ..Self::default()
            };
        }
        self
    }
}

/// Ports `deflateBlock` up to the framing: the deflated payload of one block, which depends on the
/// block's uncompressed bytes, the level and the deflater, and on nothing else. That is what lets
/// [`BgzfWriter`] deflate blocks on any thread and still write the bytes a serial writer would.
///
/// The fallback condition is subtle and must mirror Java exactly. htsjdk deflates into a
/// fixed `compressedBuffer` of [`COMPRESSED_BUFFER_SIZE`] bytes and then tests
/// `deflater.finished()`. When the output *exactly* fills that buffer, zlib returns with
/// `avail_out == 0` and cannot signal end-of-stream, so `finished()` is false and the
/// no-compression path is taken even though the data did technically fit.
///
/// Testing `compressed.len() > COMPRESSED_BUFFER_SIZE` instead is wrong at precisely that
/// boundary, and incompressible payloads land on it: 65498 bytes of random data deflate to
/// exactly 65518 at level 1. So the condition is the stream status, never the length.
fn deflate_payload(
    input: &[u8],
    level: u32,
    deflater: Deflater,
    states: &mut DeflaterStates,
    compressed: &mut Vec<u8>,
) -> io::Result<()> {
    let states = states.at_level(level);
    // Capacity is the bound, matching Java's fixed-size output array. The vector itself is
    // reused between blocks: `BlockCompressedOutputStream` allocates `compressedBuffer` once
    // in its constructor, and a stream is a long run of blocks.
    compressed.clear();
    compressed.reserve(COMPRESSED_BUFFER_SIZE);
    let fits = match deflater {
        Deflater::Jdk | Deflater::Gkl if level == 0 => {
            compressed.extend_from_slice(&gkl_deflate::stored(input));
            true
        }
        Deflater::Jdk => {
            // One deflater for the life of the stream, reset between blocks, which is what
            // htsjdk's `deflater` field is. `gkl_deflate` is zlib's algorithm, byte for byte at
            // every level (decision 0049): without zlib's streaming state machine or its
            // byte-at-a-time comparisons, the same bytes take a third fewer cycles.
            states
                .jdk
                .get_or_insert_with(|| ReusableDeflater::new(level as usize, Flavour::Jdk))
                .deflate_into(input, compressed);
            // zlib is handed an output array of exactly `COMPRESSED_BUFFER_SIZE` bytes. Output
            // that fills it exactly leaves `deflate` returning before `Z_STREAM_END`, so that length
            // is not finished either: the boundary the comment above is about.
            compressed.len() < COMPRESSED_BUFFER_SIZE
        }
        Deflater::Gkl => {
            states
                .gkl
                .get_or_insert_with(|| {
                    ReusableDeflater::new(level as usize, Flavour::Gkl { sse42: true })
                })
                .deflate_into(input, compressed);
            // htsjdk asks the deflater whether it finished, having given it an output array of
            // exactly `COMPRESSED_BUFFER_SIZE` bytes. A deflater handed a vector never runs
            // out, so the same question is asked of the length: output that would have filled
            // that array is output the JDK path could not have declared finished, EQUAL length
            // included, which is the boundary the comment above is about.
            compressed.len() < COMPRESSED_BUFFER_SIZE
        }
        Deflater::Libdeflate => {
            // One call deflates the whole block, into an output array of exactly
            // `COMPRESSED_BUFFER_SIZE` bytes. Unlike zlib's, libdeflate's answer at that
            // boundary is not ambiguous: output that fills the array exactly was written whole.
            let state = match states.libdeflate.as_mut() {
                Some(state) => state,
                None => states.libdeflate.insert(LibdeflateState::new(level)?),
            };
            state
                .compress(input, compressed, COMPRESSED_BUFFER_SIZE)
                .is_some()
        }
    };

    if !fits {
        // Matches htsjdk's `noCompressionDeflater`, explicitly the plain JDK deflater at
        // NO_COMPRESSION, which predictably yields input + 10 bytes.
        // One final stored block, which `stored_is_zlibs_no_compression` checks.
        compressed.clear();
        compressed.extend_from_slice(&gkl_deflate::stored(input));
    }
    Ok(())
}

/// A block deflated off the writer's thread, waiting its turn to be written.
struct DeflatedBlock {
    compressed: Vec<u8>,
    /// The uncompressed bytes, handed back so the writer can reuse the allocation.
    uncompressed: Vec<u8>,
    crc: u32,
}

/// Deflates one full block on a rayon worker, with that worker's own deflater state.
fn deflate_on_worker(
    uncompressed: Vec<u8>,
    mut compressed: Vec<u8>,
    level: u32,
    deflater: Deflater,
) -> io::Result<DeflatedBlock> {
    thread_local! {
        static STATES: RefCell<DeflaterStates> = RefCell::new(DeflaterStates::default());
    }
    STATES.with_borrow_mut(|states| {
        deflate_payload(&uncompressed, level, deflater, states, &mut compressed)
    })?;
    Ok(DeflatedBlock {
        crc: crate::crc32(&uncompressed),
        compressed,
        uncompressed,
    })
}

/// Writes a BGZF stream whose bytes match `BlockCompressedOutputStream`.
///
/// # Parallel deflation, which does not move a byte
///
/// htsjdk deflates every block on the writing thread. This writer hands each FULL block to a rayon
/// worker instead and writes the results in the order the blocks were filled, so a stream is
/// deflated on every core. The bytes are the serial writer's because nothing a block's deflated
/// payload depends on is shared between blocks: each one is deflated from a reset state, at the
/// stream's level, by the stream's deflater. And the block boundaries do not move: a block still
/// ends where the buffer fills, where the caller flushes, and at [`finish`](Self::finish), and
/// only the first of those is ever deflated off the caller's thread.
///
/// What the queue costs is [`file_pointer`](Self::file_pointer), whose block address is the sum
/// of every compressed block before it. It drains the queue before answering, so it stays exact,
/// and a caller that asks for it on every record gets serial throughput back rather than a wrong
/// offset. One that only needs the pointers later (an indexing BAM writer) asks for
/// [`logical_file_pointer`](Self::logical_file_pointer) instead and resolves them at the end.
pub struct BgzfWriter<W: Write> {
    inner: W,
    buffer: Vec<u8>,
    level: u32,
    deflater: Deflater,
    finished: bool,
    /// Byte offset of the block currently being filled, `mBlockAddress` in htsjdk. Only blocks
    /// already WRITTEN count, which is why [`file_pointer`](Self::file_pointer) drains the queue.
    block_address: u64,
    /// The deflated block, reused between blocks: `compressedBuffer` in htsjdk, allocated once in
    /// the constructor rather than once per block.
    compressed: Vec<u8>,
    /// The deflater state of blocks deflated on the writer's own thread.
    states: DeflaterStates,
    /// Whether full blocks are deflated on rayon's workers.
    parallel: bool,
    /// Full blocks handed to a worker, oldest first, which is the order they are written in.
    in_flight: VecDeque<mpsc::Receiver<io::Result<DeflatedBlock>>>,
    /// How many blocks may be in flight before the writer waits for the oldest.
    max_in_flight: usize,
    /// Both buffers of each written block, reused for the next ones.
    spare: Vec<(Vec<u8>, Vec<u8>)>,
    /// Full blocks not yet handed to a worker, which are already in `in_flight`.
    gathered: Vec<GatheredBlock>,
    /// One block as it goes out, so that it is one write rather than four.
    frame: Vec<u8>,
    /// The start address of every block from the first [`logical_file_pointer`] on, the block
    /// being filled last; empty until that first call.
    ///
    /// shortcut: 8 bytes per block kept until finish (~40 MB per 100 GB BAM); resolve per
    /// reference if that ever matters.
    ///
    /// [`logical_file_pointer`]: Self::logical_file_pointer
    addresses: Vec<u64>,
}

/// The answer for a block in flight. A writer on one of rayon's own workers runs pool jobs while
/// it waits, its blocks among them: blocking there would deadlock a one-thread pool, or a pool
/// whose every worker is a writer waiting.
fn wait_for(
    answer: &mpsc::Receiver<io::Result<DeflatedBlock>>,
) -> Option<io::Result<DeflatedBlock>> {
    loop {
        match answer.try_recv() {
            Ok(deflated) => return Some(deflated),
            Err(mpsc::TryRecvError::Disconnected) => return None,
            Err(mpsc::TryRecvError::Empty) => match rayon::yield_now() {
                Some(rayon::Yield::Executed) => {}
                // Off the pool, or nothing left to run here: the block is on another worker.
                _ => return answer.recv().ok(),
            },
        }
    }
}

/// A block waiting for its worker, and where to send the answer.
struct GatheredBlock {
    block: Vec<u8>,
    compressed: Vec<u8>,
    sender: mpsc::SyncSender<io::Result<DeflatedBlock>>,
}

/// How many blocks a worker is woken for. Deflating one takes a millisecond or two, which is about
/// what a worker spins for before it sleeps again, so one wake-up per block is mostly spinning.
const BLOCKS_PER_JOB: usize = 4;

impl<W: Write> BgzfWriter<W> {
    pub fn new(inner: W) -> Self {
        Self::with_level(inner, DEFAULT_COMPRESSION_LEVEL)
    }

    pub fn with_level(inner: W, level: u32) -> Self {
        Self::with_deflater(inner, level, Deflater::default())
    }

    /// The same writer with the deflater named, which is the only thing that differs between
    /// htsjdk's output and GATK's.
    ///
    /// Full blocks are deflated in parallel whenever rayon has more than one thread to do it on;
    /// [`parallel`](Self::parallel) turns that off, which changes the speed and never the bytes.
    pub fn with_deflater(inner: W, level: u32, deflater: Deflater) -> Self {
        assert!(level <= 9, "compression level must be 0..=9, got {level}");
        let threads = rayon::current_num_threads();
        Self {
            inner,
            buffer: Vec::with_capacity(DEFAULT_UNCOMPRESSED_BLOCK_SIZE),
            compressed: Vec::with_capacity(COMPRESSED_BUFFER_SIZE),
            states: DeflaterStates::default(),
            level,
            deflater,
            finished: false,
            block_address: 0,
            parallel: threads > 1,
            in_flight: VecDeque::new(),
            // Enough to keep every worker busy while the caller fills the next blocks, and few
            // enough that the queue stays a few megabytes.
            max_in_flight: threads * 4,
            spare: Vec::new(),
            gathered: Vec::new(),
            frame: Vec::new(),
            addresses: Vec::new(),
        }
    }

    /// Deflates full blocks on rayon's workers (`true`) or on the writing thread (`false`).
    /// Either way the stream's bytes are the same.
    pub fn parallel(mut self, parallel: bool) -> Self {
        self.parallel = parallel;
        self
    }

    /// Ports `deflateBlock` for the block being filled, on the writer's own thread, after every
    /// block in flight. Returns the total framed block size, or 0 when nothing is buffered.
    fn deflate_block(&mut self) -> io::Result<usize> {
        self.drain()?;
        if self.buffer.is_empty() {
            return Ok(0);
        }

        let mut compressed = std::mem::take(&mut self.compressed);
        deflate_payload(
            &self.buffer,
            self.level,
            self.deflater,
            &mut self.states,
            &mut compressed,
        )?;
        let crc = crate::crc32(&self.buffer);
        let total = self.write_gzip_block(&compressed, self.buffer.len(), crc)?;
        self.compressed = compressed;
        self.buffer.clear();
        Ok(total)
    }

    /// The buffer is full: deflate it here, or hand it to a worker and carry on filling the next.
    fn block_full(&mut self) -> io::Result<()> {
        if !self.parallel {
            return self.deflate_block().map(drop);
        }
        let (next, compressed) = self.spare.pop().unwrap_or_else(|| {
            (
                Vec::with_capacity(DEFAULT_UNCOMPRESSED_BLOCK_SIZE),
                Vec::with_capacity(COMPRESSED_BUFFER_SIZE),
            )
        });
        let block = std::mem::replace(&mut self.buffer, next);
        let (sender, receiver) = mpsc::sync_channel(1);
        self.gathered.push(GatheredBlock {
            block,
            compressed,
            sender,
        });
        self.in_flight.push_back(receiver);
        if self.gathered.len() >= BLOCKS_PER_JOB {
            self.hand_over();
        }
        self.write_deflated(false)
    }

    /// Gives the gathered blocks to a worker. Whatever waits for a block has to come through here
    /// first, or it would wait for a block no worker has been told about.
    fn hand_over(&mut self) {
        if self.gathered.is_empty() {
            return;
        }
        let gathered = std::mem::take(&mut self.gathered);
        let (level, deflater) = (self.level, self.deflater);
        // Measured against writer-owned threads sleeping on a channel (with and without a
        // USER_INITIATED QoS on macOS): those retire 1% fewer instructions and cost 4-7% more
        // user+sys CPU at 4 and 16 threads on a BAM write, the wake-ups dearer than rayon's spin.
        rayon::spawn(move || {
            for GatheredBlock {
                block,
                compressed,
                sender,
            } in gathered
            {
                // A panic on a rayon worker aborts the process; the writer's caller is told instead.
                let deflated = panic::catch_unwind(AssertUnwindSafe(|| {
                    deflate_on_worker(block, compressed, level, deflater)
                }))
                .unwrap_or_else(|_| Err(io::Error::other("a BGZF block's deflater panicked")));
                // The writer may have been dropped, and with it the receiver: nothing is waiting.
                let _ = sender.send(deflated);
            }
        });
    }

    /// Writes the blocks in flight, in order: those already deflated, then, when the queue is over
    /// its bound or `all` is asked for, the oldest ones as they finish.
    fn write_deflated(&mut self, all: bool) -> io::Result<()> {
        if all || self.in_flight.len() > self.max_in_flight {
            self.hand_over();
        }
        while let Some(oldest) = self.in_flight.front() {
            let deflated = if all || self.in_flight.len() > self.max_in_flight {
                wait_for(oldest)
            } else {
                match oldest.try_recv() {
                    Ok(deflated) => Some(deflated),
                    Err(mpsc::TryRecvError::Empty) => return Ok(()),
                    Err(mpsc::TryRecvError::Disconnected) => None,
                }
            };
            self.in_flight.pop_front();
            let block = deflated
                .unwrap_or_else(|| Err(io::Error::other("a BGZF block's deflater vanished")))?;
            self.write_gzip_block(&block.compressed, block.uncompressed.len(), block.crc)?;
            let mut uncompressed = block.uncompressed;
            uncompressed.clear();
            self.spare.push((uncompressed, block.compressed));
        }
        Ok(())
    }

    /// Writes every block in flight, so the stream holds everything but the buffer.
    fn drain(&mut self) -> io::Result<()> {
        self.write_deflated(true)
    }

    /// Ports `writeGzipBlock`, and advances the block address past it. All multi-byte fields are
    /// little-endian.
    fn write_gzip_block(
        &mut self,
        compressed: &[u8],
        uncompressed_size: usize,
        crc: u32,
    ) -> io::Result<usize> {
        let total = compressed.len() + BLOCK_HEADER_LENGTH + BLOCK_FOOTER_LENGTH;

        let mut header = [0u8; BLOCK_HEADER_LENGTH];
        header[0] = GZIP_ID1;
        header[1] = GZIP_ID2;
        header[2] = GZIP_CM_DEFLATE;
        header[3] = GZIP_FLG;
        // header[4..8] MTIME stays zero, which is what makes the output reproducible
        header[8] = GZIP_XFL;
        header[9] = GZIP_OS_UNKNOWN;
        header[10..12].copy_from_slice(&GZIP_XLEN.to_le_bytes());
        header[12] = BGZF_ID1;
        header[13] = BGZF_ID2;
        header[14..16].copy_from_slice(&BGZF_LEN.to_le_bytes());
        // "I don't know why we store block size - 1, but that is what the spec says" (htsjdk)
        header[16..18].copy_from_slice(&((total - 1) as u16).to_le_bytes());

        // One write: three of the four would have been a system call for a few bytes wherever the
        // stream is not buffered, and a `BufWriter` would have split the block around its payload.
        self.frame.clear();
        self.frame.reserve(total);
        self.frame.extend_from_slice(&header);
        self.frame.extend_from_slice(compressed);
        self.frame.extend_from_slice(&crc.to_le_bytes());
        self.frame
            .extend_from_slice(&(uncompressed_size as u32).to_le_bytes());
        self.inner.write_all(&self.frame)?;
        self.block_address += total as u64;
        if !self.addresses.is_empty() {
            self.addresses.push(self.block_address);
        }
        Ok(total)
    }

    /// `BlockCompressedOutputStream.getFilePointer()`: the virtual file pointer at the current
    /// write position.
    ///
    /// The upper 48 bits are the compressed byte offset of the block being filled; the lower 16
    /// are the offset into that block's *uncompressed* payload. Taken before and after writing a
    /// record, the pair is exactly the chunk the BAM index stores.
    ///
    /// The offset of the block being filled is the size of every block before it, so the blocks
    /// in flight are written first, which is where the error comes from. A caller that asks on
    /// every record therefore deflates serially; it never gets an offset that is wrong.
    pub fn file_pointer(&mut self) -> io::Result<u64> {
        self.drain()?;
        // The buffer never exceeds DEFAULT_UNCOMPRESSED_BLOCK_SIZE (65498), which fits the
        // 16-bit offset field, so this cannot fail in practice.
        Ok(
            vfp::make_file_pointer(self.block_address, self.buffer.len() as u32)
                .expect("block offset is bounded by the uncompressed block size"),
        )
    }

    /// A stand-in for [`file_pointer`](Self::file_pointer) that does not wait for the blocks in
    /// flight: the block is named by its sequence number rather than its address, and
    /// [`resolve_file_pointer`](Self::resolve_file_pointer) turns it into the real pointer once
    /// that block is written.
    ///
    /// Block `n` (counted from the first call) is address `2 * (n + 1)`. The map to real pointers
    /// is strictly increasing, so every comparison a BAM index makes answers the same; the stride
    /// of two keeps `are_in_same_or_adjacent_blocks` (`b1 + 1 == b2`) false across blocks, as it
    /// is for byte offsets; and starting at two leaves 0 and -1 free for the index's fillers.
    pub fn logical_file_pointer(&mut self) -> io::Result<u64> {
        if self.addresses.is_empty() {
            self.drain()?;
            self.addresses.push(self.block_address);
        }
        let seq = (self.addresses.len() - 1 + self.in_flight.len()) as u64;
        Ok(
            vfp::make_file_pointer(2 * (seq + 1), self.buffer.len() as u32)
                .expect("block offset is bounded by the uncompressed block size"),
        )
    }

    /// The real virtual file pointer for one [`logical_file_pointer`](Self::logical_file_pointer)
    /// returned, whose block must have been written ([`finish`](Self::finish) writes them all).
    /// 0 is no block and is returned as it is.
    pub fn resolve_file_pointer(&self, logical: u64) -> u64 {
        let block = vfp::block_address(logical);
        if block == 0 {
            return logical;
        }
        let address = self.addresses[(block / 2 - 1) as usize];
        vfp::make_file_pointer(address, vfp::block_offset(logical) as u32)
            .expect("a written block's address fits a virtual file pointer")
    }

    /// Flushes any buffered data and appends the BGZF terminator block, as
    /// `close(writeTerminatorBlock = true)` does.
    pub fn finish(&mut self) -> io::Result<()> {
        if self.finished {
            return Ok(());
        }
        self.deflate_block()?;
        self.inner.write_all(&EMPTY_GZIP_BLOCK)?;
        self.inner.flush()?;
        self.finished = true;
        Ok(())
    }

    pub fn into_inner(mut self) -> io::Result<W> {
        self.finish()?;
        Ok(self.inner)
    }

    /// Flushes any buffered bytes as a block, then returns the inner writer **without** appending
    /// the EOF terminator block. This is what `BAMFileWriter.writeHeader(OutputStream)` needs: it
    /// wraps the stream in a `BlockCompressedOutputStream`, writes the header, and calls `flush()`
    /// only, never `close()`, so the header is a complete block boundary with no terminator (the
    /// terminator comes later, from whatever is appended after it).
    pub fn into_inner_without_terminator(mut self) -> io::Result<W> {
        self.flush()?;
        Ok(self.inner)
    }
}

impl<W: Write> Write for BgzfWriter<W> {
    fn write(&mut self, mut data: &[u8]) -> io::Result<usize> {
        let n = data.len();
        while !data.is_empty() {
            let free = DEFAULT_UNCOMPRESSED_BLOCK_SIZE - self.buffer.len();
            let take = free.min(data.len());
            self.buffer.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buffer.len() == DEFAULT_UNCOMPRESSED_BLOCK_SIZE {
                self.block_full()?;
            }
        }
        Ok(n)
    }

    /// Ports htsjdk's `flush()`, which is **not** a no-op on the byte stream: it emits the
    /// buffered bytes as a block, creating a block boundary at the flush point. A caller that
    /// flushes mid-stream therefore gets a different (still valid) block layout, and the port
    /// must reproduce that rather than silently deferring.
    fn flush(&mut self) -> io::Result<()> {
        // Drains the blocks in flight even when the buffer is empty: a flush promises the inner
        // writer everything written so far.
        self.deflate_block()?;
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decompress_all, EMPTY_GZIP_BLOCK};
    use std::io::Write;

    #[test]
    fn into_inner_without_terminator_omits_the_eof_block_but_keeps_the_data() {
        let payload = b"BAM\x01some header bytes";

        let mut w = BgzfWriter::new(Vec::new());
        w.write_all(payload).unwrap();
        let without = w.into_inner_without_terminator().unwrap();

        let mut w2 = BgzfWriter::new(Vec::new());
        w2.write_all(payload).unwrap();
        let with = w2.into_inner().unwrap();

        // The terminated stream is exactly the un-terminated one followed by the EOF block.
        assert_eq!(with.len(), without.len() + EMPTY_GZIP_BLOCK.len());
        assert_eq!(&with[..without.len()], &without[..]);
        assert!(!without.ends_with(&EMPTY_GZIP_BLOCK));
        // Both decompress to the same payload.
        assert_eq!(decompress_all(&without).unwrap(), payload);
    }

    /// `COMPRESSION_LEVEL=0` under GKL is GKL's zlib storing: one final stored block per BGZF
    /// block, which is what Picard 3.5.0 writes (measured on a 3,000-record SortSam, where GKL and
    /// libdeflate agree byte for byte). Level 0 is not igzip's, so it never needs ISA-L.
    #[test]
    fn gkl_level_zero_stores_each_block_whole() {
        let payload: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
        let mut w = BgzfWriter::with_deflater(Vec::new(), 0, Deflater::Gkl);
        w.write_all(&payload).unwrap();
        let file = w.into_inner().unwrap();
        assert_eq!(decompress_all(&file).unwrap(), payload);
        // The first block: a full 65,498 bytes behind a stored-block header.
        let length = DEFAULT_UNCOMPRESSED_BLOCK_SIZE as u16;
        assert_eq!(file[18], 0x01);
        assert_eq!(&file[19..21], &length.to_le_bytes());
        assert_eq!(&file[21..23], &(!length).to_le_bytes());
        assert_eq!(&file[23..23 + 16], &payload[..16]);
    }

    /// GKL's igzip levels answer in every build, with bytes that inflate back.
    #[test]
    fn gkl_levels_one_and_two_answer_everywhere() {
        for level in [1, 2] {
            let mut w = BgzfWriter::with_deflater(Vec::new(), level, Deflater::Gkl);
            w.write_all(b"chr1\t100\t.\tA\tC\n").unwrap();
            assert_eq!(
                decompress_all(&w.into_inner().unwrap()).unwrap(),
                b"chr1\t100\t.\tA\tC\n"
            );
        }
    }

    /// The deflater changes the block's bytes and nothing else about the file.
    ///
    /// The GKL path's own agreement with the reference is measured where a GKL oracle exists,
    /// which is `gkl-deflate`'s suites and `gatk-rs`'s goldens; what is asserted here is that this
    /// writer frames what that crate produced, and that the framing is otherwise untouched.
    #[test]
    fn the_gkl_deflater_frames_gkl_bytes_and_changes_nothing_else() {
        // Text rather than random bytes: the two implementations agree on incompressible input.
        let payload: Vec<u8> = std::iter::repeat_n(&b"chr1\t100\t.\tA\tC\t.\t.\t.\n"[..], 40)
            .flatten()
            .copied()
            .collect();

        let mut jdk =
            BgzfWriter::with_deflater(Vec::new(), DEFAULT_COMPRESSION_LEVEL, Deflater::Jdk);
        jdk.write_all(&payload).unwrap();
        let jdk = jdk.into_inner().unwrap();

        let mut gkl =
            BgzfWriter::with_deflater(Vec::new(), DEFAULT_COMPRESSION_LEVEL, Deflater::Gkl);
        gkl.write_all(&payload).unwrap();
        let gkl = gkl.into_inner().unwrap();

        assert_ne!(jdk, gkl, "the two deflaters do not agree on this payload");
        assert_eq!(decompress_all(&jdk).unwrap(), payload);
        assert_eq!(decompress_all(&gkl).unwrap(), payload);
        // The block's payload is what `gkl-deflate` produced, framed: the header, the CRC and the
        // uncompressed length are the format's and are not the deflater's to change.
        let deflated = gkl_deflate::deflate_gkl(&payload, DEFAULT_COMPRESSION_LEVEL as usize);
        let framed = BLOCK_HEADER_LENGTH + deflated.len() + BLOCK_FOOTER_LENGTH;
        assert_eq!(
            &gkl[BLOCK_HEADER_LENGTH..BLOCK_HEADER_LENGTH + deflated.len()],
            &deflated[..]
        );
        assert_eq!(&gkl[framed..], &EMPTY_GZIP_BLOCK[..]);
        // Both files end with the terminator, and only the middle differs.
        assert!(jdk.ends_with(&EMPTY_GZIP_BLOCK));
    }

    /// The bytes `gkl_deflate::stored` stands in for: zlib at level 0, finishing one call.
    /// However the blocks were deflated, each one reaches the stream in one write, and a writer that
    /// stops gathering blocks halfway through a job still answers with all of them.
    #[test]
    fn a_block_is_one_write_and_gathered_blocks_are_never_forgotten() {
        struct Counting(Vec<u8>, usize);
        impl Write for Counting {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                self.0.extend_from_slice(data);
                self.1 += 1;
                Ok(data.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let payload: Vec<u8> = (0..DEFAULT_UNCOMPRESSED_BLOCK_SIZE * 7 + 123)
            .map(|i| (i * i % 251) as u8)
            .collect();
        let mut serial = Vec::new();
        for parallel in [false, true] {
            let mut writer = BgzfWriter::new(Counting(Vec::new(), 0)).parallel(parallel);
            writer.write_all(&payload).unwrap();
            let pointer = writer.file_pointer().unwrap();
            assert!(pointer >> 16 > 0, "seven full blocks are on the stream");
            let out = writer.into_inner().unwrap();
            let blocks = 7 + 1 + 1;
            assert_eq!(out.1, blocks, "parallel = {parallel}");
            if parallel {
                assert_eq!(out.0, serial);
            }
            serial = out.0;
        }
    }

    #[test]
    fn stored_is_zlibs_no_compression() {
        use flate2::{Compress, Compression, FlushCompress, Status};
        for size in [0usize, 1, 2, 5, 100, 65_497, 65_498] {
            let input: Vec<u8> = (0..size).map(|i| (i * 31 % 251) as u8).collect();
            let mut out = Vec::with_capacity(COMPRESSED_BUFFER_SIZE);
            let status = Compress::new(Compression::none(), false)
                .compress_vec(&input, &mut out, FlushCompress::Finish)
                .unwrap();
            assert_eq!(status, Status::StreamEnd);
            assert_eq!(out, gkl_deflate::stored(&input), "{size} bytes");
        }
    }

    /// `Deflater::Jdk`, against the C zlib it replaced, on what a block can hold: bases, qualities,
    /// noise and the boundary where the output fills the compressed buffer exactly.
    #[test]
    fn the_jdk_deflater_is_zlib_at_every_level() {
        use flate2::{Compress, Compression, FlushCompress, Status};
        let mut seed = 11u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as u8
        };
        let bases: Vec<u8> = (0..65_498)
            .map(|_| b"ACGTN"[(next() % 5) as usize])
            .collect();
        let quals: Vec<u8> = (0..65_498).map(|_| next() % 41).collect();
        let noise: Vec<u8> = (0..65_498).map(|_| next()).collect();
        let text: Vec<u8> = (0..65_498).map(|i| b"chr1\t100\tA\tT\n"[i % 13]).collect();
        for input in [&bases, &quals, &noise, &text] {
            for level in 0..=9 {
                let mut expected = Vec::with_capacity(COMPRESSED_BUFFER_SIZE);
                let status = Compress::new(Compression::new(level), false)
                    .compress_vec(input, &mut expected, FlushCompress::Finish)
                    .unwrap();
                if status != Status::StreamEnd {
                    expected.clear();
                    Compress::new(Compression::none(), false)
                        .compress_vec(input, &mut expected, FlushCompress::Finish)
                        .unwrap();
                }
                let mut compressed = Vec::new();
                let mut states = DeflaterStates::default();
                deflate_payload(input, level, Deflater::Jdk, &mut states, &mut compressed).unwrap();
                assert_eq!(compressed, expected, "level {level}");
            }
        }
    }

    /// libdeflate writes its own bytes, which decompress to the input at every level BGZF accepts,
    /// for text and for incompressible data alike. Whether they are htsjdk 5.0.0's is measured
    /// against Picard 3.5.0 by picard-rs, whose `USE_JDK_DEFLATER=true` reaches this deflater.
    #[test]
    fn the_libdeflate_deflater_round_trips_at_every_level() {
        let text: Vec<u8> = std::iter::repeat_n(&b"chr1\t100\t.\tA\tC\t.\t.\t.\n"[..], 4000)
            .flatten()
            .copied()
            .collect();
        // A linear congruential generator: incompressible enough to reach libdeflate's stored
        // blocks, and the same bytes on every run.
        let mut state = 0x2545_f491_u32;
        let noise: Vec<u8> = (0..200_000)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect();
        for payload in [&text, &noise] {
            for level in 0..=9 {
                let mut writer = BgzfWriter::with_deflater(Vec::new(), level, Deflater::Libdeflate);
                writer.write_all(payload).unwrap();
                let written = writer.into_inner().unwrap();
                assert_eq!(&decompress_all(&written).unwrap(), payload, "level {level}");
                assert!(written.ends_with(&EMPTY_GZIP_BLOCK));
            }
        }

        let mut jdk =
            BgzfWriter::with_deflater(Vec::new(), DEFAULT_COMPRESSION_LEVEL, Deflater::Jdk);
        jdk.write_all(&text).unwrap();
        let mut libdeflate =
            BgzfWriter::with_deflater(Vec::new(), DEFAULT_COMPRESSION_LEVEL, Deflater::Libdeflate);
        libdeflate.write_all(&text).unwrap();
        assert_ne!(
            jdk.into_inner().unwrap(),
            libdeflate.into_inner().unwrap(),
            "libdeflate and zlib do not agree on this payload"
        );
    }

    /// Deflating blocks on rayon's workers writes the serial writer's bytes, for every deflater at
    /// every level, and every virtual file pointer agrees too.
    ///
    /// The input is a few megabytes of text and noise, so both the deflated and the stored
    /// (`noCompressionDeflater`) paths are taken on worker threads, written in pieces of uneven
    /// size with explicit flushes between them, so block boundaries fall both where the buffer
    /// fills and where the caller says. The file pointers are asked for mid-stream, which drains
    /// the queue there, and the stream carries on in parallel after it.
    #[test]
    fn parallel_deflation_writes_the_serial_bytes_for_every_deflater_and_level() {
        let text: Vec<u8> = (0..80_000u32)
            .flat_map(|i| {
                format!("chr{}\t{}\t.\tA\tC\t{}\t.\t.\n", i % 23, i * 37, i % 61).into_bytes()
            })
            .collect();
        let mut state = 0x2545_f491_u32;
        let noise: Vec<u8> = (0..1_500_000)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect();
        let payload: Vec<u8> = [&text[..], &noise[..], &text[..text.len() / 2]].concat();
        assert!(payload.len() > 4_000_000, "{}", payload.len());

        /// Writes the payload in pieces of growing, uneven sizes, flushing after every seventh
        /// and taking the file pointer after every eleventh.
        fn write(
            payload: &[u8],
            level: u32,
            deflater: Deflater,
            parallel: bool,
        ) -> (Vec<u8>, Vec<u64>) {
            let mut writer =
                BgzfWriter::with_deflater(Vec::new(), level, deflater).parallel(parallel);
            let mut pointers = Vec::new();
            let mut rest = payload;
            let mut piece = 0usize;
            while !rest.is_empty() {
                piece += 1;
                let take = (piece * 7919 % 200_003 + 1).min(rest.len());
                writer.write_all(&rest[..take]).unwrap();
                rest = &rest[take..];
                if piece.is_multiple_of(7) {
                    writer.flush().unwrap();
                }
                if piece.is_multiple_of(11) {
                    pointers.push(writer.file_pointer().unwrap());
                }
            }
            pointers.push(writer.file_pointer().unwrap());
            (writer.into_inner().unwrap(), pointers)
        }

        let pools: Vec<_> = [1, 4, 8]
            .map(|threads| {
                rayon::ThreadPoolBuilder::new()
                    .num_threads(threads)
                    .build()
                    .unwrap()
            })
            .into();
        for deflater in [Deflater::Jdk, Deflater::Gkl, Deflater::Libdeflate] {
            for level in 0..=9 {
                let serial = write(&payload, level, deflater, false);
                let pool = &pools[level as usize % pools.len()];
                let parallel = pool.install(|| write(&payload, level, deflater, true));
                assert!(
                    serial.0 == parallel.0,
                    "{deflater:?} level {level}, {} threads: the parallel writer's bytes differ",
                    pool.current_num_threads()
                );
                assert_eq!(
                    serial.1, parallel.1,
                    "{deflater:?} level {level}: file pointers"
                );
                assert_eq!(
                    decompress_all(&parallel.0).unwrap(),
                    payload,
                    "{deflater:?} level {level}"
                );
            }
        }
    }

    /// Writers on rayon's own workers finish, however few workers there are: one writer on a
    /// one-thread pool, and four writers at once on a two-thread pool, every worker a writer.
    #[test]
    fn writers_on_the_pool_s_own_workers_do_not_deadlock() {
        let payload: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let serial = {
            let mut writer = BgzfWriter::new(Vec::new()).parallel(false);
            writer.write_all(&payload).unwrap();
            writer.into_inner().unwrap()
        };
        let (done, finished) = mpsc::channel();
        let expected = serial.clone();
        std::thread::spawn(move || {
            let write = || {
                let mut writer = BgzfWriter::new(Vec::new()).parallel(true);
                writer.write_all(&payload).unwrap();
                writer.into_inner().unwrap()
            };
            let one = rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .build()
                .unwrap();
            assert!(one.install(write) == expected, "one thread");
            let two = rayon::ThreadPoolBuilder::new()
                .num_threads(2)
                .build()
                .unwrap();
            let all: Vec<Vec<u8>> = two.install(|| {
                use rayon::prelude::*;
                (0..4).into_par_iter().map(|_| write()).collect()
            });
            assert!(all.iter().all(|bytes| *bytes == expected), "four writers");
            done.send(()).unwrap();
        });
        finished
            .recv_timeout(std::time::Duration::from_secs(120))
            .expect("the writers finished");
    }
}
