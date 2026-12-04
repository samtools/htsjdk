//! Peak RSS of reading a VCF, `.vcf.gz` or BCF whole (`read_vcf_with` / `read_bcf_with`) against
//! streaming it (`VcfStreamReader` / `Bcf2StreamReader`), one fresh process per measurement so
//! the high-water mark is the read's alone. `tools/benchmark/VcfStreamBench.java` is htsjdk's side.
//!
//! Usage: vcf-stream-bench whole|stream path   (the format from the extension)

#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[path = "../../../../tools/benchmark/bench_usage.rs"]
mod bench_usage;

use std::io::BufReader;
use std::time::Instant;

use htsjdk_bgzf::{decompress_all, BgzfReader};
use htsjdk_vcf::bcf2::codec::{read_bcf_with, Bcf2StreamReader};
use htsjdk_vcf::reader::{read_vcf_with, GenotypeParsing, VcfStreamReader};
use htsjdk_vcf::variant::VariantContext;

/// Records and the sum of their starts, which both modes must agree on.
fn tally<'a>(records: impl Iterator<Item = &'a VariantContext>) -> (usize, u64) {
    records.fold((0, 0), |(n, s), vc| (n + 1, s + vc.start as u64))
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().expect("mode");
    let path = args.next().expect("path");
    let parsing = GenotypeParsing::Deferred;
    let began = bench_usage::Usage::begin();
    let start = Instant::now();
    let (n, sum) = match (mode.as_str(), path.ends_with(".bcf"), path.ends_with(".gz")) {
        ("whole", true, _) => {
            let file = read_bcf_with(&std::fs::read(&path).unwrap(), parsing).unwrap();
            tally(file.records.iter())
        }
        ("whole", false, gz) => {
            let bytes = std::fs::read(&path).unwrap();
            let text = if gz {
                decompress_all(&bytes).unwrap()
            } else {
                bytes
            };
            let file = read_vcf_with(std::str::from_utf8(&text).unwrap(), parsing).unwrap();
            tally(file.records.iter())
        }
        ("stream", true, _) => {
            let file = std::fs::File::open(&path).unwrap();
            let mut n = (0, 0);
            for vc in Bcf2StreamReader::new(BufReader::new(file), parsing).unwrap() {
                let t = tally(std::iter::once(&vc.unwrap()));
                n = (n.0 + t.0, n.1 + t.1);
            }
            n
        }
        ("stream", false, gz) => {
            let file = std::fs::File::open(&path).unwrap();
            // `BGZF_THREADS` inflates ahead on that many threads; `BgzfReader` is its own buffer.
            let threads = std::env::var("BGZF_THREADS").map_or(0, |t| t.parse().unwrap());
            let input: Box<dyn std::io::BufRead> = if gz {
                let mut bgzf = BgzfReader::with_threads(BufReader::new(file), threads);
                bgzf.set_read_through(true);
                Box::new(bgzf)
            } else {
                Box::new(BufReader::new(file))
            };
            let mut reader = VcfStreamReader::new(input, parsing).unwrap();
            let mut n = (0, 0);
            for vc in reader.records() {
                let t = tally(std::iter::once(&vc.unwrap()));
                n = (n.0 + t.0, n.1 + t.1);
            }
            n
        }
        _ => panic!("mode is whole or stream"),
    };
    let seconds = start.elapsed().as_secs_f64();
    let mut usage = bench_usage::Usage::default();
    usage.end(began);
    println!("records={n} start_sum={sum} wall_secs={seconds:.3}");
    usage.print(&mode, 1);
}
