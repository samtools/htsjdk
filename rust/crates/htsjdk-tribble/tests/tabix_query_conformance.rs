//! `TabixReader` queries against htsjdk 5.0.0 (`tools/tabix-conformance/TabixQueryDump.java`): the
//! dump writes a VCF and a BED with their `.tbi`, then prints the lines each query answers, or its
//! refusal. The port answers the same queries over the same files, serially and reading ahead.

use std::io::{Cursor, Read};

use htsjdk_bgzf::BgzfReader;
use htsjdk_tribble::tabix_reader::{latin1, TabixLines, TabixReadError, TabixReader};

pub fn golden() -> Vec<Vec<String>> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tabix_query.txt.gz");
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text.lines()
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect()
}

pub fn file(rows: &[Vec<String>], name: &str) -> Vec<u8> {
    let hex = &rows
        .iter()
        .find(|r| r[0] == "file" && r[1] == name)
        .unwrap()[2];
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

enum Q {
    Tid(i32, i32, i32),
    Region(&'static str),
    Name(&'static str, i32, i32),
}

/// The dump's line queries, in its order, per file.
fn queries() -> Vec<(&'static str, &'static str, Q)> {
    use Q::*;
    vec![
        ("calls.vcf.gz", "vcf 0:1000-2000", Tid(0, 1000, 2000)),
        ("calls.vcf.gz", "vcf 0:0-1", Tid(0, 0, 1)),
        (
            "calls.vcf.gz",
            "vcf 0:150000-150001",
            Tid(0, 150000, 150001),
        ),
        (
            "calls.vcf.gz",
            "vcf 0:250000-300000",
            Tid(0, 250000, 300000),
        ),
        (
            "calls.vcf.gz",
            "vcf 0:299990-2147483647",
            Tid(0, 299990, i32::MAX),
        ),
        (
            "calls.vcf.gz",
            "vcf 0:600000-700000",
            Tid(0, 600000, 700000),
        ),
        ("calls.vcf.gz", "vcf 1:0-2147483647", Tid(1, 0, i32::MAX)),
        ("calls.vcf.gz", "vcf 1:20000-20001", Tid(1, 20000, 20001)),
        ("calls.vcf.gz", "vcf 2 empty", Tid(2, 0, 1000)),
        ("calls.vcf.gz", "vcf tid 9", Tid(9, 0, 1000)),
        ("calls.vcf.gz", "vcf tid -1", Tid(-1, 0, 1000)),
        ("calls.vcf.gz", "vcf beg < 0", Tid(0, -5, 1000)),
        ("calls.vcf.gz", "vcf end 0", Tid(0, 0, 0)),
        ("calls.vcf.gz", "vcf beg >= end", Tid(0, 2000, 1000)),
        (
            "calls.vcf.gz",
            "vcf reg chr1:5000-6000",
            Region("chr1:5000-6000"),
        ),
        ("calls.vcf.gz", "vcf reg chr1:5000", Region("chr1:5000")),
        ("calls.vcf.gz", "vcf reg chr2", Region("chr2")),
        ("calls.vcf.gz", "vcf reg chrX", Region("chrX:1-100")),
        ("calls.vcf.gz", "vcf reg chr1:abc", Region("chr1:abc-100")),
        ("calls.vcf.gz", "vcf reg chr1:10-", Region("chr1:10-")),
        (
            "calls.vcf.gz",
            "vcf name chr1 100000 101000",
            Name("chr1", 100000, 101000),
        ),
        ("regions.bed.gz", "bed 0:1000-2000", Tid(0, 1000, 2000)),
        ("regions.bed.gz", "bed 0:0-1", Tid(0, 0, 1)),
        (
            "regions.bed.gz",
            "bed 0:100000-100500",
            Tid(0, 100000, 100500),
        ),
        (
            "regions.bed.gz",
            "bed 0:299000-2147483647",
            Tid(0, 299000, i32::MAX),
        ),
        ("regions.bed.gz", "bed 1:0-2147483647", Tid(1, 0, i32::MAX)),
        ("regions.bed.gz", "bed 1:120-180", Tid(1, 120, 180)),
        (
            "regions.bed.gz",
            "bed reg chrB:101-150",
            Region("chrB:101-150"),
        ),
    ]
}

fn collect<S: Read + std::io::Seek>(
    lines: TabixLines<'_, S>,
) -> Result<Vec<String>, TabixReadError> {
    lines
        .map(|line| {
            let line = latin1(&line?);
            let mut cols = line.splitn(3, '\t');
            Ok(format!(
                "{}:{}",
                cols.next().unwrap(),
                cols.next().unwrap_or("")
            ))
        })
        .collect()
}

#[test]
fn every_line_query_answers_as_htsjdk_5_0_0() {
    let rows = golden();
    let wanted: Vec<&Vec<String>> = rows
        .iter()
        .filter(|r| r[0] == "lines" || (r[0] == "err" && !r[1].starts_with("feature")))
        .collect();
    let table = queries();
    // A probe's label carries its bounds: `probe 0:beg-end`.
    let op = |label: &str| -> (&'static str, Q) {
        if let Some(bounds) = label.strip_prefix("probe 0:") {
            let (beg, end) = bounds.split_once('-').unwrap();
            return (
                "calls.vcf.gz",
                Q::Tid(0, beg.parse().unwrap(), end.parse().unwrap()),
            );
        }
        let (file, _, q) = table.iter().find(|(_, l, _)| *l == label).expect(label);
        let q = match q {
            Q::Tid(a, b, c) => Q::Tid(*a, *b, *c),
            Q::Region(r) => Q::Region(r),
            Q::Name(n, b, c) => Q::Name(n, *b, *c),
        };
        (file, q)
    };
    assert_eq!(
        wanted.iter().filter(|w| !w[1].starts_with("probe")).count(),
        table.len()
    );
    for threads in [0, 3] {
        for name in ["calls.vcf.gz", "regions.bed.gz"] {
            let data = BgzfReader::with_threads(Cursor::new(file(&rows, name)), threads);
            let mut reader = TabixReader::new(data, &file(&rows, &format!("{name}.tbi"))).unwrap();
            for want in &wanted {
                let label = want[1].as_str();
                let (f, q) = op(label);
                if f != name {
                    continue;
                }
                let answer = match q {
                    Q::Tid(tid, beg, end) => collect(reader.query(tid, beg, end)),
                    Q::Region(reg) => reader.query_region(reg).and_then(collect),
                    Q::Name(chr, beg, end) => collect(reader.query_name(chr, beg, end)),
                };
                match answer {
                    Ok(keys) => {
                        assert_eq!(want[0], "lines", "{label}: answered {}", keys.len());
                        assert_eq!(
                            keys.len().to_string(),
                            want[2],
                            "{label}, {threads} threads"
                        );
                        let joined = if keys.is_empty() {
                            "-".into()
                        } else {
                            keys.join(" ")
                        };
                        assert_eq!(joined, want[3], "{label}, {threads} threads");
                    }
                    Err(e) => {
                        assert_eq!(want[0], "err", "{label}: refused with {e}");
                        assert_eq!(
                            (e.java_class(), e.message()),
                            (want[2].as_str(), want[3].clone()),
                            "{label}"
                        );
                    }
                }
            }
        }
    }
}
