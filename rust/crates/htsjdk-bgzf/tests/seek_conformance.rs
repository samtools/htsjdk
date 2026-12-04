//! `BgzfReader::seek_virtual` against `BlockCompressedInputStream.seek` of htsjdk 5.0.0
//! (`tools/bgzf-conformance/SeekDump.java`): where a virtual pointer may stand, what is read from
//! there, and the file pointer before and after, on short-block files whole, without their
//! terminator, concatenated, cut short and empty. Each case is run serially and reading ahead.

use std::io::{Cursor, Read};

use htsjdk_bgzf::{vfp, BgzfError, BgzfReader};

fn golden() -> Vec<(String, Vec<u8>, Vec<String>)> {
    let mut text = String::new();
    flate2::read::GzDecoder::new(&include_bytes!("data/seek.txt.gz")[..])
        .read_to_string(&mut text)
        .unwrap();
    let mut cases = Vec::new();
    let mut file = Vec::new();
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let (kind, name, payload) = (
            parts.next().unwrap(),
            parts.next().unwrap(),
            parts.next().unwrap_or(""),
        );
        match kind {
            "file" => {
                file = (0..payload.len() / 2)
                    .map(|i| u8::from_str_radix(&payload[2 * i..2 * i + 2], 16).unwrap())
                    .collect();
            }
            "seek" => cases.push((
                name.to_string(),
                file.clone(),
                payload.split("\\n").map(str::to_string).collect(),
            )),
            other => panic!("unknown row {other}"),
        }
    }
    cases
}

/// htsjdk's exception and message for a refusal, its source taken out as the dump takes it out.
fn java(error: &BgzfError) -> String {
    match error {
        BgzfError::InvalidFilePointer(pos) => format!("IOException: Invalid file pointer: {pos}"),
        BgzfError::PrematureEnd => "FileTruncatedException: Premature end of file: ".into(),
        BgzfError::IncorrectHeaderSize => "IOException: Incorrect header size for file: ".into(),
        BgzfError::UnexpectedBlockLength(n) => {
            format!("IOException: Unexpected compressed block length: {n}")
        }
        BgzfError::InvalidGzipHeader => "SAMFormatException: Invalid GZIP header".into(),
        other => format!("{other:?}"),
    }
}

fn addresses(file: &[u8]) -> Vec<u64> {
    let mut at = Vec::new();
    let mut i = 0;
    while i + 18 <= file.len() {
        at.push(i as u64);
        i += u16::from_le_bytes([file[i + 16], file[i + 17]]) as usize + 1;
    }
    at
}

/// The operations of `SeekDump.java`, recovered from the pointers it printed.
fn answers(file: &[u8], wanted: &[String], threads: usize) -> Vec<String> {
    let mut reader = BgzfReader::with_threads(Cursor::new(file.to_vec()), threads);
    let mut out = Vec::new();
    for row in wanted {
        let mut fields = row.split(' ');
        let pointer: u64 = fields.next().unwrap().parse().unwrap();
        let length: usize = fields.next().unwrap()["len=".len()..].parse().unwrap();
        let mut answer = format!("{pointer} len={length} ");
        match reader.seek_virtual(pointer) {
            Err(error) => answer += &java(&error),
            Ok(()) => {
                answer += &format!("fp={}", reader.virtual_pos());
                let mut buffer = vec![0u8; length];
                let mut got = 0;
                let failed = loop {
                    if got == length {
                        break None;
                    }
                    match reader.read(&mut buffer[got..]) {
                        Ok(0) => break None,
                        Ok(n) => got += n,
                        Err(e) => break Some(e),
                    }
                };
                match failed {
                    Some(e) => {
                        answer += &java(e.get_ref().unwrap().downcast_ref::<BgzfError>().unwrap())
                    }
                    None => {
                        answer += &format!(
                            " read={} fp={}",
                            String::from_utf8_lossy(&buffer[..got]),
                            reader.virtual_pos()
                        )
                    }
                }
            }
        }
        out.push(answer);
    }
    out
}

#[test]
fn a_seek_answers_as_htsjdk_5_0_0_answers() {
    let cases = golden();
    assert_eq!(cases.len(), 7);
    for (name, file, wanted) in &cases {
        // The rows' pointers stand where the dump's operations put them.
        let blocks = addresses(file);
        for row in wanted {
            let pointer: u64 = row.split(' ').next().unwrap().parse().unwrap();
            let address = vfp::block_address(pointer);
            assert!(
                address == 5 || address == file.len() as u64 || blocks.contains(&address),
                "{name}: {row}"
            );
        }
        for threads in [1, 4] {
            let got = answers(file, wanted, threads);
            assert_eq!(got.len(), wanted.len());
            for (i, (got, wanted)) in got.iter().zip(wanted).enumerate() {
                assert_eq!(got, wanted, "{name}, {threads} threads, operation {i}");
            }
        }
    }
}
