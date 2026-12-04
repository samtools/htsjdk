//! Indexed queries against `BAMFileReader` of htsjdk 5.0.0 (`tools/bam-conformance/BamQueryDump.java`):
//! the dump writes a BAM and its BAI and prints the read names each query answers, and the port
//! answers the same queries over the same two files, serially and reading ahead.

use std::io::{Cursor, Read};

use htsjdk_bam::index::read_bai;
use htsjdk_bam::indexed::IndexedBamReader;
use htsjdk_bam::query::QueryInterval;
use htsjdk_bgzf::BgzfReader;

fn golden() -> Vec<Vec<String>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/bam_query.txt.gz");
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text.lines()
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

enum Op {
    Query(Vec<i32>, bool),
    Start(i32, i32),
    Unmapped,
}

/// `BamQueryDump.main`'s queries, in its order.
fn ops(first_chr1_start: i32, chr2_21st_start: i32) -> Vec<(String, Op)> {
    let mut out = Vec::new();
    let both = |out: &mut Vec<(String, Op)>, label: &str, v: &[i32]| {
        out.push((format!("{label} overlapping"), Op::Query(v.to_vec(), false)));
        out.push((format!("{label} contained"), Op::Query(v.to_vec(), true)));
    };
    both(&mut out, "chr1:1000-2000", &[0, 1000, 2000]);
    both(&mut out, "chr1:1-1", &[0, 1, 1]);
    both(&mut out, "chr1:50000-", &[0, 50000, 0]);
    both(&mut out, "chr1:199990-200000", &[0, 199990, 200000]);
    both(&mut out, "chr1:150000-150100", &[0, 150000, 150100]);
    both(&mut out, "chr1 whole", &[0, 1, 0]);
    both(
        &mut out,
        "three intervals",
        &[0, 100, 200, 0, 5000, 6000, 1, 1, 100],
    );
    both(&mut out, "abutting", &[0, 3000, 3999, 0, 4000, 5000]);
    both(
        &mut out,
        "two in one window",
        &[0, 1000, 1100, 0, 1200, 1300],
    );
    both(&mut out, "chr2:1-0", &[1, 1, 0]);
    both(&mut out, "chr2 gap", &[1, 5000, 30000]);
    both(&mut out, "chr3 placed unmapped", &[2, 1, 0]);
    both(&mut out, "chr3:6000-6000", &[2, 6000, 6000]);
    both(&mut out, "chr4 empty", &[3, 1, 0]);
    both(&mut out, "past the end", &[0, 300000, 400000]);
    both(&mut out, "no such reference", &[7, 1, 100]);
    both(&mut out, "unsorted", &[0, 5000, 6000, 0, 100, 200]);
    both(
        &mut out,
        "overlapping intervals",
        &[0, 100, 200, 0, 150, 300],
    );
    out.push(("none".into(), Op::Query(vec![], false)));
    out.push(("start chr1 first".into(), Op::Start(0, first_chr1_start)));
    out.push(("start chr1 at 100000".into(), Op::Start(0, 100000)));
    out.push(("start chr2 at 1500".into(), Op::Start(1, chr2_21st_start)));
    out.push(("start chr3 at 7000".into(), Op::Start(2, 7000)));
    out.push(("start chr4".into(), Op::Start(3, 1)));
    out.push(("unmapped".into(), Op::Unmapped));
    out
}

#[test]
fn every_query_answers_as_htsjdk_5_0_0() {
    let rows = golden();
    let bam = unhex(&rows.iter().find(|r| r[0] == "bam").unwrap()[2]);
    let bai = read_bai(&unhex(&rows.iter().find(|r| r[0] == "bai").unwrap()[2])).unwrap();
    let wanted: Vec<&Vec<String>> = rows
        .iter()
        .filter(|r| r[0] == "query" || r[0] == "err")
        .collect();

    // The two starts the dump took from its own records.
    let records: Vec<_> = htsjdk_bam::BamReader::new(&htsjdk_bgzf::decompress_all(&bam).unwrap())
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let first = records[0].alignment_start;
    let chr2 = records
        .iter()
        .filter(|r| r.reference_index == 1)
        .nth(20)
        .unwrap()
        .alignment_start;
    let ops = ops(first, chr2);
    assert_eq!(ops.len(), wanted.len());

    for threads in [1, 4] {
        let mut reader = IndexedBamReader::new(
            BgzfReader::with_threads(Cursor::new(bam.clone()), threads),
            bai.clone(),
        )
        .unwrap();
        for ((label, op), want) in ops.iter().zip(&wanted) {
            assert_eq!(label, &want[1], "the operations are the dump's");
            let answer = match op {
                Op::Query(v, contained) => {
                    let intervals: Vec<QueryInterval> = v
                        .chunks(3)
                        .map(|c| QueryInterval::new(c[0], c[1], c[2]))
                        .collect();
                    match reader.query(&intervals, *contained) {
                        Err(e) => Err(e.to_string()),
                        Ok(query) => Ok(query.map(|r| r.unwrap().read_name).collect::<Vec<_>>()),
                    }
                }
                Op::Start(reference, start) => Ok(reader
                    .query_alignment_start(*reference, *start)
                    .unwrap()
                    .map(|r| r.unwrap().read_name)
                    .collect()),
                Op::Unmapped => Ok(reader
                    .query_unmapped()
                    .map(|r| r.unwrap().read_name)
                    .collect()),
            };
            match answer {
                Err(message) => {
                    assert_eq!(want[0], "err", "{label}: refused with {message}");
                    assert_eq!(
                        (want[2].as_str(), want[3].as_str()),
                        ("IllegalArgumentException", message.as_str()),
                        "{label}"
                    );
                }
                Ok(names) => {
                    assert_eq!(
                        want[0],
                        "query",
                        "{label}: answered {} records",
                        names.len()
                    );
                    let joined = if names.is_empty() {
                        "-".to_string()
                    } else {
                        names.join(" ")
                    };
                    assert_eq!(
                        names.len().to_string(),
                        want[2],
                        "{label}, {threads} threads"
                    );
                    assert_eq!(joined, want[3], "{label}, {threads} threads");
                }
            }
        }
    }
}
