//! A `.vcf.gz` and its `.tbi` written in one pass, against `VariantContextWriterBuilder` of
//! htsjdk 5.0.0 with its default deflater, libdeflate (`tools/vcf-conformance/VcfGzOnTheFlyDump.java`):
//! the port reads the dump's input VCF and writes the same records, and both files must be the
//! dump's bytes, whether blocks are deflated serially or in parallel.

use std::io::Read;

use htsjdk_bgzf::BgzfWriter;
use htsjdk_vcf::gz_writer::{GzWriteError, VcfGzWriter};
use htsjdk_vcf::indexed_writer::SequenceEntry;
use htsjdk_vcf::reader::{read_vcf_with, GenotypeParsing};

fn golden() -> Vec<Vec<String>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/vcf_gz_on_the_fly.txt.gz");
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

fn entry(name: &str, length: i64) -> SequenceEntry {
    SequenceEntry {
        name: name.into(),
        length,
    }
}

#[test]
fn the_vcf_gz_and_its_tbi_are_htsjdk_5_0_0_s() {
    let rows = golden();
    let row = |kind: &str, label: &str| {
        rows.iter()
            .find(|r| r[0] == kind && r[1] == label)
            .unwrap_or_else(|| panic!("{kind} {label}"))
            .clone()
    };
    let input = String::from_utf8(unhex(&row("input", "-")[2])).unwrap();
    let file = read_vcf_with(&input, GenotypeParsing::Deferred).unwrap();
    let full = vec![
        entry("chr1", 400000),
        entry("chr2", 200000),
        entry("chr3", 1000),
    ];
    let no_chr2 = vec![entry("chr1", 400000), entry("chr3", 1000)];

    let cases: [(&str, usize, Option<&[SequenceEntry]>); 5] = [
        ("dict", file.records.len(), Some(&full)),
        ("no-dict", file.records.len(), None),
        ("chr1-only", 3000, Some(&full)),
        ("header-only", 0, Some(&full)),
        ("contig-not-in-dict", file.records.len(), Some(&no_chr2)),
    ];
    for parallel in [false, true] {
        for (label, n, dictionary) in cases {
            let bgzf = BgzfWriter::new(Vec::new()).parallel(parallel);
            let mut writer = VcfGzWriter::indexed(bgzf, &file.header, dictionary).unwrap();
            let added = file.records[..n].iter().try_for_each(|vc| writer.add(vc));
            if label == "contig-not-in-dict" {
                assert!(
                    matches!(added, Err(GzWriteError::NotInDictionary(ref c)) if c == "chr2"),
                    "{label}: {added:?}"
                );
                assert_eq!(row("err", label)[2], "NullPointerException");
                continue;
            }
            added.unwrap();
            let (gz, index) = writer.finish().unwrap();
            assert!(
                gz == unhex(&row("gz", label)[2]),
                "{label}: the .vcf.gz, parallel {parallel}"
            );
            assert!(
                index.unwrap().write() == unhex(&row("tbi", label)[2]),
                "{label}: the .tbi, parallel {parallel}"
            );
        }
    }
}

#[test]
fn an_unindexed_writer_writes_the_same_file() {
    let rows = golden();
    let input = String::from_utf8(unhex(&rows[0][2])).unwrap();
    let file = read_vcf_with(&input, GenotypeParsing::Deferred).unwrap();
    let mut writer = VcfGzWriter::new(BgzfWriter::new(Vec::new()), &file.header).unwrap();
    for vc in &file.records {
        writer.add(vc).unwrap();
    }
    let (gz, index) = writer.finish().unwrap();
    assert!(index.is_none());
    let want = rows
        .iter()
        .find(|r| r[0] == "gz" && r[1] == "dict")
        .unwrap();
    assert!(gz == unhex(&want[2]));
}
