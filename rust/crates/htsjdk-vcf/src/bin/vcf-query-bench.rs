//! Tabix queries over a `.vcf.gz` and its `.tbi`: `queries` intervals of `width` bases at
//! pseudo-random starts on the named contig, through `VcfTabixReader`, counting the records and
//! the bytes read from the file. `tools/benchmark/VcfQueryBench.java` is htsjdk's side, with the
//! same intervals.
//!
//! Usage: vcf-query-bench path.vcf.gz path.vcf.gz.tbi contig length queries width

#[path = "../../../../tools/benchmark/bench_usage.rs"]
mod bench_usage;

use std::io::{BufReader, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use htsjdk_bgzf::BgzfReader;
use htsjdk_vcf::reader::GenotypeParsing;
use htsjdk_vcf::tabix_query::VcfTabixReader;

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
    let (length, queries, width): (i64, usize, i32) = (
        a[4].parse().unwrap(),
        a[5].parse().unwrap(),
        a[6].parse().unwrap(),
    );
    let began = bench_usage::Usage::begin();
    let start = Instant::now();
    let read = Arc::new(AtomicU64::new(0));
    let file = Counting(std::fs::File::open(&a[1]).unwrap(), read.clone());
    let bgzf = BgzfReader::new(BufReader::with_capacity(8192, file));
    let tbi = std::fs::read(&a[2]).unwrap();
    let mut reader = VcfTabixReader::new(bgzf, &tbi, GenotypeParsing::Deferred).unwrap();
    let mut state: u64 = 12345;
    let (mut records, mut sum) = (0u64, 0i64);
    for _ in 0..queries {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let begin = 1 + ((state >> 33) % (length - width as i64) as u64) as i32;
        for v in reader.query(&a[3], begin, begin + width - 1) {
            records += 1;
            sum += v.unwrap().start;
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
