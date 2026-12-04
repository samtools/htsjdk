//! Conformance for the CRAM inputs htsjdk 5.0.0 loses data on, against 5.0.0 itself.
//!
//! Golden from `tools/cram-conformance/CramDataLossDump.java`: six one-record inputs that htsjdk
//! 6.0.0 fixed (#1837, #1843, #1840, #1887, #1891, #1876) and htsjdk-rs, which matches 5.0.0,
//! does not. Each `cram` row is the CRAM 5.0.0 wrote and each `back` row what 5.0.0 read from it.
//! The port reads 5.0.0's bytes to the same records, and writes the same input to bytes that read
//! back the same. The bytes themselves are not compared: those of a data container differ by a few
//! bytes from a local arm64 run even for a plain record, which none of these cases is about.

use std::collections::HashMap;
use std::io::Read;
use std::sync::Arc;

use htsjdk_bam::sam_file::read_sam_with;
use htsjdk_bam::tag::{Tag, TagValue};
use htsjdk_bam::text::sam_string;
use htsjdk_bam::text_parse::ValidationStringency;
use htsjdk_cram::reader::{CramReader, ReferenceSource};
use htsjdk_cram::writer::write_cram;

const HEADER: &str = "@HD\tVN:1.6\tSO:coordinate\n@SQ\tSN:chr1\tLN:2000\n@RG\tID:rg1\tSM:s\n";

struct Memory(HashMap<String, Arc<Vec<u8>>>);

impl ReferenceSource for Memory {
    fn sequence_bases(&mut self, name: &str) -> Option<Arc<Vec<u8>>> {
        self.0.get(name).cloned()
    }
}

fn golden() -> String {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/cram_data_loss.txt.gz");
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).expect("golden"))
        .read_to_string(&mut text)
        .expect("golden is gzip");
    text
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// The dump's `\uXXXX` for a char past 0x7F.
fn escape(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii() {
                c.to_string()
            } else {
                format!("\\u{:04x}", c as u32)
            }
        })
        .collect()
}

/// What the port reads from `cram`, as the dump renders a `back` or a read `err` row.
fn read_back(cram: &[u8], source: &mut Memory) -> String {
    let result = CramReader::new(cram).and_then(|mut reader| {
        let records = reader.read_all(source)?;
        let names: Vec<String> = reader
            .header
            .sequences
            .iter()
            .map(|s| s.name.clone())
            .collect();
        Ok(records
            .iter()
            .map(|r| escape(&sam_string(r, &names)))
            .collect::<Vec<_>>())
    });
    match result {
        Ok(lines) => format!("back\t{}\t{}", lines.len(), lines.join("|")),
        Err(error) => format!("err\tread\t{}", error.java_exception()),
    }
}

#[test]
fn every_input_is_written_and_read_as_htsjdk_5_0_0_does() {
    let text = golden();
    let rows: Vec<Vec<&str>> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.splitn(3, '\t').collect())
        .collect();
    let by = |kind: &str, label: &str| {
        rows.iter()
            .find(|r| r[0] == kind && r[1] == label)
            .map(|r| r[2])
    };
    let reference = by("ref", "chr1").expect("the reference");
    let mut source = Memory(HashMap::from([(
        "chr1".to_string(),
        Arc::new(reference.as_bytes().to_vec()),
    )]));

    let mut read = 0;
    let mut written = 0;
    for row in rows.iter().filter(|r| r[0] == "cram") {
        let label = row[1];
        let oracle = unhex(row[2]);
        // What 5.0.0 read back, as `back\t<count>\t<lines>` or `err\tread\t<class>`.
        let expected = match (by("back", label), by("err", label)) {
            (Some(back), _) => format!("back\t{back}"),
            (None, Some(err)) => {
                let class = err.split_once('\t').unwrap().1.split_once(':').unwrap().0;
                format!("err\tread\t{class}")
            }
            (None, None) => panic!("{label}: no read row"),
        };
        assert_eq!(
            read_back(&oracle, &mut source),
            expected,
            "{label}: reading 5.0.0's CRAM"
        );
        read += 1;

        let Some(line) = by("in", label) else {
            continue;
        };
        let (header, mut records) =
            read_sam_with(&format!("{HEADER}{line}\n"), ValidationStringency::Silent)
                .unwrap_or_else(|e| panic!("{label}: {e:?}"));
        if label == "high-byte-tag" {
            records[0]
                .tags
                .insert(Tag::new(b"XZ"), TagValue::Str("caf\u{e9}".to_string()));
        }
        let ours = write_cram(&header, &records, "", &mut source)
            .unwrap_or_else(|e| panic!("{label}: {e:?}"));
        assert_eq!(
            read_back(&ours, &mut source),
            expected,
            "{label}: the port's CRAM read back"
        );
        written += 1;
    }
    assert_eq!((read, written), (6, 5), "cases");
}
