# Changelog

All notable changes to this repository, newest first. Versions are the workspace's: every crate
here moves together, because they are one port of one library and a consumer pins the set.

The format is [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); this project does not yet
follow semantic versioning, because 0.x is what an unreleased port is.

## [Unreleased]

The reference is htsjdk 5.0.0 (decision 0047). The oracle moved first and 18 of 87 suites moved
with it; each difference is ported and its golden re-frozen from the x86-64 runner.

### Added

- **VCF site records never decoded**: a `SiteRecord` whose eight site columns pass the raw
  grammar picard-rs's raw-sites reader used (plain POS, `ACGTN` REF, distinct ALTs, a sorted
  FILTER, canonical INFO with an integer END; QUAL in any number form, formatted at the write as
  decode then encode would) holds only its line and column ends: `contig`, `start`, `stop` and
  `info_value` read the text, `set_filters` and `put_info` are stored, `variant()` decodes on
  demand, `id` and `allele_texts` read ID, REF and ALT, and `encode_site_into` copies CHROM
  through ALT and the genotype block. The read
  buffer is handed to the record, INFO is checked in one byte pass that also looks each key up
  once, so an encoder whose header holds the reader's INFO ids skips its own check. Every record
  of both scale files takes this path; output is the same bytes as before and the same text as
  htsjdk's. Reading, setting FILTER to PASS and writing at level 2 (igzip, one thread, system
  malloc), against the entry below: the cohort from 40.5 G instructions and 2.6 s CPU to
  33.2 G and 2.2 s, gnomAD chr20 sites from 46.4 G and 2.7 s to 27.6 G and 1.7 s, 8-11 MB peak
  RSS either way; htsjdk takes 114 G and 8.0 s, and 167 G and 9.8 s, at 1.34-1.35 GB. A reader
  opened `for_encoding()` looks every INFO key up at the read (1.1-1.3 G), so the encoder skips
  its own walk (2.3-2.5 G); one that only reads does not, and reads `site_records` in 11.0 G and
  0.72 s, and 14.9 G and 0.90 s, from 15.9 G and 0.97 s, and 29.0 G and 1.61 s.
  `VcfStreamReader::with_header` reads the records after a header read elsewhere, and `lossy()`
  reads lines as `String::from_utf8_lossy` does, for gatk-rs's plain-file reader.

- **VCF records with INFO left as text**: `VcfStreamReader::site_records` yields `SiteRecord`s,
  decoded as `records()` decodes them but with INFO kept as its text when re-encoding would give
  that text back (keys strictly ascending, no field the decoder rewrites), so nothing is built
  for it; `SiteRecord::info_value` reads one key, `into_variant` decodes the rest, and
  `VcfEncoder::encode_site_into` writes the text, merging in by key whatever was put since the
  read. `VcfRecords::skipping` passes lines over undecoded but counted, as gatk-rs's
  `Records::skipping` did. The INFO texts the decoder rewrites (`KEY=`, a Flag's `KEY=0`, a
  bare non-Flag, duplicates, `%` under 4.3) take the old path; every record of both scale
  files took the text path. Reading, setting FILTER to PASS and writing at level 2 (igzip, one
  thread, system malloc): the 32-sample cohort (517 k records) from 58.1 G instructions and
  4.0-4.3 s CPU to 40.5 G and 2.8-3.1 s, gnomAD chr20 sites (5.6 M) from 83.4-84.2 G and
  4.8-5.5 s to 46.5 G and 2.9-3.6 s, 8-10 MB peak RSS either way (CPU taken at load average
  30-50). htsjdk's `VCFFileReader` into `VariantContextWriter` takes 112-115 G and 8.5-9.0 s,
  and 168-169 G and 10.8 s, at 1.34-1.37 GB; through libdeflate the bytes are its bytes. The
  eager path gains from the same work: no allocation for the
  column split, an upper-case REF or an allele's display, a QUAL formatted from `qual * 100`
  away from a tie (checked against the exact `%.2f` on 3 M values), integers without `fmt`, no
  key set for a record without genotypes, and no deferred-genotype source for a sites-only
  file: 58.1 G to 55.7 G and 84 G to 64 G.

- **BAM records decoded into a record the caller keeps**: `BamStreamReader::read_into` hands out
  the next record as the iterator does, look-ahead and failure placement included (suite
  `bam-empty-block` runs both), decoding over the allocations of the record it is given through
  `BamRecord::decode_into`; only the tags are allocated per record. Reading all of NA12878 chr20
  (17.7M records, one thread) drops from 110.4 G instructions and 7.8-8.3 s CPU to 84.6 G and
  6.9 s, 6.7 MB peak RSS either way; the records hash the same. mimalloc alone gives 86.1 G
  and 7.2-7.3 s at 7.8 MB, and both together 79.3 G. The iterator is unchanged (111.2 G).

- **CRAM reference, windowed and evicting**: `FastaReference` no longer keeps every sequence it
  has read. A reader moving forward reads aligned 1 Mi-base windows through the `.fai`, keeping
  32 Mi bases of them; a reader stepping back (an unsorted file) and a writer get whole
  sequences, of which the least recently used are dropped past 1 Gi bases (`with_budget`),
  never the last one. `ReferenceSource::region_bases` is the new hook, defaulting to a slice of
  `sequence_bases`.

- **SortingCollection**: `htsjdk_bam::sorting_collection::SortingCollection` ports 5.0.0's
  `SortingCollection` for any record type through a `SortingCodec` (`BamRecordCodec` for BAM
  records). Batches of `maxRecordsInRam` are sorted stably, spilled to unlinked temporary runs on
  the next add, and merged with ties broken by run; past 256 runs they are merged into one first,
  which leaves the order unchanged. Oracle-backed by `sorting-collection`. Queryname-sorting the
  first 2M reads of NA12878 chr20 with 500k in RAM gives the same order as Java at 4.5 s CPU
  against 9.1 s, 0.53 GB peak RSS against 1.87 GB and 37 G instructions against 67 G (4 threads).

- **Tabix queries**: `htsjdk_tribble::tabix_reader::TabixReader` ports 5.0.0's `TabixReader`. It
  reads a `.tbi`, builds the C tabix chunk list, finds each line's interval by preset and takes a
  query by tid, region string or name. `htsjdk_vcf::tabix_query::VcfTabixReader` is
  `TabixFeatureReader.query` over a `.vcf.gz`: TabixReader's lines, the codec, then its record
  filter. Oracle-backed by `tabix-query` (88 line queries over a VCF and a BED, refusals
  included, and 8 VCF record queries). On gnomAD chr20 (1000 queries of 10 kb) it answers Java's
  878450 records at 1.45 s CPU against 2.9 s, with 10 MB peak RSS against 1.3 GB
  (`vcf-query-bench`, `tools/benchmark/VcfQueryBench.java`).

- **Indexed BAM queries end to end**: `IndexedBamReader` answers `query` (overlapping or
  contained, several intervals), `queryAlignmentStart` and `queryUnmapped` as `BAMFileReader` of
  5.0.0 does. It seeks with `BgzfReader::seek_virtual` to each merged chunk and reads records
  while the pointer is before the chunk's end, then applies 5.0.0's interval filters. Only the
  chunks' blocks are read, serially or with blocks inflated ahead. Oracle-backed by `bam-query`
  (42 queries over a BAM and BAI that 5.0.0 writes). On NA12878 chr20 (1000 queries of 10 kb) it
  answers Java's 2785134 records at 2.6 s CPU against 3.7 s, 277 MB read against 348 MB, and
  7 MB peak RSS against 1.4 GB (`bam-query-bench`, `tools/benchmark/BamQueryBench.java`).

- **A streaming `.vcf.gz` writer that builds its `.tbi` as it writes**:
  `htsjdk_vcf::gz_writer::VcfGzWriter` is `VariantContextWriterBuilder` of 5.0.0 on a
  block-compressed output. Each record is indexed at the virtual pointer before its line, and
  the index is finalized at the terminator's offset. A dictionary only sizes the index builder,
  but a contig it does not name is refused, as 5.0.0 refuses it with a `NullPointerException`.
  The pointers are stand-ins resolved at `finish`, so blocks still deflate in parallel. Both files
  are 5.0.0's bytes under its default deflater (libdeflate), serial or parallel: oracle-backed by
  `vcf-gz-on-the-fly`. On gnomAD chr20 (5626080 records, re-read from its `.vcf.gz`), the
  `.vcf.gz` and `.tbi` are byte-identical to Java's, at 8.5–8.8 s CPU against 11.7–12.0 s and
  12–18 MB peak RSS against 1.3 GB. The previous pattern, a real `file_pointer` per record,
  took 10.0–10.1 s. `TabixIndex::resolve_pointers` is new.
- **VCF decode and encode do less per record**: QUAL is formatted without Java 17's big-integer
  overflow test below the exponent where it can fire, and without intermediate copies. INFO is
  written from a stable sort of the borrowed attributes rather than a map of copied values, and
  decode moves its strings into the record. On the gnomAD chr20 rewrite above this is 6.6–6.8 s
  CPU and 94 G instructions, against 8.6–9.2 s and 116 G before; the output is unchanged.
  Sample columns are written straight into the line rather than through a `String` per field,
  and the header's ids hash with FxHash's word step rather than SipHash: ten passes encoding
  100k records of the 32-sample 1000 Genomes chr20 cohort drop from 15.1 G instructions to
  12.8 G, the same bytes.

- **Header lookups a caller can keep**: `record_parse::InfoTypes` now owns its ids, and the new
  `encoder::HeaderIds` holds what `VcfEncoder` looks up per record (`VcfEncoder::with_ids`).
  Both can sit beside their header in a caller's struct, so `decode_line` and
  `VcfEncoder::new` need not rebuild them for every line: on gnomAD chr20, decoding and
  re-encoding 100k records takes 0.11 s CPU against 1.0 s (7 MB peak RSS either way).
  `sequence::bases_equal` and `count_mismatches` are `#[inline]` for callers in other crates.

- **CSI indexes for BAM queries**: `htsjdk_bam::csi::CsiIndex` reads a `.csi` as `CSIIndex` of
  5.0.0 does, and `IndexedBamReader::with_csi` queries through it: the minimum offset from the
  bins' `l_offset` rather than a linear index, bins from `min_shift` and depth, and
  `queryUnmapped` from the last bin's `l_offset`. Like 5.0.0, that last makes `queryUnmapped`
  fail on samtools' default CSI, whose pseudo-bin holds 0. `query_alignment_start` now returns a
  `Result`, for the bin arithmetic's refusals. Oracle-backed by `bam-csi-query` (77 queries
  through two CSIs samtools wrote). htsjdk 5.0.0 does not write CSI, so neither does the port.

- **`BgzfReader::seek_virtual`, htsjdk 5.0.0's `BlockCompressedInputStream.seek`**, for any
  `Read + Seek`: a pointer into the held block moves within it, any other reads its block, and an
  offset at a block's end is accepted only before the end of the file or the terminator. Suite
  `bgzf-seek` holds it to 5.0.0 on whole, unterminated, concatenated, cut and empty files. At the
  end of the stream the pointer is now the end's, as `processNextBlock`'s empty block puts it, and
  after a refused block it is that block's, as `readBlock` holds it.
- **`BgzfReader`'s `read` is `BlockCompressedInputStream.read` of 5.0.0**: it copies across
  blocks, stops short at an empty block, and answers 0, the end, where a call starts at the end
  of a block whose next block is empty (`samtools cat`, an EOF marker mid-file). Before, it read
  through. `set_read_through(true)` keeps that for what htsjdk inflates with `GZIPInputStream`, as
  tribble's whole-file `.vcf.gz` read does. `read_fully_ends_early` is the same rule over
  `empty_block_runs`, for a reader holding the file inflated, and `BamReader::with_empty_blocks`
  uses it; a test holds it to the reader call for call.
- **`BamStreamReader` reads as `BAMFileReader` does**: one `BinaryCodec.readBytes` per header and
  record field (a record whole in the block at hand is one copy), a record ahead as
  `BAMFileIterator` reads, so the record before a refusal is not handed out, and
  `BamStreamReader::from_file` seeks to the first record as a file's iterator does. Suite
  `bam-empty-block`'s 28 cases now pass streamed too, on one thread and four. It takes a
  `BufRead`, which `BgzfReader` is.
- **`BgzfReader::with_threads`: blocks inflated ahead on threads of its own**, eight a wake-up,
  at most 16 per thread ahead (2 MiB a thread); every answer, refusal and pointer is the serial
  reader's, at its place. `BgzfReader` is also a `BufRead` over its block, so a `BufReader` in
  front of it is one copy too many.

### Changed

- **`jmath::math::{log, log10, exp, pow, log1p, expm1}` are fdlibm on every target** (decision
  0052, the project owner's): output no longer depends on the CPU and equals arm64 Java 17's
  `Math`, which is `StrictMath` for these six; it may differ from x86-64 Java's intrinsics in the
  last digit. `strict_math::log10` is new (FDLIBM 5.3 `e_log10.c`); the correctly rounded `log`
  (decisions 0006 and 0045) is removed. `tests/data/jmath.aarch64.csv.gz` is the arm64 witness.
- **igzip levels 1 and 2** (GKL's, and GATK's BGZF default at 2) hash with the CPU's CRC-32C
  instruction, load in bounds without a copy, keep their buffers between blocks and loop the hot
  path in place: the same bytes for 9.0 G fewer of 17.4 G instructions on 316 MB of NA12878 chr20
  BAM payload, one thread (0.80 s to 0.56-0.60 s user). The `table-crc32c` feature forces the
  software CRC to check a CPU without the instruction. A stream no longer clears its kept
  buffers, which it writes before it reads, and resets only the hash buckets it reaches: on
  gnomAD chr20 as text (309 MB) that is 8.64-8.74 G instructions to 8.50 G at level 1, the same
  bytes. Against main, which allocated them zeroed per block, it is 18.9 G and 0.84 s CPU.

- **The default BGZF deflater is libdeflate, as in htsjdk 5.0.0**: `Deflater::default()`, and so
  `BgzfWriter::new`/`with_level`, `BamWriter::new`, the BAM header block, gather, reheader and the
  tabix writer, now write libdeflate's bytes. That is what 5.0.0's `DeflaterFactory` returns
  whenever jlibdeflate loads, and these bytes are identical to `BlockCompressedOutputStream`'s at
  levels 0 to 9. They cost about 25% less CPU than the JDK zlib port (chr20, 100 MB, level 5:
  0.42 s against 0.56 s user+sys). Callers that byte-compare against goldens frozen with
  `-Dsamjdk.use_libdeflate=false` must name `Deflater::Jdk`, as this crate's own suites now do.
  Oracle-backed by the new `bgzf-libdeflate` and `bai-libdeflate` suites, the only ones run with
  libdeflate on. The CRAM writer's GZIP blocks were already libdeflate's by default;
  `cram-negotiation-libdeflate` now shows its tag trials choosing as 5.0.0's do with libdeflate
  on, where a one-byte block goes to rANS Nx16 rather than GZIP.
- A `dist` profile (fat LTO, one codegen unit) for shipped binaries: `cargo build --profile dist`.
- **An empty interior SAM field is 5.0.0's again**: reported through the stringency, so only
  `STRICT` refuses the line on that alone. At `LENIENT` and `SILENT` an empty FLAG, POS, MAPQ, PNEXT
  or TLEN is still fatal, an empty QNAME, CIGAR, SEQ or QUAL is kept and an empty tag is dropped.
  Oracle-backed by `sam-empty-field` (16 lines at three stringencies).
- **SAM line errors are 5.0.0's**: an empty field, a reference name the dictionary lacks, an
  invalid read base and a tag `TextTagCodec` cannot decode are reported through the stringency, so
  only `STRICT` refuses the line on that alone. At `LENIENT` and `SILENT` an empty FLAG, POS, MAPQ,
  PNEXT or TLEN is still fatal, an undecodable tag is dropped, and a tag name that is not two
  characters is fatal at every stringency. `B` array elements are range checked against their type
  and a trailing comma is dropped, as in 5.0.0. Oracle-backed by `sam-stringency` (52 lines at three
  stringencies).
- **`BamRecord::sam_text`** (new field, `Option<Box<SamText>>`): the RNAME, RNEXT and CIGAR text a
  SAM line had where the record holds an index or an empty CIGAR, which `write_alignment` writes
  back as 5.0.0 does (`chrX` not in the dictionary, or an empty field, comes back as read rather
  than `*`). `None` for anything a BAM or CRAM holds. A struct literal without `..` needs it added.
- **`ReferenceSource::region_bases_by_index`** (defaulted): the slice fetch a CRAM reader makes,
  given the contig's index. `FastaReference` keeps the last contig by index as 5.0.0's
  `ReferenceSource` does, so one source passed to two readers whose `@SQ` orders differ fails the
  second with 5.0.0's `CRAMException` (reference MD5). Oracle-backed by `cram-shared-reference`.
- **CRAM 3.1 read names past 0x7F are 5.0.0's**: the name tokeniser splits on UTF-16 chars, writes
  a one-char fragment as its low byte and a longer one as US-ASCII, and decodes a char byte
  sign-extended into a buffer of the declared length, so `hé` fails with 5.0.0's
  `BufferOverflowException`, `hā` reads back `h\x01` and `h€` reads back `h\u{FFAC}`. Oracle-backed by
  `cram-name-tokeniser`, byte for byte on both sides.
- **`BamReader::with_empty_blocks`** reads a BAM whose BGZF has empty blocks before its end as
  5.0.0's `SamReader` does: invisible inside a field, the end of the records at a record's length,
  a premature EOF elsewhere. `htsjdk_bgzf::empty_block_runs` finds them. `BamReader::new` is
  unchanged. Oracle-backed by `bam-empty-block` (28 cases).
- **CRAM 3.1 names past 0x7F decode as 5.0.0 in the fast name tokeniser too**: a char token's
  byte sign-extended, a string's bytes as Java's `String`, the names cut or padded to the declared
  length, as the first port now does; the differential test holds the two together again.
- **A streamed BCF no longer zeroes its record buffer per record**, the same `read_to_end`.
- **A streamed BAM no longer zeroes 64 KiB per record**: `BamStreamReader` read each record
  through `take(n).read_to_end`, which on a reader without `read_buf` initialises all of the
  buffer's spare capacity on every call. Streaming NA12878 chr20 (17.7 M records) takes 7.4 s of
  CPU rather than 10.3 s. A block's buffer is inflated into again rather than allocated, and a
  block's gzip magic is checked once the block is read, where `unzipBlock` checks it.
- **`jmath::math::log` and `log10` run their fast phase with FMA on x86-64 hosts that have it**, detected at run time. Without it, every `mul_add` of the double-double products was a call into the C library's `fma`, four or five per logarithm. Same bits, since a `mul_add` is one rounding of the exact `a * b + c` either way; a test holds the two copies together on two million inputs.
- **VCF alleles of up to 15 bases held inline, same records.** An allele's bases no longer take a
  heap buffer of their own unless they are longer than 15, and a record's allele list is sized
  from its ALT once. Reading gnomAD chr20's sites takes 12% fewer cycles and 12% less memory.
- **CRAM bases restored from the reference in one pass per run, same records.** Between read
  features, a run of reference bases that cannot leave the reference or the read is copied in one
  pass, its MD match checked as it goes; a run with a mismatch, or near an end, is left to the
  base-by-base walk. MD's numbers are written in place rather than through a string each. A whole
  read takes 4% fewer cycles on HiFi and 2% on Illumina (12% and 4% fewer instructions).
- **CRAM 3.1 fqzcomp qualities decode 16% faster, same bytes, same refusals.** The 65536
  quality models are one zeroed allocation, built in place when first used, rather than one each
  behind a pointer, and a record's qualities are decoded in a loop of their own, which keeps the
  range coder in registers. 44 rather than 52 Gcycles on the quality blocks of a CRAM written as
  htsjdk 5.0.0 writes it (htsjdk 5.0.0 decodes them at 23 MB/s, main at 32), 9% fewer on blocks
  of 50 records; a whole read of that CRAM 12% fewer cycles. The first port is kept for the
  tests, which hold the two to the same qualities or the same error on cut and damaged blocks.
  The encoder uses the same table and writes the same bytes, 2% faster.
- **CRAM 3.1 read names decode 4 times faster, same names, same refusals**. The
  name tokeniser writes each name straight into its output and keeps only where its tokens end,
  where htsjdk keeps every decoded name as a list of strings; a later name's MATCH, DELTA or DUP
  reads that slice. 3.9 rather than 15.6 Gcycles on the name blocks of a real Illumina CRAM
  (4.1 times htsjdk 5.0.0), 7% fewer cycles for the whole read. The first port is kept for the
  tests, which hold the two to the same names or the same error on cut and damaged blocks.
- **CRAM 3.1 rANS Nx16 decodes 2 to 2.7 times faster, same bytes, same refusals** (decision 0052).
  Each context's lookup is one packed word per slot, a round of states that cannot run out of
  input renormalises without a branch, run-length decoding writes runs whole, and on x86-64 the
  32-state order-1 loop runs on AVX2 when the CPU has it. Damaged tables and the end of a stream
  go through the first port's loops, and a differential test holds the two together.
- **CRAM 3.0 rANS 4x8 decodes about 1.4 times faster, same bytes, same refusals.** A round of
  four states with room for four two-byte refills refills without a branch, and order 1 keeps a
  table only for the contexts a block writes (htsjdk allocates all 256, 1.5 MiB per block). A
  differential test holds the new loops to the first port's, planted initial states included.
- `Tags` takes 48 bytes inline rather than 64: one state byte for the lock and for what its two
  cells hold, and a kept block carries its prefix hash in its own allocation.
- A deferred genotype block frees its parser once parsed, and records on one contig share its name:
  a VCF record costs 831 bytes unparsed rather than 883, and 1719 parsed rather than 1819.
- **BGZF costs about a fifth fewer cycles, same bytes, same refusals** (decision 0049). `Deflater::Jdk`
  and `Deflater::Gkl` deflate through one reused `gkl_deflate::ReusableDeflater` per thread, where
  zlib was stock and GKL's state was rebuilt per block; reading goes through a strict Rust inflater
  that hands anything unusual to zlib. Both of a parallel writer's block buffers are reused, a
  worker is woken per four blocks rather than per block, and a block is one `write` rather than four.
  Level 1 now beats zlib on incompressible data too.
- **BCF writing is htsjdk 5.0.0's again** (Picard 3.5.0 and GATK 4.7.0.0 both run 5.0.0): a missing
  value inside a Float or String INFO list, or an Integer or Float FORMAT list, is skipped and the
  values after it shift (`XF=0.5,.,0.25` is written `0.5,0.25`), and an Integer INFO list holding
  one throws `NullPointerException`. #295 had taken 6.0.0's #1828, which writes it in place, so
  the port's BCF differed from Picard's on those records. Oracle-backed by five new `bcf2` cases.
  Reading is 5.0.0's again too: a MISSING inside a vector is dropped (`XI=11,.,13` reads
  `XI=11,13`) and AD/PL are cut at it (AD `21,.,23` reads `21`), where #295 had kept it in place
  (6.0.0's #1827). The `interior-missing` golden row is compared again.
- **A BAM record holds 15% less**: a tag block the list would write back is kept as read and freed
  when the list is made, and a pass-through writes the block. The new `Tags::find` and `Tags::decoded`
  answer without leaving a list behind, and `Tags::compact` trades a list for its block, which the SAM
  and CRAM readers do. `Tags` is 32 bytes larger inline. Refusals do not move: whatever the walk does
  not vouch for takes the old road, and a differential test holds the two together.
- **SAM and VCF text no longer grow by doubling**: `read_sam`, `write_sam`, `read_vcf` and `write_vcf`
  size their vectors and strings up front.
- **CRAM's arithmetic coder and GZIP blocks**: `ByteModel` is one allocation of four bytes per
  symbol rather than two of four each, and a thread keeps its libdeflate compressor between blocks.
- **The oracle is htsjdk 5.0.0**, with its runtime dependencies pinned by sha256 and libdeflate
  off image-wide, so every suite runs against 5.0.0 (#271).
- **CRAM data series are on htslib's content ids**, 11 to 46, where 4.2.0 numbered them 1 to 32.
- **A tag's compressor is a trial of GZIP against rANS Nx16 order 0**, the strictly smaller
  winning, and every `Z` tag is tab-stopped. `negotiation::trial_choice` replaces
  `best_compressor`, and `Compressor::Rans` is `Compressor::RansNx16`.
- **A CRAM template length is htslib's**, the span of both ends: a pair at 100 and 200 with
  50-base reads is 150, not 101. `record_flags::template_length` is the shared rule.
- `ByteArrayStopCodec::read` returns a `Result`.
- **`gkl-deflate` is 15% faster, same bytes**: 88 to 101 MB/s per core at level 5 on BAM records
  (Apple M-series). The CRC32C hash is the CPU's instruction where it has one (Arm `crc`, x86
  SSE4.2), and `longest_match` makes its rejections as 16-bit compares on a borrowed window, as
  zlib's `UNALIGNED_OK` does.

### Fixed

- **`binomialCoefficient` answers past `n = 61`** through Commons Math's gcd-splitting arm, so
  `binomialCoefficientLog` no longer refuses depths 62 to 66. An overflow past 66 is
  `CombinatoricsError::Overflow`, renamed from `Unmeasured`.
- **`##ALT`, `##META`, `##SAMPLE` and (from VCFv4.3) `##PEDIGREE` lines are structured**, keyed by
  their ID as `AbstractVCFCodec` builds them, where they were kept verbatim under their key alone:
  two `##ALT` lines no longer collapse into one when headers are merged, and each renders `ID`
  first.
- **Merged VCF headers keep 5.0.0's contigs again**: each contig keeps the index it had in its own
  header, and `VcfHeader::sorted_lines` (what the writer writes) keeps one contig per index, as the
  header's `TreeSet` does, so of differing dictionaries only the first header's index range is
  written. #296 had taken 6.0.0's #1878, which renumbers them; the port's sorted view had kept
  every contig, interleaved. Oracle-backed by two new `smart_merge_headers` cases.
- **VCF reads and refuses as 5.0.0 again**: a space in INFO is refused (`does not allow for
  whitespace in the INFO field`), and `as_int` and `as_int_list` throw `NumberFormatException` on
  a `.` substring and `as_double` on any missing value, where #291 had taken 6.0.0's #1825, #1849
  and #1899. The 12 attribute, 1 read and `info-with-space` golden rows are compared again.
- **An unterminated string tag is refused as 5.0.0 refuses it**:
  `SAMFormatException: Null-terminated string tag value is not null terminated.`, where 4.2.0
  ran off the buffer with a bare `BufferUnderflowException`.
- **A SAM record ending in one tab is read, as 5.0.0 reads it**, where the port refused it as an
  empty field. A FASTA whose first lines are `;` comments is refused, as 5.0.0 refuses it
  (`Expected > but saw chr(59)`); #292 had taken 6.0.0's #1922, which skips them.
- **Reading past the end of an external block is `IllegalStateException`** naming the bytes
  asked for and left, and a stop codec whose block ends before its stop byte is a `CRAMException`
  naming it, where 4.2.0 returned what it had.
- **CRAM loses what htsjdk 5.0.0 loses again**: a mapped SEQ `*` read reads back `0M` without NM
  and MD, unsigned `B` arrays are written signed, a `Z` tag char past 0x7F is written `?`, an
  unpaired read's 0x2, 0x8, 0x20 and 0x40 flags, RNEXT and PNEXT and an `RG` naming no `@RG` line
  are dropped, and a CRAM ends at its first EOF container. #298 had taken six 6.0.0 fixes (#1837,
  #1843, #1840, #1887, #1891, #1876). Oracle-backed by the new `cram-data-loss` suite.
- **CRAM refuses what htsjdk 5.0.0 refuses again**: a slice whose QS series is HUFFMAN is refused
  (`Encoding not found: value type=BYTE_ARRAY, encoding id=HUFFMAN`), and a slice of placed reads
  that are all unmapped and start past 1 is refused with 5.0.0's `IllegalArgumentException`
  (`99 > 0`), where #290 had taken 6.0.0's #1854 and #1855. Before #290 the port wrote that
  slice with a negative span, which was 5.0.0's neither.

- **A read past 2^29 on a long reference is refused as 5.0.0 refuses it, not a panic.** Indexing
  it overran the 32770-window linear index. `BamWriter::write` now returns `WriteError::Index`
  (`SAMException: Exception when processing alignment for BAM index <record>`) with the record
  written, indexes nothing more and finishes with an empty index, which is 5.0.0's 0-byte `.bai`;
  `build_bam_index` returns `BuildIndexError::Index` (`Exception creating BAM index for record
  <record>`); the CRAM BAI indexer returns `ArrayIndexOutOfBoundsException: Index 33569 out of
  bounds for length 32770`. `BamIndexer::process` computes the bin itself and returns the refusal,
  so it lost its `index_bin` argument.
- **A read on a reference longer than 2^29 is indexed in its position's bin**, as `BAMIndexer`
  does, where the port indexed it in bin 0, the value the record's own bin field carries.

## [0.4.0] - 2026-10-22

Speed, measured against htsjdk itself. A benchmark now times 44 operations against htsjdk 4.2.0,
each only after both sides wrote the same output, and the rows htsjdk was ahead on were made faster
without moving a byte. picard-rs v0.2.0's speed-ups rest on these.

### Added

- `BgzfWriter` deflates full blocks on every core (rayon) and writes them in order, with the
  serial writer's bytes for every deflater and level: a block's payload depends only on its own
  bytes, the level and the deflater, and the block boundaries do not move. `parallel(false)` turns
  it off (#249, #257).
- `reheader::block_copy_to` and `gather_bam_files_to`: the block copy and the gather from seekable
  inputs to a writer, in constant memory, with the bytes of `block_copy_with` and
  `gather_bam_files_with`, which now run through them. `ReheaderError::Write` is a failed write.
  picard-rs's GatherBamFiles goes from 703 MB to 4 MB on the benchmark BAM (#258).
- `reheader::reheader_bam_to`, the same for a reheader; `reheader_bam_with` copies once instead of
  twice, and block copies move 1 MiB at a time (#269).
- **A benchmark of every operation against htsjdk 4.2.0, outputs first** (#266, #268, #269): BGZF,
  BAM, VCF and 44 more rows across every crate, run in the pinned container on x86-64. `run.sh`
  fails on any output difference before it prints a rate. The README's Throughput section is
  rebuilt from one run. The bench binaries allocate through mimalloc, as picard-rs does, through
  an opt-in `mimalloc` feature on each crate; the libraries do not choose an allocator.

### Changed

- `BgzfWriter::file_pointer` takes `&mut self` and returns `io::Result<u64>`: it writes the blocks
  in flight before answering, so the offset stays exact. `BamWriter` asks only when indexing.
- **Faster, same bytes.** Each change carries a test against the code it replaced. Ratios are
  against htsjdk on one x86-64 run (#269), before and after:
  - `decompress_all` walks the block headers, then inflates the blocks on every core: BGZF inflate
    0.96x to 2.94x (text, level 5), BAM read 0.74x to 2.20x, FASTQ read 0.70x to 3.19x.
  - `OverlapDetector` answers from a per-contig index sorted by start, built lazily, in insertion
    order: 0.04x to 3.97x.
  - `IntervalList::sorted` looks each contig up once and `uniqued` moves rather than clones: sort
    0.58x to 3.94x, uniq 0.63x to 4.16x. `IndexedFasta::query` reads the span in one read (0.33x
    to 0.86x), and `calculate_md_and_nm` writes its counts in place (0.64x to 1.84x).
  - `gkl-deflate` hashes with a slicing-by-4 CRC32C and compares matches eight bytes at a time:
    10% fewer cycles for picard-rs's CleanSam, below Picard's own (#265).
  - A base maps to its nibble through a table, which doubles BAM record encoding (#263). A VCF
    genotype block is read without copying it (#264). The phred error table is built once, which
    was most of the fingerprint tools' CPU (#262).
  - VCF header lines are deduplicated with a set: 4.34 s to 35 ms on a header with 3,400 contig
    lines (#254). BCF2 looks header lines up by ID once per header (#253).
- `noodles-bam` 0.97.0, `noodles-sam` 0.92.0 and `noodles-vcf` 0.95.0, used by the test oracles
  only; `libz-sys` 1.1.30, `libdeflate-sys` 1.26.1 and `sha2` 0.11.1.

### Fixed

- **A BAM record nothing was set on is written from the bytes it was read from**, as htsjdk's
  `BAMRecord` does: the tags keep the file's order and integer types. picard-rs's SortSam on a
  samtools BAM differed from Picard in 643 of 2,994 records before this (#256).
- **`COMPRESSION_LEVEL=0` under GKL stores each block**, as Picard does, instead of panicking (#255).
- **A record whose alleles repeat is refused**, as `VariantContext.makeAlleles` does, with
  htsjdk's message (#267).
- `gkl-deflate` no longer panics on overflow in a debug build when the window slides with the last
  match below it; release builds already wrapped, so no byte changes.

## [0.3.0] - 2026-10-17

Java's number printing, reconstructed from behaviour, closes the last formatting gap. CRAM 3.1,
BCF2 and libdeflate bring the formats and the deflater Picard 3.5.0 writes; the rest are VCF bytes
and a speed bound that gatk-rs's tools reached.

### Added

- `jmath::to_string`: `Double.toString` and `Float.toString` as Java 17 prints them, including
  where they are not the shortest decimal. Reconstructed from the oracle's measured behaviour, not
  from the JDK's GPL-2.0 source (decision 0046).
- **CRAM 3.1, read and written as htsjdk 5.0.0 does** (#252): the rANS Nx16, arithmetic,
  fqzcomp and name-tokeniser codecs, `reader::CramReader` with htsjdk's slice normalisation,
  `writer::write_cram` (NORMAL profile, per-tag GZIP/rANS trial) and the `.bai` of a CRAM.
  Writing a bzip2 block is not ported, so an `SA` or `XA` tag that would need one is refused.
- **`htsjdk_vcf::bcf2`**: htsjdk's BCF2 codec and writer, BCF 2.1 uncompressed, with INFO in
  Java `HashMap` order and the oracle's refusals (#251).
- **`Deflater::Libdeflate`**: libdeflate v1.25, which htsjdk 5.0.0 uses whenever jlibdeflate
  loads, so `USE_JDK_DEFLATER=true` in Picard 3.5.0 is libdeflate's bytes (#248).
- `_with` variants of `write_bam_header_block`, `block_copy`, `reheader_bam`, `gather_bam_files`
  and `TabixIndex::write` that take the level and the deflater; the existing functions keep
  their signatures (#248).

### Fixed

- `FormatUtil` formatting now matches on all 41,678 corpus values (was 99.84%, 66 quarantined),
  the SAM text writer on all 67 records (`Float.MIN_VALUE` is `1.4E-45`), and `%f` / `%e` on all
  127,803 swept doubles (was 99.85%). Nothing formatting-related is licence-blocked any more.
- **A written GQ is capped at 99**, as `VCFEncoder` does through `GQAccessor`. The genotype keeps
  its real GQ, which GATK's `GQ_MEAN` reads; only the text is capped.
- **A file whose sample columns are not sorted has every record decoded**, as
  `AbstractVCFCodec.parseVCFLine` does when `samplesWereAlreadySorted()` is false, so it is written
  back re-encoded rather than copied verbatim. The order is `String.compareTo`'s (#242).
- **A Tribble index's double properties are written as `Double.toString` writes them**: a
  feature-length variance below a thousandth is `3.111081185151864E-4`, not `0.000311...` (#250).

### Changed

- `jmath` `log` and `log10` answer from a table, an exact reduction and a short polynomial whenever
  twice the error bound rounds to one double, and fall back to the double-double series otherwise:
  277 ns per call becomes 11.6, with 200 million inputs checked and none differing (decision 0045).
- `noodles-bam` 0.96.0, `noodles-sam` 0.91.0, `noodles-vcf` 0.94.0 and `noodles-core` 0.21.0, used
  by the test oracles only.

## [0.2.0] - 2026-10-01

Fixes found by gatk-rs's covering arrays, which run whole tools against the reference and so reach
corners of the library its own suites did not. Each one is a byte the reference writes and this
port did not.

### The claim

- **86 conformance suites, all oracle-backed**, unchanged in number: the fixes below are each
  pinned by a unit test or a frozen refusal rather than a new suite.

### Added

- `jmath::strict_log::log`: `StrictMath.log`, transcribed from FDLIBM 5.3's `e_log.c` in the C
  function's operation order. It is not `Math.log`, which is correctly rounded: the two differ on
  186 of the corpus's 44,996 points, and the test asserts both that this port matches the
  `StrictMath` column on all of them and that the two columns differ somewhere. gatk-rs needs it
  for `Random.nextGaussian`, which `QualByDepth` uses to jitter every QD above 35 (decision 0044).

### Fixed

- **GKL levels 1 and 2 reach ISA-L as themselves.** Decision 0031 had sent both to ISA-L level 1,
  read off four fixtures that happen to compress identically at both levels. A 15 KB VCF header
  written at GATKConfig's level 2 does not: `IntelDeflater` gives 5303 bytes, which is ISA-L level
  2, where level 1 gives 5321. Decision 0043 records the correction.
- **A sample held twice in one record answers with its later genotype**, as htsjdk's
  `sampleNameToOffset` does. CombineGVCFs produces that shape when a block left open on one contig
  is merged with the same sample's block on the next.
- **A QUAL of zero is written as `0`, not `-0`.** `getPhredScaledQual` adds `0.0` to the product,
  which turns `-0.0` into `0.0`; the port returned the negative zero and the encoder wrote it.
- **A FASTA reference closed with no sequence in it is refused** with htsjdk's
  `IllegalStateException`, after the three files are written, as `FastaReferenceWriter.close()`
  does. The port answered three empty files and success.

### Changed

- `noodles-bam` 0.95.0, `noodles-sam` 0.90.0 and `noodles-vcf` 0.93.0, used by the test oracles
  only.

## [0.1.0] - 2026-09-06

The first version worth naming: every format the consumers reach is ported, and every claim about
those bytes is re-derived by CI in a pinned container on a real x86-64 runner.

### The claim

- **86 conformance suites, all oracle-backed.** No committed golden is unchecked: CI regenerates
  each one on every push and compares it against the reference build, in the digest-pinned
  `linux/amd64` container on JDK 17.
- Formats reproduced byte for byte: BGZF, the BAM record codec and file writer, SAM text, the BAI
  and Tribble and Tabix indexes, interval lists, VCF headers, records and whole files, the CRAM
  container model with its codecs and CRAI, and Picard's metrics file layout and number formatting.
- Where a value cannot be matched exactly it is quarantined and reported with its measured
  divergence rate, and the output is called **bio-identical** rather than bit-identical. The two
  cases are `Math.exp` (decisions 0005, 0014, 0025) and the last 112 of 41,678 metrics doubles,
  which are licence-blocked (decisions 0013 and 0040).

### Added

- `htsjdk_vcf::genotypes_context::GenotypesContext`: htsjdk's `LazyGenotypesContext`, so a record
  nobody looked at is written from the file's own text, FORMAT column included. A *read* is what
  drops that text, which is the part a port gets wrong by assuming only a mutation matters.
- `htsjdk_bam::fasta_index`: the `.fai` parser and the indexed FASTA reader, whose query arithmetic
  is `getSubsequenceAt`'s: a seek computed from the index rather than a scan for newlines.
- `record-bench` and `vcf-bench` beside `bgzf-bench`: the I/O floor's three paths, each printing
  the digest of what it encoded so a speed change that moves a byte says so in the run.

### Changed

- The BGZF reader and writer keep one buffer and one zlib state per stream rather than per block,
  which is what htsjdk does. Inflate went from 933 MB/s to 3527 MB/s locally, and 1.4x to 3.2x
  against htsjdk on a real x86-64 runner.
- The BAM record codec stopped cloning the tags and the cigar of every record for the sake of a
  branch almost nothing takes. Decode 680 → 1185 MB/s, encode 175 → 262 MB/s, same bytes.
- The VCF line splitter borrows instead of building a `Vec<char>` and a `String` per column, and
  the genotype parser no longer takes the site columns it reads only when refusing. Reading went
  from 95k to 330k records/s.
- `gatk-engine` reads `.bai` and FASTA through this repository rather than through `noodles`, which
  leaves `noodles`, `rayon` and `crossbeam` out of its dependency tree entirely (decision 0041).

### Fixed

- A record read from one file and written under another file's header copied its genotype columns
  verbatim, putting one sample's genotype in another sample's column. The lazy text is now only an
  answer under the sample order it was written in.

### Known limitations

- The reference version is htsjdk 4.2.0 and stays there until the tool ports are done: all three
  repositories name one set of pins (decision 0042).
- Levels 1 and 2 of GKL's deflater need a linked ISA-L, and refuse rather than substituting zlib's
  bytes when the build cannot reach it (decision 0034).
