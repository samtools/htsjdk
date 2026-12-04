//! `TabixFeatureReader.query` over a VCF against htsjdk 5.0.0, from the `tabix-query` suite's
//! golden (`tools/tabix-conformance/TabixQueryDump.java`, its `vcf` rows): the records each query
//! answers, by contig, start, end and ID.

use std::io::{Cursor, Read};

use htsjdk_bgzf::BgzfReader;
use htsjdk_vcf::reader::GenotypeParsing;
use htsjdk_vcf::tabix_query::VcfTabixReader;

fn golden() -> Vec<Vec<String>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../htsjdk-tribble/tests/data/tabix_query.txt.gz");
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text.lines()
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect()
}

fn file(rows: &[Vec<String>], name: &str) -> Vec<u8> {
    let hex = &rows
        .iter()
        .find(|r| r[0] == "file" && r[1] == name)
        .unwrap()[2];
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

#[test]
fn every_feature_query_answers_as_htsjdk_5_0_0() {
    let rows = golden();
    let queries: [(&str, i32, i32); 8] = [
        ("chr1", 1000, 2000),
        ("chr1", 1, 1),
        ("chr1", 150000, 150010),
        ("chr1", 280000, 300000),
        ("chr2", 1, 100000),
        ("chr2", 10301, 10301),
        ("chr3", 1, 1000),
        ("chrX", 1, 1000),
    ];
    let wanted: Vec<&Vec<String>> = rows.iter().filter(|r| r[0] == "vcf").collect();
    assert_eq!(wanted.len(), queries.len());
    for threads in [0, 2] {
        let data = BgzfReader::with_threads(Cursor::new(file(&rows, "calls.vcf.gz")), threads);
        let mut reader = VcfTabixReader::new(
            data,
            &file(&rows, "calls.vcf.gz.tbi"),
            GenotypeParsing::Eager,
        )
        .unwrap();
        for ((chr, start, end), want) in queries.iter().zip(&wanted) {
            let keys: Vec<String> = reader
                .query(chr, *start, *end)
                .map(|v| {
                    let v = v.unwrap();
                    format!("{}:{}-{}:{}", v.contig, v.start, v.stop, v.id)
                })
                .collect();
            let label = &want[1];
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
    }
}
