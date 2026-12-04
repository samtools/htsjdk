//! A SAM line 5.0.0's `SAMLineParser` reports an error on, at each stringency.
//!
//! 5.0.0 reports an empty field, a name not in the dictionary, an invalid read base and a tag it
//! cannot decode through the stringency, so only `STRICT` refuses on that alone. At `LENIENT` and
//! `SILENT` the line parses on: an empty number is then fatal, a name, CIGAR or base is written
//! back as read (an empty one included), and an undecodable tag is dropped. The golden is
//! `tools/sam-text-conformance/SamStringencyDump.java` run against the 5.0.0 jars.

use std::collections::BTreeMap;
use std::io::Read;

use htsjdk_bam::text::sam_string;
use htsjdk_bam::text_parse::{parse_line_with, ParseError, ValidationStringency};

fn golden() -> BTreeMap<String, String> {
    let p =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/sam_stringency.txt.gz");
    let mut s = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(p).expect("golden"))
        .read_to_string(&mut s)
        .expect("gzip");
    s.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn a_reported_error_is_refused_only_where_5_0_0_refuses_it() {
    let g = golden();
    let mut checked = 0;
    for (key, line) in g.iter().filter(|(k, _)| k.ends_with(".in")) {
        let case = key.trim_end_matches(".in");
        // The `nodict_` lines are parsed against a header with no `@SQ`.
        let dictionary = !case.starts_with("nodict_");
        let names: Vec<String> = if dictionary {
            vec!["chr1".to_string()]
        } else {
            Vec::new()
        };
        let resolve = |n: &str| (dictionary && n == "chr1").then_some(0);
        let line = line.replace("\\t", "\t");
        for (label, s) in [
            ("STRICT", ValidationStringency::Strict),
            ("LENIENT", ValidationStringency::Lenient),
            ("SILENT", ValidationStringency::Silent),
        ] {
            // A tag error that survives `SILENT` is `setAttribute`'s `IllegalArgumentException`
            // for a name that is not two characters; every other refusal is a `SAMFormatException`.
            let fatal_tag = matches!(
                parse_line_with(&line, resolve, ValidationStringency::Silent),
                Err(ParseError::BadTag(_))
            );
            let ours = match parse_line_with(&line, resolve, s) {
                Ok(r) => format!("ok\t{}", sam_string(&r, &names)),
                Err(ParseError::BadTag(_)) if fatal_tag => "err\tIllegalArgumentException".into(),
                Err(_) => "err\tSAMFormatException".to_string(),
            };
            assert_eq!(ours, g[&format!("{case}.{label}")], "{case} at {label}");
            checked += 1;
        }
    }
    assert_eq!(checked, 156, "52 lines at three stringencies");
}
