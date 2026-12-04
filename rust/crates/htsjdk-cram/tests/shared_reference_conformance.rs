//! One `FastaReference` shared by two CRAM readers whose `@SQ` orders differ, against htsjdk
//! 5.0.0, where one `SamReaderFactory.referenceSequence(fa)` shares one `ReferenceSource`.
//!
//! 5.0.0 caches the last contig by index alone, so the second reader gets the first reader's
//! contig 0 and its slice MD5 check throws `CRAMException`. The golden is
//! `tools/cram-conformance/CramSharedReferenceDump.java`; this side writes the same CRAMs with
//! its own writer, whose compressed bytes differ from 5.0.0's but not what is read.

use std::collections::BTreeMap;
use std::io::Read;

use htsjdk_bam::cigar::{Cigar, CigarElement, Op};
use htsjdk_bam::header::{SamHeader, SequenceRecord};
use htsjdk_bam::record::BamRecord;
use htsjdk_cram::reader::{CramReader, FastaReference, ReferenceSource};
use htsjdk_cram::writer::write_cram;

fn cram(fa: &std::path::Path, name: &str, order: [&str; 2]) -> Vec<u8> {
    let mut header = SamHeader::new();
    header.set_sort_order("coordinate");
    for c in order {
        header.sequences.push(SequenceRecord::new(c, 40));
    }
    let base = if order[0] == "c1" { b'A' } else { b'C' };
    let record = BamRecord {
        read_name: name.to_string(),
        reference_index: 0,
        alignment_start: 1,
        mapping_quality: 30,
        cigar: Cigar::new(vec![CigarElement {
            length: 8,
            op: Op::M,
        }]),
        read_bases: vec![base; 8],
        base_qualities: vec![30; 8],
        ..BamRecord::default()
    };
    write_cram(&header, &[record], name, &mut FastaReference::open(fa)).unwrap()
}

fn first(cram: &[u8], source: &mut dyn ReferenceSource) -> Result<String, String> {
    let mut reader = CramReader::new(cram).map_err(|e| e.java_exception().to_string())?;
    let records = reader
        .next_container(source)
        .map_err(|e| e.java_exception().to_string())?
        .unwrap();
    let r = &records[0];
    Ok(format!(
        "{} {}",
        reader.header.sequences[r.reference_index as usize].name,
        String::from_utf8_lossy(&r.read_bases)
    ))
}

fn run(
    a: &[u8],
    b: &[u8],
    sa: &mut dyn ReferenceSource,
    sb: Option<&mut dyn ReferenceSource>,
) -> String {
    let x = match first(a, sa) {
        Ok(x) => x,
        Err(class) => return format!("err {class}"),
    };
    let y = match sb {
        Some(sb) => first(b, sb),
        None => first(b, sa),
    };
    match y {
        Ok(y) => format!("ok A {x} B {y}"),
        Err(class) => format!("err {class}"),
    }
}

#[test]
fn a_shared_source_hands_out_contigs_by_index_as_5_0_0_does() {
    let dir = std::env::temp_dir().join(format!("htsjdk-rs-shared-ref-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fa = dir.join("r.fa");
    std::fs::write(
        &fa,
        format!(">c1\n{}\n>c2\n{}\n", "A".repeat(40), "C".repeat(40)),
    )
    .unwrap();
    std::fs::write(
        dir.join("r.fa.fai"),
        "c1\t40\t4\t40\t41\nc2\t40\t49\t40\t41\n",
    )
    .unwrap();
    let a = cram(&fa, "A", ["c1", "c2"]);
    let b = cram(&fa, "B", ["c2", "c1"]);
    let same = cram(&fa, "S", ["c1", "c2"]);

    let mut ours = BTreeMap::new();
    ours.insert(
        "separate",
        run(
            &a,
            &b,
            &mut FastaReference::open(&fa),
            Some(&mut FastaReference::open(&fa)),
        ),
    );
    ours.insert("shared", run(&a, &b, &mut FastaReference::open(&fa), None));
    ours.insert(
        "shared_same_order",
        run(&a, &same, &mut FastaReference::open(&fa), None),
    );
    std::fs::remove_dir_all(&dir).ok();

    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/cram_shared_reference.txt.gz");
    let mut s = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(p).expect("golden"))
        .read_to_string(&mut s)
        .expect("gzip");
    let golden: BTreeMap<&str, &str> = s.lines().filter_map(|l| l.split_once('\t')).collect();
    assert_eq!(golden.len(), 3);
    for (case, want) in golden {
        assert_eq!(ours[case], want, "{case}");
    }
}
