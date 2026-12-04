//! Conformance for BCF2, written and read, against the oracle.
//!
//! Golden from `tools/vcf-conformance/Bcf2Dump.java`, which runs `VcfFormatConverter`'s three
//! conversions on each case and prints the case's VCF text beside the outputs, so this replays
//! exactly what was measured:
//!
//! ```text
//! in    <case>  <VCF text>
//! bcf   <case>  <the BCF written from it>
//! vcf   <case>  <that BCF read and written as VCF>
//! bcf2  <case>  <that BCF read and written as BCF>
//! read  <case>  <a damaged BCF>
//! err   <case>  <stage>  <class>  <message>
//! ```
//!
//! Every byte is compared: the INFO block's hash order, the GQ cap, the copied genotype blocks
//! and the refusals' messages are all in it.

use std::collections::HashMap;
use std::io::Read;

use htsjdk_vcf::bcf2::codec::read_bcf;
use htsjdk_vcf::bcf2::writer::{Bcf2Writer, Origin};
use htsjdk_vcf::bcf2::Bcf2Error;
use htsjdk_vcf::encoder::VcfEncoder;
use htsjdk_vcf::reader::read_vcf;

fn golden() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/bcf2.txt.gz");
    let file = std::fs::File::open(&path).expect("golden");
    let mut text = String::new();
    flate2::read::GzDecoder::new(file)
        .read_to_string(&mut text)
        .expect("golden is gzip");
    text
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

/// What one stage produced: its bytes, or the exception.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Bytes(Vec<u8>),
    Refused(String, String),
}

fn refused(e: Bcf2Error) -> Outcome {
    Outcome::Refused(e.class.to_string(), e.message)
}

fn to_bcf(text: &str) -> Outcome {
    let file = match read_vcf(text) {
        Ok(file) => file,
        Err(f) => return Outcome::Refused(f.error.class().into(), f.error.message()),
    };
    let mut writer = match Bcf2Writer::new(&file.header, false) {
        Ok(w) => w,
        Err(e) => return refused(e),
    };
    let mut out = writer.header_bytes();
    for vc in &file.records {
        match writer.encode(vc, Origin::VcfCodec) {
            Ok(bytes) => out.extend(bytes),
            Err(e) => return refused(e),
        }
    }
    Outcome::Bytes(out)
}

/// Read a BCF and write it as VCF (`bcf2 == false`) or BCF again.
fn from_bcf(bytes: &[u8], bcf2: bool, source: &str) -> Outcome {
    let file = match read_bcf(bytes) {
        Ok(file) => file,
        Err(failure) => return refused(failure.reader_exception(source)),
    };
    if bcf2 {
        let mut writer = match Bcf2Writer::new(&file.header, false) {
            Ok(w) => w,
            Err(e) => return refused(e),
        };
        let mut out = writer.header_bytes();
        for vc in &file.records {
            match writer.encode(vc, Origin::Bcf2Codec) {
                Ok(b) => out.extend(b),
                Err(e) => return refused(e),
            }
        }
        Outcome::Bytes(out)
    } else {
        let encoder = VcfEncoder::new(&file.header);
        let mut out = file.header.write();
        for vc in &file.records {
            encoder.encode_into(vc, &mut out).expect("encodes");
            out.push('\n');
        }
        Outcome::Bytes(out.into_bytes())
    }
}

#[test]
fn bcf2_matches_the_oracle() {
    let text = golden();
    let mut expected: HashMap<(String, String), Outcome> = HashMap::new();
    let mut inputs: Vec<(String, String, Vec<u8>)> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let parts: Vec<&str> = line.split('\t').collect();
        match parts[0] {
            "in" | "read" => inputs.push((parts[0].into(), parts[1].into(), unhex(parts[2]))),
            "err" => {
                expected.insert(
                    (parts[1].into(), parts[2].into()),
                    Outcome::Refused(parts[3].into(), parts[4].into()),
                );
            }
            stage => {
                expected.insert(
                    (parts[1].into(), stage.into()),
                    Outcome::Bytes(unhex(parts[2])),
                );
            }
        }
    }
    assert!(inputs.len() >= 20, "{} inputs", inputs.len());

    // The reader names the file it failed on, and the path is the run's, not the file's.
    let source_of = |case: &str, stage: &str| -> String {
        match expected.get(&(case.to_string(), stage.to_string())) {
            Some(Outcome::Refused(_, message)) => message
                .rsplit_once(", for input source: ")
                .map(|(_, s)| s.to_string())
                .unwrap_or_default(),
            _ => String::new(),
        }
    };

    let mut failures = Vec::new();
    let mut check = |case: &str, stage: &str, got: Outcome| {
        let want = expected.get(&(case.to_string(), stage.to_string()));
        if want != Some(&got) {
            let show = |o: Option<&Outcome>| match o {
                Some(Outcome::Bytes(b)) => format!("{} bytes", b.len()),
                Some(Outcome::Refused(c, m)) => format!("{c}: {m}"),
                None => "nothing".to_string(),
            };
            failures.push(format!(
                "{case}/{stage}: oracle {} port {}",
                show(want),
                show(Some(&got))
            ));
        }
    };

    for (kind, case, bytes) in &inputs {
        if kind == "read" {
            check(case, "vcf", from_bcf(bytes, false, &source_of(case, "vcf")));
            continue;
        }
        let text = String::from_utf8(bytes.clone()).expect("utf-8");
        let bcf = to_bcf(&text);
        let Outcome::Bytes(bcf_bytes) = &bcf else {
            check(case, "bcf", bcf);
            continue;
        };
        let bcf_bytes = bcf_bytes.clone();
        check(case, "bcf", bcf);
        check(case, "vcf", from_bcf(&bcf_bytes, false, ""));
        check(case, "bcf2", from_bcf(&bcf_bytes, true, ""));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every BCF the golden reads: the damaged ones, and each case's VCF converted.
fn golden_bcf_files() -> Vec<(String, Vec<u8>)> {
    let text = golden();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let parts: Vec<&str> = line.split('\t').collect();
        match parts[0] {
            "read" => files.push((parts[1].into(), unhex(parts[2]))),
            "in" => {
                let vcf = String::from_utf8(unhex(parts[2])).expect("utf-8");
                if let Outcome::Bytes(bcf) = to_bcf(&vcf) {
                    files.push((parts[1].into(), bcf));
                }
            }
            _ => {}
        }
    }
    files
}

/// The streaming reader, over every BCF the golden reads, yields the records the whole-file
/// read yields, then the same refusal.
#[test]
fn the_streaming_bcf_reader_reads_what_the_whole_file_reader_reads() {
    use htsjdk_vcf::bcf2::codec::{read_bcf_with, Bcf2StreamError, Bcf2StreamReader};
    use htsjdk_vcf::reader::GenotypeParsing;

    let mut files = golden_bcf_files();
    assert!(files.len() >= 14, "{} files", files.len());
    // The smallest file that reads, cut at every byte: the header's refusals and each record's.
    let whole = files
        .iter()
        .filter(|(_, b)| {
            read_bcf_with(b, GenotypeParsing::Eager).is_ok_and(|f| !f.records.is_empty())
        })
        .min_by_key(|(_, b)| b.len())
        .expect("a file that reads")
        .clone();
    files.extend(
        (0..whole.1.len())
            .map(|cut| (format!("{} cut at {cut}", whole.0), whole.1[..cut].to_vec())),
    );
    for (case, bytes) in &files {
        for parsing in [GenotypeParsing::Eager, GenotypeParsing::Deferred] {
            let whole = read_bcf_with(bytes, parsing);
            let stream = match Bcf2StreamReader::new(bytes.as_slice(), parsing) {
                Ok(stream) => stream,
                Err(Bcf2StreamError::Bcf2(error)) => {
                    let whole = whole.expect_err(case);
                    assert!(whole.in_header, "{case}");
                    assert_eq!(whole.error, error, "{case}");
                    continue;
                }
                Err(Bcf2StreamError::Io(error)) => panic!("{case}: {error}"),
            };
            let header = stream.header().clone();
            let mut records = Vec::new();
            let mut refused = None;
            for record in stream {
                match record {
                    Ok(vc) => records.push(vc),
                    Err(Bcf2StreamError::Bcf2(error)) => refused = Some(error),
                    Err(Bcf2StreamError::Io(error)) => panic!("{case}: {error}"),
                }
            }
            match whole {
                Ok(file) => {
                    assert_eq!(refused, None, "{case}");
                    assert_eq!(file.header, header, "{case}");
                    assert_eq!(file.records, records, "{case}");
                }
                Err(failure) => {
                    assert!(!failure.in_header, "{case}");
                    assert_eq!(Some(failure.error), refused, "{case}");
                    assert_eq!(failure.records, records, "{case}");
                }
            }
        }
    }
}

/// Every BCF the golden reads, eager and deferred (decision 0048): the same records and the same
/// bytes for a file that reads, and for one that does not, the same refusal, at the read or from
/// the first record whose genotypes are looked at.
#[test]
fn deferred_bcf_reads_refuse_what_eager_reads_refuse() {
    use htsjdk_vcf::bcf2::codec::read_bcf_with;
    use htsjdk_vcf::reader::GenotypeParsing;

    let mut files = golden_bcf_files();
    // None of the golden's damaged files breaks a genotype block, so one is made here: a BCF with
    // sorted samples whose first record's first FORMAT key is typed CHAR rather than an integer
    // offset, which `getDictionaryString` cannot cast.
    let vcf = "##fileformat=VCFv4.2\n\
               ##FORMAT=<ID=GT,Number=1,Type=String,Description=\"Genotype\">\n\
               ##contig=<ID=chr1,length=1000>\n\
               #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\ts0\ts1\n\
               chr1\t10\t.\tA\tT\t50\tPASS\t.\tGT\t0/1\t1/1\n\
               chr1\t20\t.\tC\tG\t50\tPASS\t.\tGT\t0/0\t0/1\n";
    let Outcome::Bytes(mut damaged) = to_bcf(vcf) else {
        panic!("the made-up VCF converts")
    };
    let le = |at: usize| i32::from_le_bytes(damaged[at..at + 4].try_into().unwrap()) as usize;
    let first_record = 5 + 4 + le(5);
    let genotypes_at = first_record + 8 + le(first_record);
    damaged[genotypes_at] = 0x17;
    files.push(("damaged-genotype-key".into(), damaged));

    let mut refused_late = 0;
    for (case, bytes) in &files {
        let eager = read_bcf(bytes);
        let deferred = read_bcf_with(bytes, GenotypeParsing::Deferred);
        match (eager, deferred) {
            (Ok(eager), Ok(deferred)) => {
                assert_eq!(eager.records, deferred.records, "{case}");
                for (e, d) in eager.records.iter().zip(&deferred.records) {
                    let mut we = Bcf2Writer::new(&eager.header, false).expect("a writer");
                    let mut wd = Bcf2Writer::new(&deferred.header, false).expect("a writer");
                    assert_eq!(
                        we.encode(e, Origin::Bcf2Codec),
                        wd.encode(d, Origin::Bcf2Codec),
                        "{case}"
                    );
                }
            }
            (Err(eager), Err(deferred)) => {
                assert_eq!(eager.error, deferred.error, "{case}");
                assert_eq!(eager.records, deferred.records, "{case}");
            }
            (Err(eager), Ok(deferred)) => {
                let at = eager.records.len();
                assert_eq!(&deferred.records[..at], &eager.records[..], "{case}");
                let error = deferred.records[at]
                    .genotypes
                    .try_get()
                    .expect_err("the record the eager read refused");
                assert_eq!(
                    (error.class, error.message.as_str()),
                    (eager.error.class, eager.error.message.as_str()),
                    "{case}"
                );
                refused_late += 1;
            }
            (Ok(_), Err(deferred)) => {
                panic!("{case}: only the deferred read refused: {deferred:?}")
            }
        }
    }
    assert!(files.len() >= 15, "{} files", files.len());
    eprintln!(
        "{} files, {refused_late} refused on first access",
        files.len()
    );
}

/// The BCF codec's FT goes through `GenotypeBuilder.filter(String)`, not `filters(List)`: a
/// stored `PASS` (which bcftools writes, htsjdk does not) reads as unfiltered, and two names stay
/// in the order written, unlike the VCF codec, which sorts them.
#[test]
fn bcf_ft_pass_is_unfiltered_and_names_keep_their_order() {
    let vcf = "##fileformat=VCFv4.2\n\
               ##FORMAT=<ID=GT,Number=1,Type=String,Description=\"Genotype\">\n\
               ##FORMAT=<ID=FT,Number=1,Type=String,Description=\"Genotype filter\">\n\
               ##contig=<ID=chr1,length=1000>\n\
               #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\ts0\ts1\n\
               chr1\t10\t.\tA\tT\t50\tPASS\t.\tGT:FT\t0/1:LowQD;LowGQ\t1/1:PASS\n";
    let file = read_vcf(vcf).expect("the VCF reads");
    let mut vc = file.records[0].clone();
    assert_eq!(vc.genotypes[0].filters.as_deref(), Some("LowGQ;LowQD"));
    assert_eq!(vc.genotypes[1].filters, None);

    vc.genotypes[0].filters = Some("LowQD;LowGQ".into());
    vc.genotypes[1].filters = Some("PASS".into());
    let mut writer = Bcf2Writer::new(&file.header, false).expect("a writer");
    let mut bcf = writer.header_bytes();
    bcf.extend(
        writer
            .encode(&vc, Origin::Bcf2Codec)
            .expect("the record encodes"),
    );
    let read = read_bcf(&bcf).expect("the BCF reads");
    let genotypes = &read.records[0].genotypes;
    assert_eq!(genotypes[0].filters.as_deref(), Some("LowQD;LowGQ"));
    assert_eq!(genotypes[1].filters, None);
    assert!(!genotypes[1].is_filtered());
}

/// As htsjdk 5.0.0, writing and reading: a missing value inside a list is skipped and the rest
/// shift, and `decodeIntArray` cuts AD at a MISSING inside it. htsjdk 6.0.0's #1827 keeps it in
/// place; this port does not take it (docs/htsjdk-upstream.md).
#[test]
fn bcf_skips_a_missing_value_on_write_and_on_read() {
    let vcf = "##fileformat=VCFv4.2\n\
               ##INFO=<ID=AC,Number=A,Type=Integer,Description=\"Allele count\">\n\
               ##INFO=<ID=AF,Number=A,Type=Float,Description=\"Allele frequency\">\n\
               ##FORMAT=<ID=GT,Number=1,Type=String,Description=\"Genotype\">\n\
               ##FORMAT=<ID=AD,Number=R,Type=Integer,Description=\"Allelic depths\">\n\
               ##FORMAT=<ID=XR,Number=R,Type=Integer,Description=\"Per-allele ints\">\n\
               ##contig=<ID=chr1,length=1000>\n\
               #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\ts0\n\
               chr1\t10\t.\tA\tC,G,T\t50\tPASS\tAF=0.5,.,0.25\tGT:AD:XR\t0/1:5,7,9,1:5,.,7,.\n";
    let file = read_vcf(vcf).expect("the VCF reads");
    let mut writer = Bcf2Writer::new(&file.header, false).expect("a writer");
    let mut bcf = writer.header_bytes();
    let header_len = bcf.len();
    bcf.extend(
        writer
            .encode(&file.records[0], Origin::VcfCodec)
            .expect("the record encodes"),
    );

    let out = |bytes: &[u8]| -> String {
        let Outcome::Bytes(b) = from_bcf(bytes, false, "") else {
            panic!("the BCF reads");
        };
        String::from_utf8(b).expect("utf-8")
    };
    let line = out(&bcf);
    assert!(
        line.ends_with("\tAF=0.500,0.250\tGT:AD:XR\t0/1:5,7,9,1:5,7\n"),
        "{line}"
    );

    // AD's second value made MISSING in the written bytes: `5,.,9,1` is cut there, to `5`. The
    // record's AD vector is the only INT8 `[5, 7, 9, 1]` in it.
    let mut damaged = bcf.clone();
    let ad = damaged[header_len..]
        .windows(5)
        .position(|w| w == [0x41, 5, 7, 9, 1])
        .expect("the AD vector")
        + header_len;
    damaged[ad + 2] = 0x80;
    let line = out(&damaged);
    assert!(line.ends_with("\tGT:AD:XR\t0/1:5:5,7\n"), "{line}");
    // Trailing MISSING is cut the same way.
    damaged[ad + 3] = 0x80;
    damaged[ad + 4] = 0x80;
    let line = out(&damaged);
    assert!(line.ends_with("\tGT:AD:XR\t0/1:5:5,7\n"), "{line}");

    // Written again from the BCF it reads as, nothing moves.
    let Outcome::Bytes(again) = from_bcf(&bcf, true, "") else {
        panic!("the BCF is written again");
    };
    assert_eq!(out(&again), out(&bcf));
}
