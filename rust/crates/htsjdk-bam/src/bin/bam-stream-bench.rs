//! Peak RSS of reading a BAM whole (`decompress_all` and `BamReader`) against streaming it
//! (`BamStreamReader` over `BgzfReader`), one fresh process per measurement so the high-water
//! mark is the read's alone. `tools/benchmark/BamStreamBench.java` is htsjdk's side.
//!
//! Usage: bam-stream-bench whole|stream|into|ahead path

#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[path = "../../../../tools/benchmark/bench_usage.rs"]
mod bench_usage;

use std::io::BufReader;
use std::time::Instant;

use htsjdk_bam::reader::{BamReader, BamStreamReader};
use htsjdk_bam::record::BamRecord;
use htsjdk_bgzf::{decompress_all, BgzfReader};

/// Records and the sum of their starts, which both modes must agree on.
fn tally((n, s): (usize, i64), r: &BamRecord) -> (usize, i64) {
    (n + 1, s + r.alignment_start as i64)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().expect("mode");
    let path = args.next().expect("path");
    let began = bench_usage::Usage::begin();
    let start = Instant::now();
    let (n, sum) = match mode.as_str() {
        "whole" => {
            let data = decompress_all(&std::fs::read(&path).unwrap()).unwrap();
            let records: Vec<BamRecord> =
                BamReader::new(&data).unwrap().map(Result::unwrap).collect();
            records.iter().fold((0, 0), tally)
        }
        "stream" => {
            let file = BufReader::new(std::fs::File::open(&path).unwrap());
            BamStreamReader::from_file(BgzfReader::new(file))
                .unwrap()
                .fold((0, 0), |t, r| tally(t, &r.unwrap()))
        }
        // `stream` through `read_into`, one record's allocations reused for the next.
        "into" => {
            let file = BufReader::new(std::fs::File::open(&path).unwrap());
            let mut reader = BamStreamReader::from_file(BgzfReader::new(file)).unwrap();
            let mut record = BamRecord::default();
            let mut t = (0, 0);
            while let Some(read) = reader.read_into(&mut record) {
                read.unwrap();
                t = tally(t, &record);
            }
            t
        }
        // `stream` with blocks inflated ahead on `BGZF_THREADS` threads (default 2).
        "ahead" => {
            let threads = std::env::var("BGZF_THREADS").map_or(2, |t| t.parse().unwrap());
            let file = BufReader::new(std::fs::File::open(&path).unwrap());
            BamStreamReader::from_file(BgzfReader::with_threads(file, threads))
                .unwrap()
                .fold((0, 0), |t, r| tally(t, &r.unwrap()))
        }
        _ => panic!("mode is whole, stream, into or ahead"),
    };
    let seconds = start.elapsed().as_secs_f64();
    let mut usage = bench_usage::Usage::default();
    usage.end(began);
    println!("records={n} start_sum={sum} wall_secs={seconds:.3}");
    usage.print(&mode, 1);
}
