//! Indexed queries over a `.bam` and its `.bai`: `queries` intervals of `width` bases at
//! pseudo-random starts on the named reference, through `IndexedBamReader`, counting the records
//! answered and the bytes read from the file. `tools/benchmark/BamQueryBench.java` is htsjdk's
//! side, with the same intervals.
//!
//! Usage: bam-query-bench path.bam path.bai reference queries width [threads]

#[path = "../../../../tools/benchmark/bench_usage.rs"]
mod bench_usage;

use std::io::{BufReader, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use htsjdk_bam::index::read_bai;
use htsjdk_bam::indexed::IndexedBamReader;
use htsjdk_bam::query::QueryInterval;
use htsjdk_bgzf::BgzfReader;

/// The file, counting the bytes read from it.
struct Counting<R>(R, Arc<AtomicU64>);

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(out)?;
        self.1.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

impl<R: Seek> Seek for Counting<R> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(to)
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (queries, width): (usize, i32) = (a[4].parse().unwrap(), a[5].parse().unwrap());
    let threads: usize = a.get(6).map_or(0, |t| t.parse().unwrap());
    let began = bench_usage::Usage::begin();
    let start = Instant::now();
    let read = Arc::new(AtomicU64::new(0));
    let file = Counting(std::fs::File::open(&a[1]).unwrap(), read.clone());
    // A small buffer: a seek throws away what is buffered, as `SeekableFileStream` has none.
    let bgzf = BgzfReader::with_threads(BufReader::with_capacity(8192, file), threads);
    let index = read_bai(&std::fs::read(&a[2]).unwrap()).unwrap();
    let mut reader = IndexedBamReader::new(bgzf, index).unwrap();
    let (reference, length) = reader
        .header()
        .binary_sequences
        .iter()
        .enumerate()
        .find(|(_, (name, _))| *name == a[3])
        .map(|(i, (_, len))| (i as i32, *len))
        .expect("reference");
    let mut state: u64 = 12345;
    let (mut records, mut sum) = (0u64, 0i64);
    for _ in 0..queries {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let begin = 1 + ((state >> 33) % (length - width) as u64) as i32;
        let interval = QueryInterval::new(reference, begin, begin + width - 1);
        for r in reader.query(&[interval], false).unwrap() {
            records += 1;
            sum += r.unwrap().alignment_start as i64;
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    let mut usage = bench_usage::Usage::default();
    usage.end(began);
    println!(
        "records={records} start_sum={sum} bytes_read={} wall_secs={seconds:.3}",
        read.load(Ordering::Relaxed)
    );
    usage.print("query", 1);
}
