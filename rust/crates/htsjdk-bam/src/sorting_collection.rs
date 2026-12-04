//! `htsjdk.samtools.util.SortingCollection` of htsjdk 5.0.0: records held in memory up to
//! `maxRecordsInRam`, each full batch sorted and spilled to a temporary file through a codec, and
//! the runs merged when the collection is read.
//!
//! The order is the stable sort's whatever the batch size: `Arrays.parallelSort` keeps equal
//! records in the order they were added, and the merge breaks a tie by run, earliest first. So
//! where the runs end changes nothing that is read back. A batch spills when a record is added to
//! a full one, so exactly `maxRecordsInRam` records never touch the disk. Suite
//! `sorting-collection`.
//!
//! htsjdk opens every run at once and fails on the file-descriptor limit a whole genome reaches;
//! here, when [`MAX_OPEN_RUNS`] runs exist, they are merged into one run first. Every record in
//! them precedes the records of later runs in the tie-break, so the order read back is the same.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Seek, SeekFrom, Write};
use std::path::PathBuf;

use rayon::slice::ParallelSliceMut;

use crate::record::BamRecord;

/// How many runs are merged at once.
pub const MAX_OPEN_RUNS: usize = 256;

/// `SortingCollection.Codec`: how a record goes to a run and comes back.
pub trait SortingCodec<T> {
    fn encode(&self, record: &T, out: &mut Vec<u8>) -> io::Result<()>;
    /// The next record of a run, `None` at its end.
    fn decode<R: BufRead>(&self, input: &mut R) -> io::Result<Option<T>>;
}

/// `BAMRecordCodec`, which is what `SAMFileWriterImpl` sorts through.
#[derive(Debug, Clone, Copy, Default)]
pub struct BamRecordCodec;

impl SortingCodec<BamRecord> for BamRecordCodec {
    fn encode(&self, record: &BamRecord, out: &mut Vec<u8>) -> io::Result<()> {
        record
            .encode_into(out)
            .map_err(|e| io::Error::other(format!("{e:?}")))
    }

    fn decode<R: BufRead>(&self, input: &mut R) -> io::Result<Option<BamRecord>> {
        if input.fill_buf()?.is_empty() {
            return Ok(None);
        }
        let mut size = [0u8; 4];
        input.read_exact(&mut size)?;
        let mut bytes = size.to_vec();
        bytes.resize(4 + i32::from_le_bytes(size).max(0) as usize, 0);
        input.read_exact(&mut bytes[4..])?;
        match BamRecord::decode(&bytes) {
            Ok(Some((record, _))) => Ok(Some(record)),
            other => Err(io::Error::other(format!("spilled record: {other:?}"))),
        }
    }
}

/// A collection being filled.
pub struct SortingCollection<T, C, F> {
    codec: C,
    compare: F,
    max_records_in_ram: usize,
    tmp_dir: PathBuf,
    ram: Vec<T>,
    runs: Vec<File>,
    bytes: Vec<u8>,
}

impl<T, C, F> SortingCollection<T, C, F>
where
    T: Send,
    C: SortingCodec<T> + Clone,
    F: Fn(&T, &T) -> Ordering + Sync + Copy,
{
    /// `newInstance(componentType, codec, comparator, maxRecordsInRam, tmpDir)`, which refuses a
    /// `maxRecordsInRam` of zero.
    pub fn new(
        codec: C,
        compare: F,
        max_records_in_ram: usize,
        tmp_dir: PathBuf,
    ) -> Result<Self, String> {
        if max_records_in_ram == 0 {
            return Err("maxRecordsInRam must be > 0".to_string());
        }
        Ok(Self {
            codec,
            compare,
            max_records_in_ram,
            tmp_dir,
            ram: Vec::new(),
            runs: Vec::new(),
            bytes: Vec::new(),
        })
    }

    /// `add`: the full batch spills first.
    pub fn add(&mut self, record: T) -> io::Result<()> {
        if self.ram.len() == self.max_records_in_ram {
            self.spill()?;
        }
        self.ram.push(record);
        Ok(())
    }

    /// How many runs have gone to disk.
    pub fn spills(&self) -> usize {
        self.runs.len()
    }

    /// `spillToDisk`.
    fn spill(&mut self) -> io::Result<()> {
        // Stable, as `Arrays.parallelSort` of objects is; the thread count does not reach the order.
        self.ram.par_sort_by(self.compare);
        let records = std::mem::take(&mut self.ram);
        let run = self.write_run(records.into_iter().map(Ok))?;
        self.runs.push(run);
        if self.runs.len() == MAX_OPEN_RUNS {
            let runs = std::mem::take(&mut self.runs);
            let merged = Merge::new(self.codec.clone(), self.compare, runs)?;
            let run = self.write_run(merged)?;
            self.runs.push(run);
        }
        Ok(())
    }

    /// A fresh file in the temporary directory, unlinked at once so nothing is left behind, and
    /// rewound for reading.
    fn write_run(&mut self, records: impl Iterator<Item = io::Result<T>>) -> io::Result<File> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = self
            .tmp_dir
            .join(format!("sortingcollection.{}.{n}.tmp", std::process::id()));
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        // shortcut: an unlinked open file stays readable on Unix only; Windows is not a target.
        std::fs::remove_file(&path)?;
        let mut out = BufWriter::with_capacity(1 << 17, file);
        for record in records {
            self.bytes.clear();
            self.codec.encode(&record?, &mut self.bytes)?;
            out.write_all(&self.bytes)?;
        }
        let mut file = out.into_inner().map_err(|e| e.into_error())?;
        file.seek(SeekFrom::Start(0))?;
        Ok(file)
    }

    /// `doneAdding` and `iterator`: the records in order, from memory when nothing spilled.
    pub fn into_sorted(mut self) -> io::Result<Sorted<T, C, F>> {
        if self.runs.is_empty() {
            self.ram.par_sort_by(self.compare);
            return Ok(Sorted::Ram(self.ram.into_iter()));
        }
        if !self.ram.is_empty() {
            self.spill()?;
        }
        Ok(Sorted::Merge(Merge::new(
            self.codec,
            self.compare,
            self.runs,
        )?))
    }
}

/// The records of a collection, in order.
pub enum Sorted<T, C, F> {
    Ram(std::vec::IntoIter<T>),
    Merge(Merge<T, C, F>),
}

impl<T, C: SortingCodec<T>, F: Fn(&T, &T) -> Ordering + Copy> Iterator for Sorted<T, C, F> {
    type Item = io::Result<T>;

    fn next(&mut self) -> Option<io::Result<T>> {
        match self {
            Sorted::Ram(records) => records.next().map(Ok),
            Sorted::Merge(merge) => merge.next(),
        }
    }
}

/// The next record of one run. The heap's top is the least record and, of equal ones, the one
/// from the earliest run: `PeekFileRecordIteratorComparator`.
struct Head<T, F> {
    record: T,
    run: usize,
    compare: F,
}

impl<T, F: Fn(&T, &T) -> Ordering> Ord for Head<T, F> {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.compare)(&other.record, &self.record).then(other.run.cmp(&self.run))
    }
}

impl<T, F: Fn(&T, &T) -> Ordering> PartialOrd for Head<T, F> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T, F: Fn(&T, &T) -> Ordering> PartialEq for Head<T, F> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl<T, F: Fn(&T, &T) -> Ordering> Eq for Head<T, F> {}

/// `MergingIterator`: a k-way merge of sorted runs, each read through its own codec, as
/// `FileRecordIterator` reads through a clone.
pub struct Merge<T, C, F> {
    codec: C,
    compare: F,
    runs: Vec<BufReader<File>>,
    heap: BinaryHeap<Head<T, F>>,
}

impl<T, C: SortingCodec<T>, F: Fn(&T, &T) -> Ordering + Copy> Merge<T, C, F> {
    /// Primed with each run's first record.
    fn new(codec: C, compare: F, files: Vec<File>) -> io::Result<Self> {
        let mut merge = Merge {
            codec,
            compare,
            runs: files
                .into_iter()
                .map(|file| BufReader::with_capacity(1 << 16, file))
                .collect(),
            heap: BinaryHeap::new(),
        };
        for run in 0..merge.runs.len() {
            merge.refill(run)?;
        }
        Ok(merge)
    }

    fn refill(&mut self, run: usize) -> io::Result<()> {
        if let Some(record) = self.codec.decode(&mut self.runs[run])? {
            self.heap.push(Head {
                record,
                run,
                compare: self.compare,
            });
        }
        Ok(())
    }
}

impl<T, C: SortingCodec<T>, F: Fn(&T, &T) -> Ordering + Copy> Iterator for Merge<T, C, F> {
    type Item = io::Result<T>;

    fn next(&mut self) -> Option<io::Result<T>> {
        let head = self.heap.pop()?;
        Some(self.refill(head.run).map(|()| head.record))
    }
}
