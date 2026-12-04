//! Indexed queries through a CSI index against `BAMFileReader` of htsjdk 5.0.0
//! (`tools/bam-conformance/BamCsiQueryDump.java`): the dump answers its queries over the
//! committed `queries.bam` and two `.csi` files samtools wrote of it, and the port answers the
//! same queries over the same files.

use std::io::{Cursor, Read};
use std::path::PathBuf;

use htsjdk_bam::csi::CsiIndex;
use htsjdk_bam::indexed::IndexedBamReader;
use htsjdk_bam::query::QueryInterval;
use htsjdk_bgzf::BgzfReader;

fn harness() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/bam-conformance")
}

fn golden() -> Vec<Vec<String>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/bam_csi_query.txt.gz");
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text.lines()
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect()
}

enum Op {
    Query(Vec<i32>, bool),
    Start(i32, i32),
    Unmapped,
}

/// `BamCsiQueryDump.main`'s queries for one index, in its order.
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
    both(&mut out, "chr2:1-0", &[1, 1, 0]);
    both(&mut out, "chr2 gap", &[1, 5000, 30000]);
    both(&mut out, "chr2:41000-41100", &[1, 41000, 41100]);
    both(&mut out, "chr3 placed unmapped", &[2, 1, 0]);
    both(&mut out, "chr3:6000-6000", &[2, 6000, 6000]);
    both(&mut out, "chr4 empty", &[3, 1, 0]);
    both(&mut out, "past the end", &[0, 300000, 400000]);
    both(&mut out, "no such reference", &[7, 1, 100]);
    for start in (1..200000).step_by(9973) {
        both(
            &mut out,
            &format!("chr1:{start}-{}", start + 99),
            &[0, start, start + 99],
        );
    }
    out.push(("start chr1 first".into(), Op::Start(0, first_chr1_start)));
    out.push(("start chr1 at 100000".into(), Op::Start(0, 100000)));
    out.push(("start chr2 at 1500".into(), Op::Start(1, chr2_21st_start)));
    out.push(("start chr3 at 7000".into(), Op::Start(2, 7000)));
    out.push(("unmapped".into(), Op::Unmapped));
    out
}

#[test]
fn every_csi_query_answers_as_htsjdk_5_0_0() {
    let rows = golden();
    let bam = std::fs::read(harness().join("queries.bam")).unwrap();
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

    for csi in ["queries.m14.csi", "queries.m10.csi"] {
        let index = CsiIndex::read(&std::fs::read(harness().join(csi)).unwrap()).unwrap();
        let wanted: Vec<&Vec<String>> = rows
            .iter()
            .filter(|r| r[1].starts_with(&format!("{csi}/")))
            .collect();
        assert_eq!(ops.len(), wanted.len(), "{csi}");
        for threads in [1, 4] {
            let mut reader = IndexedBamReader::with_csi(
                BgzfReader::with_threads(Cursor::new(bam.clone()), threads),
                index.clone(),
            )
            .unwrap();
            for ((label, op), want) in ops.iter().zip(&wanted) {
                assert_eq!(
                    format!("{csi}/{label}"),
                    want[1],
                    "the operations are the dump's"
                );
                let names = |query: htsjdk_bam::indexed::BamQuery<'_, _>| {
                    query
                        .map(|r| r.map(|r| r.read_name))
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|e| format!("{e:?}"))
                };
                let answer = match op {
                    Op::Query(v, contained) => {
                        let intervals: Vec<QueryInterval> = v
                            .chunks(3)
                            .map(|c| QueryInterval::new(c[0], c[1], c[2]))
                            .collect();
                        match reader.query(&intervals, *contained) {
                            Err(e) => Err(e.to_string()),
                            Ok(query) => names(query),
                        }
                    }
                    Op::Start(reference, start) => {
                        match reader.query_alignment_start(*reference, *start) {
                            Err(e) => Err(e.to_string()),
                            Ok(query) => names(query),
                        }
                    }
                    Op::Unmapped => names(reader.query_unmapped()),
                };
                match answer {
                    // The one refusal is the m14 index's queryUnmapped, which seeks to its
                    // pseudo-bin's l_offset of 0 and reads the header as a record: the message is
                    // BinaryCodec's, so only the refusal is compared.
                    Err(message) => assert_eq!(
                        (want[0].as_str(), want[2].as_str()),
                        ("err", "RuntimeEOFException"),
                        "{csi}/{label}: refused with {message}"
                    ),
                    Ok(names) => {
                        assert_eq!(want[0], "query", "{csi}/{label}: answered {names:?}");
                        let joined = if names.is_empty() {
                            "-".to_string()
                        } else {
                            names.join(" ")
                        };
                        assert_eq!(
                            names.len().to_string(),
                            want[2],
                            "{csi}/{label}, {threads} threads"
                        );
                        assert_eq!(joined, want[3], "{csi}/{label}, {threads} threads");
                    }
                }
            }
        }
    }
}
