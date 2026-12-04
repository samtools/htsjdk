//! A BAM whose BGZF stream has empty blocks before its end, read as htsjdk 5.0.0's `SamReader`
//! reads it.
//!
//! The golden is `tools/bam-conformance/BamEmptyBlockDump.java` run against the 5.0.0 jars: an
//! uncompressed BAM, and for each case the offsets where empty blocks were put and what 5.0.0
//! read back. This side rebuilds each file from the same bytes and cuts with its own deflater,
//! which does not change what is read.

use std::io::{Read, Write};

use htsjdk_bam::reader::{BamReader, BamStreamReader};
use htsjdk_bgzf::{decompress_all, empty_block_runs, BgzfReader, BgzfWriter, EMPTY_GZIP_BLOCK};

fn from_hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
        .collect()
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let mut w = BgzfWriter::new(Vec::new());
    w.write_all(bytes).unwrap();
    w.into_inner_without_terminator().unwrap()
}

fn file(raw: &[u8], cuts: &[(usize, usize)]) -> Vec<u8> {
    let mut file = Vec::new();
    let mut at = 0;
    for &(offset, count) in cuts {
        file.extend(deflate(&raw[at..offset]));
        for _ in 0..count {
            file.extend_from_slice(&EMPTY_GZIP_BLOCK);
        }
        at = offset;
    }
    file.extend(deflate(&raw[at..]));
    file.extend_from_slice(&EMPTY_GZIP_BLOCK);
    file
}

/// What `BamStreamReader` reads off the file, as `SamReaderFactory` opens one.
fn stream(raw: &[u8], cuts: &[(usize, usize)], threads: usize) -> String {
    let file = file(raw, cuts);
    let bgzf = BgzfReader::with_threads(std::io::Cursor::new(file), threads);
    let mut names = Vec::new();
    let reader = match BamStreamReader::from_file(bgzf) {
        Ok(r) => r,
        Err(_) => return "err after ".to_string(),
    };
    for record in reader {
        match record {
            Ok(r) => names.push(r.read_name),
            Err(_) => return format!("err after {}", names.join(",")),
        }
    }
    format!("ok {}", names.join(","))
}

/// [`stream`] through `read_into`, one record decoded over the last.
fn stream_into(raw: &[u8], cuts: &[(usize, usize)], threads: usize) -> String {
    let file = file(raw, cuts);
    let bgzf = BgzfReader::with_threads(std::io::Cursor::new(file), threads);
    let mut names = Vec::new();
    let mut reader = match BamStreamReader::from_file(bgzf) {
        Ok(r) => r,
        Err(_) => return "err after ".to_string(),
    };
    let mut record = htsjdk_bam::record::BamRecord::default();
    while let Some(read) = reader.read_into(&mut record) {
        match read {
            Ok(()) => names.push(record.read_name.clone()),
            Err(_) => return format!("err after {}", names.join(",")),
        }
    }
    format!("ok {}", names.join(","))
}

fn read(raw: &[u8], cuts: &[(usize, usize)]) -> String {
    let file = file(raw, cuts);
    let plain = decompress_all(&file).unwrap();
    assert_eq!(plain, raw, "the cuts keep the bytes");
    let mut names = Vec::new();
    let reader = match BamReader::with_empty_blocks(&plain, &empty_block_runs(&file)) {
        Ok(r) => r,
        Err(_) => return "err after ".to_string(),
    };
    for record in reader {
        match record {
            Ok(r) => names.push(r.read_name),
            Err(_) => return format!("err after {}", names.join(",")),
        }
    }
    format!("ok {}", names.join(","))
}

#[test]
fn empty_blocks_end_or_break_the_records_where_5_0_0_does() {
    let p =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/bam_empty_block.txt.gz");
    let mut s = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(p).expect("golden"))
        .read_to_string(&mut s)
        .expect("gzip");
    let raw = from_hex(s.lines().next().unwrap().rsplit('\t').next().unwrap());

    let mut checked = 0;
    for line in s.lines().filter(|l| l.starts_with("case\t")) {
        let f: Vec<&str> = line.splitn(4, '\t').collect();
        let cuts: Vec<(usize, usize)> = f[2]
            .split(',')
            .filter(|c| *c != "-")
            .map(|c| {
                let (o, n) = c.split_once(':').unwrap();
                (o.parse().unwrap(), n.parse().unwrap())
            })
            .collect();
        // 5.0.0 names the exception; the port only says it failed.
        let want = match f[3].split_once(' ') {
            Some(("err", rest)) => format!("err after {}", rest.split_once("after ").unwrap().1),
            _ => f[3].to_string(),
        };
        assert_eq!(read(&raw, &cuts), want, "{}", f[1]);
        for threads in [1, 4] {
            assert_eq!(
                stream(&raw, &cuts, threads),
                want,
                "{} streamed, {threads} threads",
                f[1]
            );
            assert_eq!(
                stream_into(&raw, &cuts, threads),
                want,
                "{} read_into, {threads} threads",
                f[1]
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 28);
}
