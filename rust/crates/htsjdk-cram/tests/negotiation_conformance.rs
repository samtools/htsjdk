//! Conformance for codec negotiation, against `CompressionHeaderFactory` and the default
//! `CompressionHeaderEncodingMap`.
//!
//! Goldens from `tools/cram-conformance/CramNegotiationDump.java` in the pinned oracle.
//!
//! The rows that justify the suite:
//!
//! ```text
//! compressor  all-the-same  1000 bytes  29  23  RANSNx16
//! tag         XBZ  61626300,646566676800  BYTE_ARRAY_STOP  09e058425a
//! tag         XBB  630100000001,63020000000102  BYTE_ARRAY_LEN  0104e05842420104e0584242
//! dictionary  same-tags-opposite-order  XAc,XBc;XBc,XAc  .;XAcXBc  indexes=1,1
//! ```
//!
//! A tie between GZIP and rANS Nx16 goes to GZIP, the trial's first candidate, and so does an empty
//! block, which is never trialled. Every `Z` becomes a stop-byte array whose stop byte is a tab. A
//! `B` of two sizes under the threshold becomes a length-prefixed array whose two halves are both
//! external on the same content id. And two records whose tags differ only in order share one
//! dictionary entry.
//!
//! The gzip lengths are the reference's: htsjdk compresses with the JDK's `Deflater`, whose output
//! length is its zlib's business and not this crate's. Every row carries both lengths, so the rule
//! is checked without one.

use std::io::Read;

use htsjdk_cram::encoding_map::{DataSeries, EncodingId};
use htsjdk_cram::negotiation::{
    tag_encoding, tag_id_as_int, tag_id_dictionary, trial_choice, unused_byte, Compressor,
};

fn corpus() -> String {
    corpus_of("cram_negotiation.txt.gz")
}

/// `cram_negotiation.txt.gz` is the dump under `-Dsamjdk.use_libdeflate=false`,
/// `cram_negotiation_libdeflate.txt.gz` the same dump with libdeflate on, as 5.0.0 ships.
fn corpus_of(file: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(file);
    let file = std::fs::File::open(&path).expect("corpus");
    let mut text = String::new();
    flate2::read::GzDecoder::new(file)
        .read_to_string(&mut text)
        .expect("corpus is gzip");
    text
}

fn rows<'a>(corpus: &'a str, kind: &str) -> Vec<Vec<&'a str>> {
    let prefix = format!("{kind}\t");
    corpus
        .lines()
        .filter_map(|line| line.strip_prefix(&prefix))
        .map(|rest| rest.split('\t').collect())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_string();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    if text == "-" {
        return Vec::new();
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

/// The compressor a tag's trial picks on its first block, from the two lengths the reference
/// measured.
#[test]
fn the_compressor_is_the_reference_choice() {
    let corpus = corpus();
    let mut compared = 0;
    let mut ties = 0;
    for row in rows(&corpus, "compressor") {
        let (label, data, gzip, rans, chosen) = (
            row[0],
            row[1],
            row[2].parse::<usize>().expect("gzip length"),
            row[3].parse::<usize>().expect("rANS Nx16 length"),
            row[4],
        );
        // An empty block is not a trial: it takes the first candidate whatever the lengths say.
        let expected = if data == "-" {
            Compressor::Gzip
        } else {
            trial_choice(gzip, rans)
        };
        assert_eq!(expected.name(), chosen, "compressor {label}");
        if gzip == rans {
            assert_eq!(chosen, "GZIP", "compressor {label} is a tie");
            ties += 1;
        }
        compared += 1;
    }
    assert_eq!(compared, 7, "compressor choices compared");
    assert_eq!(ties, 1, "of them a tie");

    // And the rule stated on its own.
    assert_eq!(trial_choice(10, 10), Compressor::Gzip);
    assert_eq!(trial_choice(10, 9), Compressor::RansNx16);
    assert_eq!(trial_choice(9, 10), Compressor::Gzip);
}

/// A tag's encoding, from its type and the sizes of its values.
#[test]
fn a_tag_gets_the_reference_encoding() {
    let corpus = corpus();
    let mut compared = 0;
    let mut stop_encodings = 0;
    for row in rows(&corpus, "tag") {
        let (name, values, id, parameters) = (row[0], row[1], row[2], row[3]);
        let tag_type = name.as_bytes()[2];
        let tag_id = tag_id_as_int(&[name.as_bytes()[0], name.as_bytes()[1], tag_type]);

        let values: Vec<Vec<u8>> = values.split(',').map(unhex).collect();
        let sizes: Vec<usize> = values.iter().map(|value| value.len()).collect();
        let data: Vec<u8> = values.concat();

        let encoding = tag_encoding(tag_type, tag_id, &sizes, &data);
        assert_eq!(encoding_name(encoding.id), id, "tag {name}");
        assert_eq!(hex(&encoding.parameters), parameters, "tag {name}");
        if encoding.id == EncodingId::ByteArrayStop {
            stop_encodings += 1;
        }
        compared += 1;
    }
    assert_eq!(compared, 11, "tag encodings compared");
    assert_eq!(stop_encodings, 3, "of them stop-byte arrays");
}

fn encoding_name(id: EncodingId) -> &'static str {
    id.name()
}

/// The stop byte of a `Z` is a tab, chosen rather than searched for, and the one a long `B` gets is
/// searched for.
#[test]
fn the_stop_byte_is_chosen_for_one_type_and_found_for_the_other() {
    let corpus = corpus();

    // A Z of two sizes: the parameters begin with the stop byte, and it is 0x09.
    let z = rows(&corpus, "tag")
        .into_iter()
        .find(|row| row[0] == "XBZ")
        .expect("the two-size Z");
    assert_eq!(&unhex(z[3])[..1], b"\t");

    // A B whose values are both over the threshold: the stop byte is one its data never uses.
    let b = rows(&corpus, "tag")
        .into_iter()
        .find(|row| row[0] == "XCB")
        .expect("the long B");
    let data: Vec<u8> = b[1].split(',').map(unhex).collect::<Vec<_>>().concat();
    assert_eq!(i32::from(unhex(b[3])[0]), unused_byte(&data));

    // And the search returns -1 only when every byte value appears.
    let all: Vec<u8> = (0..=255u8).collect();
    assert_eq!(unused_byte(&all), -1);
    assert_eq!(unused_byte(&[]), 0);
}

/// The dictionary, and the index each record is given.
#[test]
fn the_dictionary_is_the_reference_dictionary() {
    let corpus = corpus();
    let mut compared = 0;
    for row in rows(&corpus, "dictionary") {
        let (label, input, expected, indexes) = (row[0], row[1], row[2], row[3]);

        let records: Vec<Vec<[u8; 3]>> = input
            .split(';')
            .map(|record| {
                record
                    .split(',')
                    .map(|name| {
                        let bytes = name.as_bytes();
                        [bytes[0], bytes[1], bytes[2]]
                    })
                    .collect()
            })
            .collect();

        let (groups, given) = tag_id_dictionary(&records);
        let shown = groups
            .iter()
            .map(|group| {
                if group.is_empty() {
                    ".".to_string()
                } else {
                    group
                        .iter()
                        .map(|id| String::from_utf8_lossy(id).to_string())
                        .collect()
                }
            })
            .collect::<Vec<_>>()
            .join(";");
        assert_eq!(shown, expected, "dictionary {label}");
        assert_eq!(
            format!(
                "indexes={}",
                given
                    .iter()
                    .map(|index| index.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            indexes,
            "dictionary {label} indexes"
        );
        compared += 1;
    }
    assert_eq!(compared, 4, "dictionaries compared");

    // Group 0 is the empty one every container carries, so a record's index is never zero unless
    // it has no tags at all.
    let (groups, indexes) = tag_id_dictionary(&[Vec::new(), vec![*b"XAc"]]);
    assert!(groups[0].is_empty());
    assert_eq!(indexes, [0, 1]);
}

/// The fixed table: every data series the default strategy names, and the encoding it names it
/// with. Nothing here depends on the records.
#[test]
fn the_data_series_table_is_fixed() {
    let corpus = corpus();
    let series = rows(&corpus, "series");
    assert_eq!(series.len(), 32, "data series named");

    // Three series are stop-byte arrays and the rest external. The three are the ones whose
    // values have no fixed width and no length of their own: the read name, an insertion and a
    // soft clip.
    let external = series.iter().filter(|row| row[2] == "EXTERNAL").count();
    let stop: Vec<&str> = series
        .iter()
        .filter(|row| row[2] == "BYTE_ARRAY_STOP")
        .map(|row| row[0])
        .collect();
    assert_eq!(stop, ["RN", "IN", "SC"]);

    // And six of the thirty-two are not in the map at all. Three are the series htsjdk does not
    // read, two are the ones it does not write, and a reader that expects every series to be
    // named finds nothing for them rather than a default.
    let absent: Vec<&str> = series
        .iter()
        .filter(|row| row[2] == "-")
        .map(|row| row[0])
        .collect();
    assert_eq!(absent, ["TC", "TN", "BB", "QQ", "TM", "TV"]);
    assert_eq!(external + stop.len() + absent.len(), series.len());

    // And every series is on the content id the port gives it. The read name's stop byte is zero,
    // which the name tokeniser needs, where the insertion's and the soft clip's are a tab.
    for row in &series {
        if row[2] == "-" {
            continue;
        }
        let id = DataSeries::by_canonical_name(&row[0].as_bytes().try_into().expect("two bytes"))
            .expect("a known series")
            .content_id();
        let expected = match row[0] {
            "RN" => format!("00{id:02x}"),
            "IN" | "SC" => format!("09{id:02x}"),
            _ => format!("{id:02x}"),
        };
        assert_eq!(row[3], expected, "{}: parameters", row[0]);
    }
}

/// The data `CramNegotiationDump.compressor` trials, by label.
fn trial_data(label: &str) -> Vec<u8> {
    match label {
        "empty" => Vec::new(),
        "one-byte" => vec![0x41],
        "all-the-same" => vec![0x41; 1000],
        "two-symbols" => (0..1000)
            .map(|i| if i % 2 == 0 { b'A' } else { b'C' })
            .collect(),
        "ascending" => (0..256).map(|i| i as u8).collect(),
        "ascending-x4" => (0..1024).map(|i| i as u8).collect(),
        "text" => b"the quick brown fox jumps over the lazy dog".to_vec(),
        other => panic!("unknown trial {other}"),
    }
}

/// With htsjdk 5.0.0's default deflater, libdeflate, the port's own GZIP and rANS Nx16 lengths are
/// the reference's, and so is the choice they make. Under libdeflate a one-byte block goes to
/// rANS Nx16, where the JDK's zlib keeps it on GZIP: the deflater moves the choice.
#[test]
fn the_default_deflater_trials_as_htsjdk_5_0_0_with_libdeflate() {
    let corpus = corpus_of("cram_negotiation_libdeflate.txt.gz");
    let mut compared = 0;
    for row in rows(&corpus, "compressor") {
        let data = trial_data(row[0]);
        let gzip =
            htsjdk_cram::gzip::compress_with(&data, 5, htsjdk_cram::gzip::Deflater::default());
        let rans = htsjdk_cram::rans_nx16::compress(&data, 0);
        assert_eq!(
            (gzip.len().to_string(), rans.len().to_string()),
            (row[2].to_string(), row[3].to_string()),
            "lengths of {}",
            row[0]
        );
        let chosen = if data.is_empty() {
            Compressor::Gzip
        } else {
            trial_choice(gzip.len(), rans.len())
        };
        assert_eq!(chosen.name(), row[4], "choice for {}", row[0]);
        compared += 1;
    }
    assert_eq!(compared, 7);
}
