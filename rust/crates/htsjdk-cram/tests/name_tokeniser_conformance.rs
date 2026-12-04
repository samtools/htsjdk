//! The CRAM 3.1 read-name tokeniser on names past 0x7F, against htsjdk 5.0.0.
//!
//! 5.0.0 writes a one-char fragment as the char's low byte and a longer one as US-ASCII, and
//! reads a char byte back sign-extended, re-encoded as UTF-8, into a buffer of the declared
//! length: so a name can come back changed, padded with zeros, or not at all
//! (`BufferOverflowException`). The golden is `tools/cram-conformance/CramNameTokeniserDump.java`
//! run against the 5.0.0 jars with `-Dfile.encoding=UTF-8`, the oracle image's charset.

use std::collections::BTreeMap;
use std::io::Read;

use htsjdk_cram::name_tokeniser::{compress, uncompress};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn from_hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
        .collect()
}

#[test]
fn names_past_0x7f_encode_and_decode_as_5_0_0_does() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/cram_name_tokeniser.txt.gz");
    let mut s = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(p).expect("golden"))
        .read_to_string(&mut s)
        .expect("gzip");
    let g: BTreeMap<&str, &str> = s.lines().filter_map(|l| l.split_once('\t')).collect();
    let mut checked = 0;
    for (key, input) in g.iter().filter(|(k, _)| k.ends_with(".in")) {
        let case = key.trim_end_matches(".in");
        let packed = compress(&from_hex(input), 0).unwrap();
        assert_eq!(hex(&packed), g[&*format!("{case}.enc")], "{case}: encode");
        let back = match uncompress(&packed, 0) {
            Ok(b) => hex(&b),
            Err(_) => "err BufferOverflowException".to_string(),
        };
        assert_eq!(back, g[&*format!("{case}.dec")], "{case}: decode");
        checked += 1;
    }
    assert_eq!(checked, 11);
}
