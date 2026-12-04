//! `SortingCollection` against htsjdk 5.0.0 (`tools/bam-conformance/SortingCollectionDump.java`):
//! the dump's keys added in order under each `maxRecordsInRam`, read back in the dump's order, with
//! as many runs written, whatever the thread count.

use std::io::{self, BufRead, Read};

use htsjdk_bam::sorting_collection::{
    BamRecordCodec, SortingCodec, SortingCollection, MAX_OPEN_RUNS,
};

fn golden() -> Vec<Vec<String>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/sorting_collection.txt.gz");
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text.lines()
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect()
}

/// The dump's `RecCodec`: key and id as `DataOutputStream.writeInt`s.
#[derive(Clone, Copy)]
struct RecCodec;

impl SortingCodec<(i32, i32)> for RecCodec {
    fn encode(&self, record: &(i32, i32), out: &mut Vec<u8>) -> io::Result<()> {
        out.extend_from_slice(&record.0.to_be_bytes());
        out.extend_from_slice(&record.1.to_be_bytes());
        Ok(())
    }

    fn decode<R: BufRead>(&self, input: &mut R) -> io::Result<Option<(i32, i32)>> {
        if input.fill_buf()?.is_empty() {
            return Ok(None);
        }
        let mut bytes = [0u8; 8];
        input.read_exact(&mut bytes)?;
        let int = |i: usize| i32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
        Ok(Some((int(0), int(4))))
    }
}

#[test]
fn records_come_back_in_htsjdk_5_0_0_s_order() {
    let rows = golden();
    let keys: Vec<i32> = rows[0][2].split(' ').map(|k| k.parse().unwrap()).collect();
    let cases: Vec<&Vec<String>> = rows.iter().filter(|r| r[0] == "order").collect();
    assert_eq!(cases.len(), 7);
    for threads in [1, 4] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| {
            for case in &cases {
                let max: usize = case[1].parse().unwrap();
                let by_key = |a: &(i32, i32), b: &(i32, i32)| a.0.cmp(&b.0);
                let mut sc =
                    SortingCollection::new(RecCodec, by_key, max, std::env::temp_dir()).unwrap();
                for (id, &key) in keys.iter().enumerate() {
                    sc.add((key, id as i32)).unwrap();
                }
                let runs = rows
                    .iter()
                    .find(|r| r[0] == "runs" && r[1] == case[1])
                    .unwrap()[2]
                    .parse::<usize>()
                    .unwrap();
                // doneAdding spills the last batch, never empty after an add, once something has.
                let spilled = sc.spills() + usize::from(sc.spills() > 0);
                if runs < MAX_OPEN_RUNS {
                    assert_eq!(spilled, runs, "runs at max {max}");
                }
                let ids: Vec<String> = sc
                    .into_sorted()
                    .unwrap()
                    .map(|r| r.unwrap().1.to_string())
                    .collect();
                assert_eq!(ids.join(" "), case[2], "max {max}, {threads} threads");
            }
        });
    }
}

#[test]
fn zero_records_in_ram_is_refused() {
    let rows = golden();
    let err = rows.iter().find(|r| r[0] == "err").unwrap();
    assert_eq!(
        err[1..],
        [
            "max=0",
            "IllegalArgumentException",
            "maxRecordsInRam must be > 0"
        ]
    );
    let by_key = |a: &(i32, i32), b: &(i32, i32)| a.0.cmp(&b.0);
    let refused = SortingCollection::new(RecCodec, by_key, 0, std::env::temp_dir()).err();
    assert_eq!(refused.as_deref(), Some(err[3].as_str()));
}

#[test]
fn bam_records_spill_and_come_back_whole() {
    let bam = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/bam-conformance/queries.bam"),
    )
    .unwrap();
    let records: Vec<_> = htsjdk_bam::BamReader::new(&htsjdk_bgzf::decompress_all(&bam).unwrap())
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let by_start = |a: &htsjdk_bam::BamRecord, b: &htsjdk_bam::BamRecord| {
        b.alignment_start.cmp(&a.alignment_start)
    };
    let mut want = records.clone();
    want.sort_by(by_start);
    let mut sc = SortingCollection::new(BamRecordCodec, by_start, 7, std::env::temp_dir()).unwrap();
    for record in records {
        sc.add(record).unwrap();
    }
    assert!(sc.spills() > 1);
    let encode = |r: &htsjdk_bam::BamRecord| {
        let mut out = Vec::new();
        r.encode_into(&mut out).unwrap();
        out
    };
    let got: Vec<Vec<u8>> = sc
        .into_sorted()
        .unwrap()
        .map(|r| encode(&r.unwrap()))
        .collect();
    assert!(got == want.iter().map(encode).collect::<Vec<_>>());
}
