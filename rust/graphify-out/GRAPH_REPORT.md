# Graph Report - wt-graphify-htsjdk-rs  (2026-12-02)

## Corpus Check
- 487 files · ~583,075 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 142 file(s) not represented in the graph (top: .gz 88, .bgzf 35, .sam 9)
- WARNING: 142 of 632 files seen (22%) have no supported extractor and are missing from this graph entirely. It may look complete while representing only part of the codebase.

## Summary
- 8259 nodes · 18595 edges · 408 communities (301 shown, 107 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 1085 edges (avg confidence: 0.84)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `65b303cb`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- read.rs
- VariantContext
- Genotype
- htsjdk-cram/src/writer.rs
- Bcf2Error
- CramHuffmanDump
- format.rs
- BamOpsBench.java
- gamma.rs
- Value
- CramRestoreBasesDump.java
- ExternalError
- tag.rs
- Allele
- record_flags.rs
- Bcf2Type
- htsjdk-bam/src/writer.rs
- htsjdk-cram/src/reader.rs
- with
- reheader.rs
- fasta_index.rs
- VcfHeader
- genotype_type_conformance.rs
- EncodingId
- fastq.rs
- HeaderLineError
- interval.rs
- external_codec_conformance.rs
- bases.rs
- htsjdk-bam/src/index.rs
- Tag
- tag_encoding_map.rs
- CramSubstitutionMatrixDump
- name_tokeniser.rs
- htsjdk-bam/src/header.rs
- Encoding
- preservation_map.rs
- read_features.rs
- Comparison
- FastaWriterError
- liftover.rs
- standard_header_lines.rs
- record_parse.rs
- Cigar
- sequence.rs
- inflate.rs
- strict_pow.rs
- alignment_blocks
- Trees
- record.rs
- EncodingMap
- bam-ops-bench.rs
- text_parse.rs
- htsjdk.variant.variantcontext.VariantContext
- fqzcomp.rs
- genotype_likelihoods_conformance.rs
- CodecError
- log.rs
- vfp.rs
- variant.rs
- 0031-gkl-levels-one-and-two-are-isal-level-one.md
- TagReadError
- rans.rs
- index_write.rs
- write_vcf
- SmartMergeDump.java
- CramCompressionHeaderDump
- query_conformance.rs
- cram-bench.rs
- deflate.rs
- ContentType
- codecs.rs
- slice_blocks_conformance.rs
- SubstitutionMatrix
- README.md
- sam_file.rs
- fast_math_log.rs
- MersenneTwister
- commons_bzip2.rs
- Changelog
- igzip.rs
- ConstantMemoryDownsampler
- overlap.rs
- htsjdk-metrics/src/file.rs
- histogram.rs
- beta.rs
- brent.rs
- allele.rs
- GenotypeType
- GolombError
- vcf-ops-bench.rs
- validation.rs
- compare.py
- htsjdk-bgzf/tests/read_conformance.rs
- BamRecord
- htsjdk-bam/src/reader.rs
- BitOutputStream
- bed.rs
- tabix.rs
- htsjdk-vcf/src/header.rs
- htsjdk-vcf/tests/read_conformance.rs
- fast_math_exp.rs
- tests/percentile.rs
- 0016-the-vcf-header-comparator-is-not-a-total-order.md
- htsjdk.samtools.cram.structure.CRAMCompressionRecord
- index_write_conformance.rs
- alignment_blocks
- list
- rans_order1_conformance.rs
- bam_tag_read_conformance.rs
- HuffmanError
- rans_order1.rs
- updates
- steps
- duplicate_scoring.rs
- text.rs
- BgzfWriter<W>
- comparator.rs
- src/saddle_point.rs
- 0001. Deflate backend must be zlib, never miniz_oxide
- 5. The sequence
- conformance.rs
- Deflater
- bin.rs
- filter_conformance.rs
- Histogram
- src/encoder.rs
- trees.rs
- fasta.rs
- 0048. Genotypes are parsed on first access
- BamOpsBench
- bcf2_conformance.rs
- rans_conformance.rs
- quality_util.rs
- decompress_all
- range.rs
- huffman_conformance.rs
- EncodeError
- encoding_map_conformance.rs
- 0004. The emulated linux/amd64 container is a valid oracle; the plan's AVX assumption was wrong
- name
- SliceWriteStreams
- query_name.rs
- rans_nx16.rs
- record_parse_conformance.rs
- build_index.rs
- query.rs
- bai.rs
- NxError
- order0
- htsjdk-tribble/src/index.rs
- strict_expm1.rs
- CramDataLossDump
- coordinate.rs
- restore_bases_conformance.rs
- indexed_writer.rs
- .main
- HeaderLine
- read_feature_conformance.rs
- TabixFormat
- compression_header_conformance.rs
- strict_exp.rs
- poisson.rs
- htsjdk.samtools.SAMFileHeader
- .create_hufftables_icf
- validation.rs
- TrialCompressor
- cram31_round_trip.rs
- .push
- genotype_parse_conformance.rs
- run_fuzz.py
- CramBitStreamDump
- binomial_inverse.rs
- comment_density.py
- Z
- VcfFileDump
- Stream<'a>
- sam_files.rs
- bai_conformance.rs
- BitError
- ReadFeature
- htsjdk-rs
- htsjdk-cram/src/file.rs
- record-bench.rs
- igzip_canary.rs
- iterator_filter.rs
- bam_conformance.rs
- comments_only.py
- slice_header_conformance.rs
- text_transformer.rs
- strict_log.rs
- to_string.rs
- CramBench
- CramTagEncodingMapDump
- VcfReadDump
- live_bytes.rs
- BitBuf
- strict_log1p.rs
- against_gkl.rs
- textual_index.rs
- ReadGroup
- termination_conformance.rs
- FuzzDriver
- interval_list.rs
- combinatorics.rs
- oracle
- substitution_matrix_conformance.rs
- bit_stream_conformance.rs
- record_cigar_conformance.rs
- CramEncodingFactoryDump.java
- Flavour
- sbi.rs
- sam_text_conformance.rs
- record_write_conformance.rs
- histogram_conformance.rs
- IndexError
- CramNegotiationDump
- continued_fraction.rs
- CramCraiDump
- .finalize
- digest
- measure.rs
- GklProbe
- FastaError
- generate_ci.py
- manifest.json
- VcfRecordDump
- create_read_features
- bam_file_conformance.rs
- State
- digest
- igzip_isal.rs
- record_conformance.rs
- golomb_conformance.rs
- record_read_conformance.rs
- IntervalTree
- DecodeError
- Encoding
- Compressor
- Commenting standard
- binomial.rs
- IndexedFastaDump.java
- jobs
- with
- QueryDump
- FastaReferenceWriterDump
- CodecBench
- IntervalListCodecDump.java
- Row
- CramRansOrder1Dump
- util
- AlleleError
- VcfIndexOnTheFlyDump
- Write
- CramSliceBlocksDump
- [0.1.0] - 2026-09-06
- interval_conformance.rs
- main.rs
- 0039. Two surfaces: what is byte-identical to htsjdk, and what is deliberately more
- Integrating noodles, one pull request per format
- core_codec_conformance.rs
- CompressionMethod
- CramRansDump
- SamFileDump
- CramEncodingMapDump
- The bug fixes of htsjdk 5.0.1, 5.0.2 and 6.0.0, triaged
- ResortProbe
- container_conformance.rs
- SamTextDump
- fastmath_exp.rs
- gamma_erf_normal.rs
- GammaErfNormalDump
- MetricsBench.java
- GatherDump
- VcfLazyGenotypesDump
- include
- index_conformance.rs
- .flush_block
- TribbleIndexDump
- VcfCanDecodeDump
- 0026. The formatting tie rule was never licence-blocked
- The htsjdk classes a ported call site reaches
- BedCodecDump
- oracle.c
- CramReadFeatureDump
- CramSliceHeaderDump
- IntervalListDump
- SetMateInfoDump
- iso8601_date.rs
- GenotypeLikelihoodsDump
- VcfAttributeTypeDump
- BamCodecDump
- AtomicU8
- 0030. GKL's default BAM bytes depend on SSE4.2, and now there is a port that says so
- [0.4.0] - 2026-10-22
- lazy_genotypes_conformance.rs
- VcfHeaderParseDump
- TribbleIndexWriteDump
- NormalDistribution
- 0005. Java has three incompatible math libraries, and the port must track which one each call site used
- 0007. `Math.pow` is deferred: its intrinsic depends on an approximate hardware instruction
- 0027. `pow` has a bound now, and it is the same one as `exp`
- 0028. GKL is igzip below level 7 and zlib above it, and none of it is licence-blocked
- file_conformance.rs
- jmath
- BaiDump
- ReheaderDump
- BuildIndexDump
- CramVarintDump
- TextualIndexDump
- JavaFormatSweep
- VcfRecordParseDump
- run_suite.py
- .write
- 0002. Sort ties must be stable and run-indexed; no heap pin is required
- 0006. `log` and `log10` are correctly rounded, so round rather than port the intrinsic
- 0010. The BAI index is where a divergence is least likely to be noticed
- 0011. Metrics number formatting depends on the JVM's locale, and nothing pins it
- 0012. NaN sign bits are chosen by the FPU, so the port is not bit-identical to itself across architectures
- 0013. The last formatting divergences are blocked by a licence, not by difficulty
- 0017. The JVM's `%f` rounds a short decimal, not the value
- 0020. The interval tree need not be byte-exact, because the overlap set's order does not escape
- 0032. The sign of a NaN is not a measurement, and 160 of the 577 were only that
- B
- 0041: A patch sent upstream is not a dependency removed
- 0045. A correctly rounded `log` may be computed any way that is certain
- 0046. Java 17's number printing, reconstructed from its behaviour
- 0015. htsjdk's SAM writer emits records its own reader rejects
- DuplicateScoringDump.java
- ToStringSweep
- QualitySumError
- ContigOrderProbe
- pow-portability
- Z2
- sys
- gather_conformance.rs
- steps
- 0051. `log1p` and `expm1` are `StrictMath`'s, so FDLIBM is exact for `Math` too
- 0014. `Math.exp` is withdrawn: it was a transcription of GPL2-only source
- 0023. commons-math3 may be transcribed; the JDK may not
- 0024. `FastMath` has two sources for its tables, and they produce different numbers
- 0029. Only levels 1 and 2 are igzip; 3 to 9 are Intel's zlib fork
- 0033. The whole of GKL cuts at SSE4.2, and nowhere else
- HistogramDump
- BamFileDump
- MakeFixtures
- CramBlockDump
- CramContainerDump
- Java math conformance
- BinomialInverseDump
- LiftOver
- build_index_conformance.rs
- HistogramError
- VcfHeader
- 0022. The format corpus was never checked against the oracle
- 0021. The coordinate comparator is a total order, so byte-identity needs a stable in-memory sort
- 0025. FDLIBM is portable, and it is the *worse* stand-in for `Math.exp`
- 0047. The reference moves to htsjdk 5.0.0
- ci
- oracle-probes
- ci.yml
- QualityUtilDump
- Differential fuzzing
- GKL probe
- steps
- BGZF conformance harness
- SamFilesDump
- zlib conformance harness
- ConstantMemoryDownsamplingIterator conformance harness
- DuplicateScoringStrategy conformance harness
- htsjdk.samtools.filter conformance harness
- QualityUtil conformance harness
- QueryInterval and Chunk conformance harness
- SamFiles.findIndex conformance harness
- SBIIndexWriter conformance harness
- TabixIndexCreator conformance harness
- TextualBAMIndexWriter conformance harness
- benchmark/run.sh
- igzip-oracle/README.md
- oracle/run.sh
- htsjdk-diff
- r2
- metrics-bench.rs
- FormatDump.java
- reheader_conformance.rs

## God Nodes (most connected - your core abstractions)
1. `BamRecord` - 149 edges
2. `VariantContext` - 106 edges
3. `SamHeader` - 94 edges
4. `Bcf2Error` - 86 edges
5. `HeaderLine` - 75 edges
6. `Tag` - 70 edges
7. `VcfHeader` - 69 edges
8. `Genotype` - 67 edges
9. `Cigar` - 65 edges
10. `TagValue` - 61 edges

## Surprising Connections (you probably didn't know these)
- `PR 6. BAM and SAM: extend the noodles cross-check` --references--> `B`  [INFERRED]
  docs/noodles-integration-plan.md → tools/bgzf-conformance/B.java
- `Consequence` --references--> `Z`  [INFERRED]
  docs/decisions/0008-the-bam-record-has-four-places-a-correct-encoder-diverges.md → tools/zlib-conformance/Z.java
- `What moved, and why` --references--> `Z`  [INFERRED]
  docs/decisions/0047-the-reference-moves-to-htsjdk-5.0.0.md → tools/zlib-conformance/Z.java
- `Changed` --references--> `Z`  [INFERRED]
  CHANGELOG.md → tools/zlib-conformance/Z.java
- `Fixed` --references--> `B`  [INFERRED]
  CHANGELOG.md → tools/bgzf-conformance/B.java

## Import Cycles
- 1-file cycle: `crates/htsjdk-bam/src/iso8601_date.rs -> crates/htsjdk-bam/src/iso8601_date.rs`
- 2-file cycle: `crates/htsjdk-vcf/src/encoder.rs -> crates/htsjdk-vcf/src/vcf_file.rs -> crates/htsjdk-vcf/src/encoder.rs`
- 2-file cycle: `crates/htsjdk-vcf/src/genotypes_context.rs -> crates/htsjdk-vcf/src/reader.rs -> crates/htsjdk-vcf/src/genotypes_context.rs`
- 2-file cycle: `crates/htsjdk-vcf/src/reader.rs -> crates/htsjdk-vcf/src/record_parse.rs -> crates/htsjdk-vcf/src/reader.rs`
- 2-file cycle: `crates/htsjdk-vcf/src/genotypes_context.rs -> crates/htsjdk-vcf/src/variant.rs -> crates/htsjdk-vcf/src/genotypes_context.rs`
- 2-file cycle: `crates/htsjdk-bgzf/src/lib.rs -> crates/htsjdk-bgzf/src/read.rs -> crates/htsjdk-bgzf/src/lib.rs`
- 2-file cycle: `crates/htsjdk-bgzf/src/lib.rs -> crates/htsjdk-bgzf/src/write.rs -> crates/htsjdk-bgzf/src/lib.rs`
- 2-file cycle: `crates/htsjdk-bgzf/src/lib.rs -> crates/htsjdk-bgzf/src/termination.rs -> crates/htsjdk-bgzf/src/lib.rs`
- 3-file cycle: `crates/htsjdk-vcf/src/genotype_parse.rs -> crates/htsjdk-vcf/src/record_parse.rs -> crates/htsjdk-vcf/src/reader.rs -> crates/htsjdk-vcf/src/genotype_parse.rs`
- 3-file cycle: `crates/htsjdk-vcf/src/genotypes_context.rs -> crates/htsjdk-vcf/src/reader.rs -> crates/htsjdk-vcf/src/variant.rs -> crates/htsjdk-vcf/src/genotypes_context.rs`
- 3-file cycle: `crates/htsjdk-bgzf/src/inflate.rs -> crates/htsjdk-bgzf/src/write.rs -> crates/htsjdk-bgzf/src/read.rs -> crates/htsjdk-bgzf/src/inflate.rs`
- 3-file cycle: `crates/htsjdk-bgzf/src/lib.rs -> crates/htsjdk-bgzf/src/write.rs -> crates/htsjdk-bgzf/src/read.rs -> crates/htsjdk-bgzf/src/lib.rs`
- 3-file cycle: `crates/htsjdk-bgzf/src/lib.rs -> crates/htsjdk-bgzf/src/termination.rs -> crates/htsjdk-bgzf/src/write.rs -> crates/htsjdk-bgzf/src/lib.rs`
- 4-file cycle: `crates/htsjdk-vcf/src/genotype_parse.rs -> crates/htsjdk-vcf/src/variant.rs -> crates/htsjdk-vcf/src/genotypes_context.rs -> crates/htsjdk-vcf/src/reader.rs -> crates/htsjdk-vcf/src/genotype_parse.rs`
- 4-file cycle: `crates/htsjdk-vcf/src/genotypes_context.rs -> crates/htsjdk-vcf/src/reader.rs -> crates/htsjdk-vcf/src/record_parse.rs -> crates/htsjdk-vcf/src/variant.rs -> crates/htsjdk-vcf/src/genotypes_context.rs`
- 4-file cycle: `crates/htsjdk-bgzf/src/inflate.rs -> crates/htsjdk-bgzf/src/write.rs -> crates/htsjdk-bgzf/src/lib.rs -> crates/htsjdk-bgzf/src/read.rs -> crates/htsjdk-bgzf/src/inflate.rs`
- 4-file cycle: `crates/htsjdk-bgzf/src/lib.rs -> crates/htsjdk-bgzf/src/termination.rs -> crates/htsjdk-bgzf/src/write.rs -> crates/htsjdk-bgzf/src/read.rs -> crates/htsjdk-bgzf/src/lib.rs`
- 5-file cycle: `crates/htsjdk-vcf/src/genotype_parse.rs -> crates/htsjdk-vcf/src/record_parse.rs -> crates/htsjdk-vcf/src/variant.rs -> crates/htsjdk-vcf/src/genotypes_context.rs -> crates/htsjdk-vcf/src/reader.rs -> crates/htsjdk-vcf/src/genotype_parse.rs`

## Communities (408 total, 107 thin omitted)

### Community 0 - "read.rs"
Cohesion: 0.08
Nodes (32): BGZF_ID1, BGZF_ID2, BGZF_LEN, COMPRESSED_BUFFER_SIZE, DEFAULT_COMPRESSION_LEVEL, DEFAULT_UNCOMPRESSED_BLOCK_SIZE, GZIP_CM_DEFLATE, GZIP_FLG (+24 more)

### Community 1 - "VariantContext"
Cohesion: 0.06
Nodes (45): LazyHeader, Accessor, Ad, Dp, Gq, Pl, basic_kind(), bcf2_codec_filters() (+37 more)

### Community 2 - "Genotype"
Cohesion: 0.06
Nodes (35): DeferredBcfGenotypes, LazyData, DeferredVcfGenotypes, a_built_context_is_never_lazy(), a_clone_carries_the_state_it_was_cloned_in(), a_collected_context_is_never_lazy(), a_deferred_context_answers_its_size_without_parsing(), &'a GenotypesContext (+27 more)

### Community 3 - "htsjdk-cram/src/writer.rs"
Cohesion: 0.05
Nodes (52): CramError, File, Other, Record, bai_entries(), BASES_PER_SLICE, block_bytes(), build_tag_dictionary() (+44 more)

### Community 4 - "Bcf2Error"
Cohesion: 0.09
Nodes (30): Bcf2File, Bcf2ReadFailure, BcfGenotypeSource, Codec, decode_gt(), Decoder, Decoder<'a>, dictionary_offset_of() (+22 more)

### Community 6 - "CramHuffmanDump"
Cohesion: 0.06
Nodes (7): CramCoreCodecDump, Result, CramExternalCodecDump, CramGolombDump, Result, CramHuffmanDump, Result

### Community 7 - "format.rs"
Cohesion: 0.15
Nodes (22): a_real_tie_goes_down_because_the_mode_is_half_down(), an_apparent_tie_is_settled_by_the_true_value(), booleans_are_y_and_n(), compare_to_exact(), DECIMAL_DIGITS_TO_PRINT, exact_decimal(), format_bool(), format_double() (+14 more)

### Community 9 - "gamma.rs"
Cohesion: 0.04
Nodes (61): C_LIMIT, continued_fraction(), digamma(), digamma_terminating(), erf(), erfc(), GAMMA, gamma() (+53 more)

### Community 10 - "Value"
Cohesion: 0.08
Nodes (47): a_scalar_accessor_on_a_list_is_a_cast_failure_and_not_a_parse_failure(), a_scalar_read_as_a_list_is_a_list_of_one(), as_boolean(), as_boolean_is_true_only_for_the_word(), as_double(), as_double_list(), as_double_refuses_every_spelling_of_missing(), as_int() (+39 more)

### Community 11 - "CramRestoreBasesDump.java"
Cohesion: 0.07
Nodes (4): CigarClipDump, CramRecordCigarDump, CramRestoreBasesDump, CRAMReferenceSource

### Community 12 - "ExternalError"
Cohesion: 0.06
Nodes (23): ByteArrayLenCodec, ByteArrayStopCodec, ByteCursor, ByteCursor<'a>, BytesCodec, External, Stop, ExternalByteArrayCodec (+15 more)

### Community 13 - "tag.rs"
Cohesion: 0.07
Nodes (59): a_block_comes_back_sorted_by_the_packed_short(), a_high_char_tag_is_sign_extended_in_memory_only(), a_repeated_tag_leaves_one_entry_and_the_last_value(), a_string_tag_is_a_byte_per_utf16_unit_ascii_or_not(), a_tag_round_trips_through_its_packed_form(), a_value_of_three_hundred_takes_the_signed_short(), a_z_string_is_one_byte_per_utf16_unit(), an_unsigned_array_keeps_signed_elements() (+51 more)

### Community 14 - "Allele"
Cohesion: 0.06
Nodes (44): Allele, ALLELE_COUNT_KEY, ALLELE_FREQUENCY_KEY, ALLELE_NUMBER_KEY, calculate_chromosome_counts(), called_chr_count(), called_chr_count_for(), ChromosomeCounts (+36 more)

### Community 15 - "record_flags.rs"
Cohesion: 0.06
Nodes (32): CF_DETACHED, CF_HAS_MATE_DOWNSTREAM, CF_QS_PRESERVED_AS_ARRAY, CF_UNKNOWN_BASES, compute_insert_size(), FIRST_OF_PAIR, Flags, MATE_REVERSE_STRAND (+24 more)

### Community 16 - "Bcf2Type"
Cohesion: 0.06
Nodes (23): Bcf2Encoder, float_to_int_bits(), a_negative_size_is_the_overflow_nibble(), Bcf2Type, Char, Float, Int16, Int32 (+15 more)

### Community 17 - "htsjdk-bam/src/writer.rs"
Cohesion: 0.11
Nodes (25): SamHeader, a_read_past_the_bin_span_is_refused_by_the_index_not_a_panic(), an_empty_file_still_ends_with_the_terminator_block(), an_over_long_reference_forces_the_bin_to_zero(), BamWriter, BamWriter<W>, header(), long_reference_read() (+17 more)

### Community 18 - "htsjdk-cram/src/reader.rs"
Cohesion: 0.06
Nodes (36): Ahead, Decoded, Refused, compute_insert_size(), Cram, IllegalArgument, CramReader<'a>, decode_container() (+28 more)

### Community 19 - "with"
Cohesion: 0.05
Nodes (55): if, name, runs-on, steps, concurrency, cancel-in-progress, group, name (+47 more)

### Community 20 - "reheader.rs"
Cohesion: 0.10
Nodes (34): a_single_input_round_trips(), an_input_with_no_records_contributes_nothing_but_its_header(), build_bam(), gather_bam_files(), gather_bam_files_to(), gather_bam_files_with(), gathering_concatenates_records_under_the_first_header(), HEADER (+26 more)

### Community 21 - "fasta_index.rs"
Cohesion: 0.07
Nodes (31): a_positional_file_answers_every_query_as_a_cursor_does(), a_positional_file_seeks_as_a_file_does(), a_query_across_lines_steps_over_the_terminator(), a_query_inside_one_line_reads_once(), an_empty_query_is_legal_and_a_reversed_one_is_not(), FastaIndex, FastaIndexEntry, FastaIndexError (+23 more)

### Community 22 - "VcfHeader"
Cohesion: 0.09
Nodes (41): Compound, count_for(), decode_attributes(), decode_one(), decode_value(), FieldIndex, fully_decode(), fully_decode_indexed() (+33 more)

### Community 23 - "genotype_type_conformance.rs"
Cohesion: 0.20
Nodes (18): allele(), alt1(), alt2(), build(), every_genotype_gets_the_reference_type_and_predicates(), every_sample_order_matches_collections_sort(), every_site_gets_the_reference_monomorphism(), filtered() (+10 more)

### Community 24 - "EncodingId"
Cohesion: 0.06
Nodes (42): EncodingId, Beta, ByteArrayLen, ByteArrayStop, External, Gamma, Golomb, GolombRice (+34 more)

### Community 25 - "fastq.rs"
Cohesion: 0.08
Nodes (39): a_blank_line_is_significant_by_default(), a_header_without_the_at_sign_is_rejected(), a_paired_record_gets_its_pair_suffix(), a_truncated_record_is_too_short(), a_two_record_file_parses_into_two_records(), an_unpaired_record_encodes_without_a_pair_suffix(), as_fastq_record(), as_sam_record() (+31 more)

### Community 26 - "HeaderLineError"
Cohesion: 0.07
Nodes (44): alt_meta_and_sample_lines_are_keyed_by_id_and_render_id_first(), compound(), contig(), filter(), HeaderLineError, IllegalArgument, InvalidHeader, NullPointer (+36 more)

### Community 28 - "interval.rs"
Cohesion: 0.10
Nodes (27): a_body_round_trips(), a_contig_outside_the_dictionary_sorts_first(), a_merged_interval_keeps_the_first_name(), a_missing_name_is_written_as_a_dot_and_read_back_as_missing(), abutting_intervals_are_merged(), break_bands_keeps_an_interval_within_one_band(), break_bands_splits_straddling_intervals_and_names_the_pieces(), break_intervals_at_band_multiples() (+19 more)

### Community 29 - "external_codec_conformance.rs"
Cohesion: 0.25
Nodes (14): a_length_and_its_bytes_land_where_the_reference_put_them(), arrays(), blocks(), bytes_codec(), corpus(), hex(), length_codec(), number() (+6 more)

### Community 30 - "bases.rs"
Cohesion: 0.20
Nodes (18): an_even_read_packs_two_bases_per_byte(), an_odd_read_leaves_the_last_nibble_zero(), an_unknown_base_is_refused(), BadBase, base_to_nibble(), BYTE_TO_BASES, bytes_to_compressed_bases(), compressed_bases_to_bytes() (+10 more)

### Community 31 - "htsjdk-bam/src/index.rs"
Cohesion: 0.11
Nodes (36): a_placed_unmapped_read_is_indexed_but_counted_as_unaligned(), a_read_at_offset_zero_is_not_an_empty_window(), a_reference_with_no_reads_generates_nothing(), adjacency_is_block_address_plus_one_not_the_next_real_block(), BaiParseError, NotABai, Truncated, BAM_INDEX_MAGIC (+28 more)

### Community 32 - "Tag"
Cohesion: 0.10
Nodes (20): a_block_kept_unread_is_the_block_read_eagerly(), a_change_to_a_block_read_lazily_is_a_change_to_what_is_written(), a_kept_block_answers_only_to_its_own_hash_until_something_changes(), canonical_tag_count(), canonical_value_width(), canonicalized(), contains_and_with_str_answer_as_get_does(), find_in() (+12 more)

### Community 33 - "tag_encoding_map.rs"
Cohesion: 0.09
Nodes (25): EncodingDescriptor, int_to_name_type_3(), int_to_name_type_4(), name_type_to_int(), one_name_at_two_types_is_two_keys_in_type_order(), overlap_message(), overlaps_data_series_content_id(), push_itf8() (+17 more)

### Community 34 - "CramSubstitutionMatrixDump"
Cohesion: 0.08
Nodes (4): CramSubstitutionMatrixDump, FastMathTablesDump, JMathDump, PercentileDump

### Community 35 - "name_tokeniser.rs"
Cohesion: 0.06
Nodes (35): compress(), distribute(), DUP_PREVIOUS_STREAM_FLAG_MASK, EncodeToken, is_all_digits(), is_all_digits_leading_zero(), is_alphanumeric(), NAME_SEPARATOR (+27 more)

### Community 36 - "htsjdk-bam/src/header.rs"
Cohesion: 0.09
Nodes (16): a_comment_is_not_prefixed_twice(), Attributes, attributes_are_not_sorted(), COMMENT_PREFIX, CURRENT_VERSION, every_line_ends_with_a_newline_including_the_last(), HEADER_LINE_START, overwriting_an_attribute_keeps_its_original_position() (+8 more)

### Community 37 - "Encoding"
Cohesion: 0.05
Nodes (55): main(), outcome(), unhex(), a_file_definition_round_trips(), EOF_ALIGNMENT_START, ID_LENGTH, itf8(), ltf8() (+47 more)

### Community 38 - "preservation_map.rs"
Cohesion: 0.09
Nodes (32): a_boolean_is_one_rather_than_non_zero(), an_unknown_key_carries_the_two_characters_it_did_not_recognise(), AP, BASES_SIZE, dictionary_to_bytes(), parse_dictionary(), PreservationMap, PreservationMapError (+24 more)

### Community 39 - "read_features.rs"
Cohesion: 0.08
Nodes (41): a_clip_keeps_its_side(), a_list_of_substitutions_rebuilds_as_one_match(), a_mismatch_splits_on_the_alphabet(), a_perfect_match_produces_no_features(), a_record_with_no_features_is_the_reference(), a_reference_only_operator_winds_the_read_cursor_back(), APERIODIC, bam_read_base() (+33 more)

### Community 40 - "Comparison"
Cohesion: 0.09
Nodes (31): a_varying_timestamp_is_excused_and_reported(), byte_identical_is_not_downgraded_when_rules_exist(), canonicalization_does_not_hide_a_real_difference(), canonicalize(), compare_with_rules(), GATK_REPORT, no_rules_means_raw_comparison(), PICARD_METRICS (+23 more)

### Community 41 - "FastaWriterError"
Cohesion: 0.09
Nodes (30): check_description(), check_name(), DEFAULT_BASES_PER_LINE, FastaOutputs, FastaReferenceWriter, FastaWriterError, BasesPerLineNotPositive, BlankInName (+22 more)

### Community 42 - "liftover.rs"
Cohesion: 0.12
Nodes (26): a_chain_without_a_terminal_block_is_an_error(), a_header_with_the_wrong_field_count_is_an_error(), a_negative_to_strand_flips_the_coordinates(), a_two_block_chain_gaps_the_dropped_bases(), a_whole_interval_inside_one_block_lifts_by_the_block_offset(), an_interval_outside_every_block_does_not_lift(), below_the_min_match_threshold_does_not_lift(), Chain (+18 more)

### Community 43 - "standard_header_lines.rs"
Cohesion: 0.22
Nodes (17): a_different_count_kind_is_a_repair(), a_wrong_description_alone_is_kept(), a_wrong_type_replaces_the_whole_line_including_the_description(), an_id_with_no_standard_is_none(), an_id_with_no_standard_is_untouched(), count_kind(), dp_differs_between_the_two_tables(), dp_is_in_both_tables_with_different_descriptions() (+9 more)

### Community 44 - "record_parse.rs"
Cohesion: 0.07
Nodes (45): Cursor, decode_ints(), GenotypeContext, malformed(), one_allele(), parse_genotype_alleles(), parse_genotype_filters(), parse_genotypes() (+37 more)

### Community 45 - "Cigar"
Cohesion: 0.06
Nodes (38): ALL, binary_encoding_round_trips(), Cigar, CigarElement, clip_end_of_read(), lengths_ignore_the_operators_that_do_not_consume(), m(), merge_clipping_cigar_element() (+30 more)

### Community 46 - "sequence.rs"
Cohesion: 0.11
Nodes (28): a_byte_past_the_table_is_equal_to_nothing(), A_MASK, a_windowed_reverse_complement_touches_only_the_window(), an_ambiguity_code_does_not_match_its_members(), an_empty_slice_is_a_no_op(), BASES, BASES_ARRAY_LENGTH, bases_equal() (+20 more)

### Community 47 - "inflate.rs"
Cohesion: 0.09
Nodes (26): Bits, build(), CODE_ORDER, copy_match(), deflate_stream(), DIST_BASE, DIST_EXTRA, DIST_ROOT (+18 more)

### Community 48 - "strict_pow.rs"
Cohesion: 0.06
Nodes (39): a_subnormal_base_is_scaled_rather_than_flushed(), BP, clear_low(), CP, CP_H, CP_L, DP_H, DP_L (+31 more)

### Community 49 - "alignment_blocks"
Cohesion: 0.26
Nodes (15): a_deletion_splits_the_read_into_two_blocks(), a_simple_match_is_one_block(), adjacent_match_operators_are_not_merged(), alignment_blocks(), AlignmentBlock, an_insertion_advances_only_the_read(), an_unmapped_cigar_has_no_blocks(), cigar() (+7 more)

### Community 50 - "Trees"
Cohesion: 0.15
Nodes (10): Kind, BitLength, Distance, Literal, Node, Trees, Which, BitLength (+2 more)

### Community 51 - "record.rs"
Cohesion: 0.15
Nodes (27): a_canonical_block_is_not_kept(), a_long_cigar_moves_into_the_cg_tag_behind_a_sentinel(), a_short_record_length_is_refused(), absent_qualities_become_all_ff(), an_over_long_read_name_is_refused_not_truncated(), an_unplaced_read_gets_bin_zero(), an_untouched_record_is_written_from_the_bytes_it_was_read_from(), block_size_describes_the_bytes_actually_written() (+19 more)

### Community 52 - "EncodingMap"
Cohesion: 0.09
Nodes (18): a_null_encoding_is_not_counted_and_not_written(), an_encoding_id_byte_of_255_is_index_minus_one(), DATA_SERIES, DataSeries, DataSeriesType, Byte, ByteArray, Int (+10 more)

### Community 53 - "bam-ops-bench.rs"
Cohesion: 0.15
Nodes (22): ALLOCATOR, Bench, block_copy(), fasta(), fastq(), genome(), indexes(), intervals() (+14 more)

### Community 54 - "text_parse.rs"
Cohesion: 0.11
Nodes (36): a_cigar_without_a_length_is_refused(), a_line_round_trips_through_the_writer(), a_malformed_field_is_fatal_even_when_lenient(), a_mapped_read_without_a_reference_name_is_refused(), a_plain_line_parses_to_its_fields(), a_record_htsjdk_writes_but_strictly_rejects_is_readable_leniently(), absent_sequence_and_qualities_are_empty_not_stars(), an_empty_array_is_accepted() (+28 more)

### Community 55 - "htsjdk.variant.variantcontext.VariantContext"
Cohesion: 0.08
Nodes (6): Op, VcfOpsBench, ChromosomeCountsDump, GenotypeTypeDump, VariantComparatorDump, VcfGenotypeParseDump

### Community 56 - "fqzcomp.rs"
Cohesion: 0.09
Nodes (31): BAM_FREVERSE, build_parameters(), compress(), CTX_SIZE, DEDUP_FLAG_MASK, DO_REVERSE_FLAG_MASK, DSQR, DTAB_FLAG_MASK (+23 more)

### Community 57 - "genotype_likelihoods_conformance.rs"
Cohesion: 0.10
Nodes (26): gl_field_to_pls(), gls_to_pls(), java_math_max(), java_math_min(), java_split_on_comma(), LikelihoodError, EmptyString, NumberFormat (+18 more)

### Community 58 - "CodecError"
Cohesion: 0.11
Nodes (21): BitInputStream, beta_code_length(), beta_refuses_what_does_not_fit(), beta_writes_a_fixed_width(), BetaIntegerCodec, CodecError, BetaAboveLimit, BetaNotPositive (+13 more)

### Community 59 - "log.rs"
Cohesion: 0.18
Nodes (30): add(), add_f64(), div(), DoubleDouble, .ZERO, mul(), mul_f64(), multiplication_beats_plain_f64() (+22 more)

### Community 60 - "vfp.rs"
Cohesion: 0.18
Nodes (18): ADDRESS_MASK, adjacency(), are_in_same_or_adjacent_blocks(), as_string(), as_string_format(), block_address(), block_offset(), make_file_pointer() (+10 more)

### Community 61 - "variant.rs"
Cohesion: 0.12
Nodes (26): a_large_double_is_padded_not_expanded(), a_value_below_the_precision_rounds_to_zero_or_one_ulp_of_it(), format_fixed(), format_scientific(), negative_zero_keeps_its_sign(), non_finite(), one_in_last_place(), round_half_up() (+18 more)

### Community 62 - "0031-gkl-levels-one-and-two-are-isal-level-one.md"
Cohesion: 0.08
Nodes (23): 0031. GKL's levels 1 and 2 are ISA-L level 1, and the buffer size is part of the answer, The answer, The gap, The near miss worth recording, What is still open, 0034. igzip's reference C does not produce igzip's bytes, and that changes what porting it means, The assumption worth checking first, What is not decided here (+15 more)

### Community 63 - "TagReadError"
Cohesion: 0.21
Nodes (18): Cursor, Cursor<'a>, decode_canonical(), from_hex_digit(), hex_string_to_bytes(), read_array(), read_single_value(), TagReadError (+10 more)

### Community 64 - "rans.rs"
Cohesion: 0.10
Nodes (30): a_length_that_disagrees_with_the_stream_is_refused(), a_run_of_two_writes_a_run_length_of_zero(), a_uniform_input_never_moves_its_states(), an_empty_input_produces_no_bytes_at_all(), build_symbols_order0(), calc_frequencies_order0(), compress(), compress_order0() (+22 more)

### Community 65 - "index_write.rs"
Cohesion: 0.14
Nodes (10): a_small_variance_is_written_in_scientific_notation(), BuiltIndex, IntervalTree, Linear, ChosenIndex, IntervalTree, Linear, DynamicIndexCreator (+2 more)

### Community 66 - "write_vcf"
Cohesion: 0.11
Nodes (28): a_file_is_the_header_then_one_line_per_record(), a_header_only_file_has_no_data_lines(), header(), record(), the_file_ends_with_a_newline(), the_first_record_follows_the_header_directly(), the_version_line_is_the_writers_not_the_headers(), VERSION_LINE (+20 more)

### Community 67 - "SmartMergeDump.java"
Cohesion: 0.12
Nodes (3): SmartMergeDump, Build, VcfHeaderLineDump

### Community 69 - "query_conformance.rs"
Cohesion: 0.09
Nodes (20): FilteringIteratorState, ContinueIteration, MatchesFilter, StopIteration, IntervalComparison, After, Before, Contained (+12 more)

### Community 70 - "cram-bench.rs"
Cohesion: 0.12
Nodes (15): ALLOCATOR, Bench, BLOCK, codec(), codecs(), CONTIG_LENGTH, corpus(), cram() (+7 more)

### Community 71 - "deflate.rs"
Cohesion: 0.08
Nodes (29): common_prefix_is_the_byte_loop(), common_prefix_raw(), Config, CONFIGURATION_TABLE, CRC32C, crc32c_u32(), crc32c_u32_arm(), crc32c_u32_is_the_bitwise_crc() (+21 more)

### Community 72 - "ContentType"
Cohesion: 0.07
Nodes (28): a_block_header_is_two_bytes_then_three_itf8s(), BlockHeader, blocks_of_container(), ContentType, CompressionHeader, Core, External, FileHeader (+20 more)

### Community 73 - "codecs.rs"
Cohesion: 0.11
Nodes (28): constant_symbol(), read_byte(), read_byte_array(), read_int(), read_long(), ReadError, Core, External (+20 more)

### Community 74 - "slice_blocks_conformance.rs"
Cohesion: 0.12
Nodes (21): SliceBlockBytes, DecodedSlice, content_type_name(), from_blocks(), read_blocks(), SliceBlocksError, DuplicateContentId, NoCoreBlock (+13 more)

### Community 75 - "SubstitutionMatrix"
Cohesion: 0.10
Nodes (19): a_frequency_difference_of_two_to_the_thirty_two_compares_equal(), BASES, BASES_SIZE, CODES_PER_BASE, compare(), flat(), java_char(), java_sort() (+11 more)

### Community 76 - "README.md"
Cohesion: 0.13
Nodes (8): 0009. The SAM header's byte order is decided by a Java collection choice, Consequence, Finding, Verification, Why this is worth its own record, 0044. StrictMath.log is FDLIBM, and it is not Math.log, The answer, Why a second log

### Community 77 - "sam_file.rs"
Cohesion: 0.11
Nodes (27): write_bam_header_block_has_no_terminator(), a_file_round_trips(), a_header_only_file_has_no_records(), a_records_reference_name_comes_from_the_header(), an_at_prefixed_line_after_the_records_is_a_record(), read_sam(), read_sam_with(), sample() (+19 more)

### Community 78 - "fast_math_log.rs"
Cohesion: 0.11
Nodes (22): F_1_2, F_1_3, HEX_40000000, LN_2_A, LN_2_B, LN_HI_PREC_COEF, LN_QUICK_COEF, log() (+14 more)

### Community 79 - "MersenneTwister"
Cohesion: 0.10
Nodes (16): M, MAGIC, MAGIC_FACTOR, MersenneTwister, N, next_permutation(), permute(), shuffle() (+8 more)

### Community 80 - "commons_bzip2.rs"
Cohesion: 0.06
Nodes (35): BASE_BLOCK_SIZE, BLOCK_SIZE_100K, CLEARMASK, compress(), corpus(), Crc, DEPTH_THRESH, down_heap() (+27 more)

### Community 81 - "Changelog"
Cohesion: 0.18
Nodes (10): [0.2.0] - 2026-10-01, [0.3.0] - 2026-10-17, Added, Added, Changed, Changed, Changelog, Fixed (+2 more)

### Community 82 - "igzip.rs"
Cohesion: 0.07
Nodes (26): CODE_LENGTH_ORDER, deflate(), deflate_for_stream_at(), DIST_EXTRA_BITS, DIST_MASK, HEAP_TREE_SIZE, ICF_BUF_BYTES, LARGE_MATCH_MIN (+18 more)

### Community 83 - "ConstantMemoryDownsampler"
Cohesion: 0.11
Nodes (13): a_proportion_of_one_keeps_everything(), a_proportion_of_zero_keeps_only_the_smallest_possible_hash(), both_ends_of_a_template_share_a_fate(), ConstantMemoryDownsampler, max_hash_value(), the_seed_changes_which_records_survive(), the_statistics_count_what_the_iterator_saw(), C1 (+5 more)

### Community 84 - "overlap.rs"
Cohesion: 0.17
Nodes (18): a_different_contig_never_overlaps(), a_negative_buffer_grows_the_query(), a_positive_buffer_shrinks_the_stored_interval(), a_query_that_buffers_to_nothing_returns_empty(), an_interval_that_buffers_to_nothing_is_not_stored(), coincident_intervals_both_overlap(), Contig, Contig<T> (+10 more)

### Community 85 - "htsjdk-metrics/src/file.rs"
Cohesion: 0.14
Nodes (18): a_file_without_a_histogram_ends_with_two_blank_lines(), a_header_is_two_lines_the_class_then_the_value(), a_histogram_writes_its_key_class_and_labels(), a_missing_bin_contributes_zero(), an_empty_histogram_prints_nothing_at_all(), columns_come_out_in_the_order_given(), HISTO_HEADER, Histogram (+10 more)

### Community 86 - "histogram.rs"
Cohesion: 0.14
Nodes (22): a_nan_key_stops_the_trim_immediately(), a_negative_count_makes_a_percentile_an_error_not_a_wrong_number(), a_percentile_returns_a_bin_id_never_an_interpolation(), a_single_observation_is_its_own_median(), a_tied_mode_goes_to_the_lowest_key(), bins_come_out_in_key_order_whatever_the_insertion_order(), both_halves_can_land_in_one_bin(), count_is_the_total_of_the_values_not_the_number_of_bins() (+14 more)

### Community 87 - "beta.rs"
Cohesion: 0.14
Nodes (27): a_non_positive_argument_is_not_a_number_rather_than_a_refusal(), BetaError, ContinuedFraction, Gamma, OutOfRange, TooSmall, DEFAULT_EPSILON, DELTA (+19 more)

### Community 88 - "brent.rs"
Cohesion: 0.12
Nodes (25): BrentError, AbsoluteToleranceNotPositive, IntervalNotIncreasing, RelativeToleranceTooSmall, StartOutOfRange, TooManyEvaluations, equals_within_one_ulp(), format_number() (+17 more)

### Community 89 - "allele.rs"
Cohesion: 0.11
Nodes (17): a_no_call_has_no_bases(), a_single_angle_bracket_is_not_symbolic_and_is_rejected(), acceptable_bases(), BREAKEND_EXTENDING_LEFT, BREAKEND_EXTENDING_RIGHT, NO_CALL_STRING, SINGLE_BREAKEND_INDICATOR, SPAN_DEL_STRING (+9 more)

### Community 90 - "GenotypeType"
Cohesion: 0.15
Nodes (9): determine_type(), Genotype, GenotypeType, Het, HomRef, HomVar, Mixed, NoCall (+1 more)

### Community 91 - "GolombError"
Cohesion: 0.12
Nodes (12): ceiling(), GolombError, Bits, MTooSmall, MultiValueRead, NotImplemented, GolombIntegerCodec, GolombLongCodec (+4 more)

### Community 92 - "vcf-ops-bench.rs"
Cohesion: 0.05
Nodes (54): ALLOCATOR, corpus_text(), main(), read(), ALLOCATOR, bed(), Bench, dictionary() (+46 more)

### Community 93 - "validation.rs"
Cohesion: 0.12
Nodes (16): ACCEPTABLE_VERSIONS, BIN_GENOMIC_SPAN, ERROR, FIRST_OF_PAIR, MATE_REVERSE, MATE_UNMAPPED, PLATFORM_VALUES, PROPER_PAIR (+8 more)

### Community 94 - "compare.py"
Cohesion: 0.10
Nodes (15): _canonicalise_nan_fields(), canonicalize(), compare_case(), load_manifest(), main(), _open(), parse_keyed(), parse_lines() (+7 more)

### Community 95 - "htsjdk-bgzf/tests/read_conformance.rs"
Cohesion: 0.29
Nodes (15): block_addresses_advance_and_are_representable_as_virtual_pointers(), CASES, crc_checking_is_opt_in_and_effective(), decodes_files_written_by_htsjdk(), empty_stream_yields_no_bytes(), lcg(), our_encoding_matches_the_htsjdk_fixture_byte_for_byte(), payload() (+7 more)

### Community 96 - "BamRecord"
Cohesion: 0.09
Nodes (35): a_missing_tag_matches_nothing(), a_read_name_file_takes_the_first_field_of_a_line(), aligned_filter_keeps_what_it_says_it_keeps(), AlignedFilter, is_unmapped(), READ_UNMAPPED, ReadNameFilter, record() (+27 more)

### Community 97 - "htsjdk-bam/src/reader.rs"
Cohesion: 0.14
Nodes (22): a_read_group_date_is_rewritten_in_utc(), a_truncated_header_is_refused(), a_written_file_reads_back_identically(), an_empty_file_yields_no_records(), an_unknown_header_line_is_dropped_not_fatal(), BamHeader, BamReader, BamReader<'a> (+14 more)

### Community 98 - "BitOutputStream"
Cohesion: 0.15
Nodes (14): a_flush_pads_with_zeros_that_read_back_as_data(), a_multi_byte_write_leaves_the_low_bits_for_last(), a_one_bit_value_is_the_high_bit_of_the_byte(), a_value_too_wide_for_its_width_is_masked(), a_write_straddles_the_buffered_byte(), a_zero_bit_write_against_a_partial_buffer_is_an_index_out_of_a_table_of_eight(), an_empty_stream_is_empty(), BitOutputStream (+6 more)

### Community 99 - "bed.rs"
Cohesion: 0.06
Nodes (53): BedError, ArrayIndex, ColorRange, NullNumber, NumberFormat, BedFeature, can_decode(), COLOR_SYMBOLS (+45 more)

### Community 100 - "tabix.rs"
Cohesion: 0.11
Nodes (14): FeatureRef, GENERIC_FLAGS, MAGIC, PendingFeature, SAM_FLAGS, TabixError, EmptyChunk, FeaturesOutOfOrder (+6 more)

### Community 101 - "htsjdk-vcf/src/header.rs"
Cohesion: 0.12
Nodes (19): a_prefix_id_sorts_before_a_longer_one(), a_quote_inside_a_value_is_backslash_escaped(), a_supplied_fileformat_line_is_not_written_again(), a_value_with_a_comma_or_a_space_is_quoted_whatever_its_key(), cardinalities_render_as_their_letters(), Fixed, escape_quotes(), FIELD_SEPARATOR (+11 more)

### Community 102 - "htsjdk-vcf/tests/read_conformance.rs"
Cohesion: 0.14
Nodes (24): reject_vcf_v43_headers(), COLUMNS_SAMPLES, COLUMNS_SITES, corpus(), escape(), every_file_reads_as_the_reference_reads_it(), golden_rows(), header_cases() (+16 more)

### Community 103 - "fast_math_exp.rs"
Cohesion: 0.15
Nodes (25): exp(), EXP_FRAC_TABLE_LEN, exp_int(), EXP_INT_TABLE_LEN, EXP_INT_TABLE_MAX_INDEX, exp_with_extra(), FACT, HEX_40000000 (+17 more)

### Community 104 - "tests/percentile.rs"
Cohesion: 0.13
Nodes (20): an_even_count_interpolates_and_an_odd_one_does_not(), EstimationType, Legacy, R1, evaluate(), java_sort(), median(), median_of_ints() (+12 more)

### Community 105 - "0016-the-vcf-header-comparator-is-not-a-total-order.md"
Cohesion: 0.07
Nodes (23): 0016. The VCF header comparator is not a total order, And the VCF rule is not consistent, Decision, Note on how this was found, Two header formats, opposite rules, Why this is not merely academic, 0018. Four ordering rules in one library, none of them written down, Decision (+15 more)

### Community 106 - "htsjdk.samtools.cram.structure.CRAMCompressionRecord"
Cohesion: 0.16
Nodes (3): CramRecordFlagsDump, CramRecordReadDump, CramRecordWriteDump

### Community 108 - "index_write_conformance.rs"
Cohesion: 0.13
Nodes (17): BalanceApproach, ForSeekTime, ForSize, base64_decode(), build(), Built, CASES, corpus() (+9 more)

### Community 109 - "alignment_blocks"
Cohesion: 0.23
Nodes (14): a_cigar_with_no_indels_counts_zero(), a_deletion_steps_the_reference(), bisulfite_conversions_are_not_mismatches_on_their_own_strand(), calculate_sam_nm_tag(), cigar(), count_deleted_bases(), count_inserted_bases(), count_mismatches() (+6 more)

### Community 110 - "list"
Cohesion: 0.09
Nodes (4): CramFileReadDump, MersenneTwisterDump, RgChecksumDump, ValidatorDump

### Community 111 - "rans_order1_conformance.rs"
Cohesion: 0.21
Nodes (21): write_frequencies_order1(), a_zero_frequency_byte_reads_as_four_thousand_and_ninety_six(), corpus(), every_context_total_includes_the_three_extra_counts(), every_input_compresses_to_the_bytes_the_reference_produced(), every_stream_decodes_back_to_its_input(), hex(), input() (+13 more)

### Community 112 - "bam_tag_read_conformance.rs"
Cohesion: 0.14
Nodes (24): TagValue, ByteArray, Float, Int, IntArray, ShortArray, a_block_comes_back_in_the_order_the_reference_gives_it(), a_repeated_tag_leaves_one_entry_and_the_last_value() (+16 more)

### Community 113 - "HuffmanError"
Cohesion: 0.12
Nodes (14): canonical_code_words(), CanonicalHuffman, CanonicalHuffman<S>, HuffmanBitCode, HuffmanError, BitLengthOutOfRange, Bits, CodeIndexOutOfBounds (+6 more)

### Community 114 - "rans_order1.rs"
Cohesion: 0.17
Nodes (15): a_zero_frequency_byte_reads_as_the_whole_table(), advance_step(), build_symbols_order1(), calc_frequencies_order1(), compress_order1(), empty_table(), every_shape_round_trips(), read_stats_order1() (+7 more)

### Community 115 - "updates"
Cohesion: 0.08
Nodes (24): exclude-patterns, patterns, update-types, patterns, patterns, cargo, deflate-backend, github-actions (+16 more)

### Community 116 - "steps"
Cohesion: 0.08
Nodes (24): GH_TOKEN, NEW, PR_URL, PREVIOUS, UPDATE_TYPE, jobs, queue, name (+16 more)

### Community 117 - "duplicate_scoring.rs"
Cohesion: 0.09
Nodes (32): a_tie_is_broken_by_the_canonical_name_and_keeps_its_magnitude(), a_vendor_failure_is_discounted_by_half_the_range(), both_ends_of_a_template_get_the_same_random_score(), canonical_record_name(), compare(), compute_duplicate_score(), java_string_compare(), MATE_UNMAPPED (+24 more)

### Community 118 - "text.rs"
Cohesion: 0.16
Nodes (28): a_mate_on_another_reference_is_named_in_full(), absent_bases_and_qualities_are_stars(), an_integer_outside_the_spec_range_is_refused(), arrays_keep_their_element_type_letter(), encode_tag(), every_integer_tag_type_collapses_to_i(), FIELD_SEPARATOR, floats_are_rendered_the_java_way() (+20 more)

### Community 119 - "BgzfWriter<W>"
Cohesion: 0.20
Nodes (7): a_block_is_one_write_and_gathered_blocks_are_never_forgotten(), BgzfWriter<W>, gkl_level_zero_stores_each_block_whole(), gkl_levels_one_and_two_answer_everywhere(), into_inner_without_terminator_omits_the_eof_block_but_keeps_the_data(), the_gkl_deflater_frames_gkl_bytes_and_changes_nothing_else(), the_libdeflate_deflater_round_trips_at_every_level()

### Community 120 - "comparator.rs"
Cohesion: 0.12
Nodes (23): an_unknown_contig_is_refused_rather_than_ordered(), ComparatorError, DuplicateInHeaderLines, DuplicateInList, NoContigs, NoHeaderLines, SharedIndex, compatibility_needs_the_same_index_not_just_the_same_name() (+15 more)

### Community 121 - "src/saddle_point.rs"
Cohesion: 0.13
Nodes (17): a_point_outside_the_support_is_minus_infinity(), deviance_part(), EXACT_STIRLING_ERROR_AT_FIFTEEN, EXACT_STIRLING_ERRORS, half_log_2_pi(), hypergeometric_domain(), hypergeometric_log_probability(), log_binomial_probability() (+9 more)

### Community 122 - "0001. Deflate backend must be zlib, never miniz_oxide"
Cohesion: 0.06
Nodes (28): 0001. Deflate backend must be zlib, never miniz_oxide, Confirmed in the pinned container, Context, Decision, Experiment, Follow-up 1 (done): zlib is pinned, not inherited, Follow-up 2 (done locally): corpus broadened to 70 vectors, Follow-up 3 (done): the confirmation is re-derived, not remembered (+20 more)

### Community 123 - "5. The sequence"
Cohesion: 0.20
Nodes (10): 5. The sequence, PR 1. VCF: measure noodles' reader against the `vcf-read` golden, PR 2. VCF 4.3 and 4.4 output, on the extension surface, PR 3. CRAM: the file definition and the container header, PR 4. CRAM: the compression header and the encodings, PR 5. CRAM 3.1, on the extension surface, PR 6. BAM and SAM: extend the noodles cross-check, PR 7. BGZF: the one place a dependency is already the right answer (+2 more)

### Community 124 - "conformance.rs"
Cohesion: 0.33
Nodes (14): agreement(), agreement_against(), bits(), corpus(), corpus_is_present_and_substantial(), ported_functions_are_bit_identical_to_the_jvm(), same(), strict_exp_is_strictmath() (+6 more)

### Community 125 - "Deflater"
Cohesion: 0.20
Nodes (6): Deflater, Hash, Crc32c, Multiplicative, insert_at(), Match

### Community 126 - "bin.rs"
Cohesion: 0.15
Nodes (21): a_read_ending_exactly_on_a_boundary_stays_in_the_lower_bin(), a_short_read_lands_on_the_deepest_level(), an_undeterminable_end_is_treated_as_one_base(), BIN_GENOMIC_SPAN, bin_summary_string(), bin_to_level(), BinError, PositionTooHigh (+13 more)

### Community 127 - "filter_conformance.rs"
Cohesion: 0.21
Nodes (4): every_decision_matches_the_reference(), filter_for(), READ_UNMAPPED, record()

### Community 129 - "src/encoder.rs"
Cohesion: 0.10
Nodes (23): a_genotype_quality_past_ninety_nine_is_written_as_ninety_nine(), a_parsed_filter_line_is_a_declaration(), a_record_carrying_a_declared_filter_writes_back_out(), build_allele_indices(), EncodeError, AlleleNotInVariant, Genotypes, MissingFromHeader (+15 more)

### Community 130 - "trees.rs"
Cohesion: 0.09
Nodes (22): bit_reverse(), BL_CODES, BL_ORDER, D_CODES, DYN_TREES, END_BLOCK, EXTRA_BLBITS, EXTRA_DBITS (+14 more)

### Community 131 - "fasta.rs"
Cohesion: 0.25
Nodes (11): a_leading_semicolon_comment_is_a_format_error(), a_sequence_may_be_empty(), an_empty_name_is_rejected(), bases_before_any_header_are_a_format_error(), blank_lines_are_skipped(), lines_are_concatenated_and_indices_follow_file_order(), parse(), read_fasta() (+3 more)

### Community 132 - "0048. Genotypes are parsed on first access"
Cohesion: 0.12
Nodes (15): 0048. Genotypes are parsed on first access, Measured before building, Not chosen: validate at the read, build on access, The design, The fallible accessor, Three states for `GenotypesContext`, What gatk-rs would change, What happens to `Deref` (+7 more)

### Community 134 - "bcf2_conformance.rs"
Cohesion: 0.28
Nodes (11): bcf2_matches_the_oracle(), bcf_skips_a_missing_value_on_write_and_on_read(), deferred_bcf_reads_refuse_what_eager_reads_refuse(), from_bcf(), golden(), Outcome, Bytes, Refused (+3 more)

### Community 135 - "rans_conformance.rs"
Cohesion: 0.25
Nodes (16): an_order_one_request_below_four_bytes_writes_order_zero(), corpus(), every_encoding_symbol_matches_field_for_field(), every_input_compresses_to_the_bytes_the_reference_produced(), every_stream_decodes_back_to_its_input(), hex(), input(), repeat() (+8 more)

### Community 136 - "quality_util.rs"
Cohesion: 0.14
Nodes (15): a_no_call_costs_a_whole_error(), a_score_outside_the_table_is_not_extrapolated(), a_zero_probability_wraps_rather_than_saturating(), ERROR_PROBABILITY_BY_PHRED_SCORE, error_probability_from_phred_score(), error_probability_table(), phred_score_from_error_probability(), phred_score_from_obs_and_errors() (+7 more)

### Community 137 - "decompress_all"
Cohesion: 0.08
Nodes (28): main(), BLOCK_FOOTER_LENGTH, BLOCK_HEADER_LENGTH, a_damaged_block_answers_as_zlib_alone_did(), BgzfError, BlockSizeDisagreement, CrcMismatch, IncorrectHeaderSize (+20 more)

### Community 138 - "range.rs"
Cohesion: 0.11
Nodes (22): CAT_FLAG_MASK, decode_plain(), decode_rle(), decode_stripe(), encode_rle(), every_flag_combination_round_trips(), EXT_FLAG_MASK, MAX_FREQ (+14 more)

### Community 139 - "huffman_conformance.rs"
Cohesion: 0.18
Nodes (15): a_foreign_stream_comes_out_where_the_reference_put_it(), a_round_trip_lands_the_bytes_the_reference_landed(), Alphabet, Byte, alphabet(), Integer, code_words(), corpus() (+7 more)

### Community 140 - "EncodeError"
Cohesion: 0.20
Nodes (9): EncodeError, BadBase, Bin, CigarTooLongToDisplace, QualityLengthMismatch, ReadNameTooLong, Tag, make_sentinel_cigar() (+1 more)

### Community 141 - "encoding_map_conformance.rs"
Cohesion: 0.32
Nodes (12): an_unknown_series_is_a_cram_error_and_an_unknown_encoding_is_an_array_index(), corpus(), every_data_series_has_the_ordinal_type_and_content_id_the_reference_gives_it(), every_encoding_id_is_the_one_the_reference_numbers_it(), every_entry_carries_the_encoding_and_parameters_the_reference_recorded(), every_map_round_trips_to_the_bytes_the_reference_wrote(), hex(), rows() (+4 more)

### Community 142 - "0004. The emulated linux/amd64 container is a valid oracle; the plan's AVX assumption was wrong"
Cohesion: 0.12
Nodes (14): 0004. The emulated linux/amd64 container is a valid oracle; the plan's AVX assumption was wrong, A trap worth recording, Decision, Limits of this result, What is actually true, What the plan assumed, How it was measured, OracleProbe (+6 more)

### Community 143 - "name"
Cohesion: 0.18
Nodes (19): steps, steps, RESULTS, name, runs-on, steps, steps, name (+11 more)

### Community 144 - "SliceWriteStreams"
Cohesion: 0.17
Nodes (20): write_byte(), write_byte_array(), write_int(), SliceWriteStreams, CramRecord, operator_and_position(), RecordWriteError, NoEncoding (+12 more)

### Community 145 - "query_name.rs"
Cohesion: 0.07
Nodes (40): a_paired_read_sorts_before_an_unpaired_one_of_the_same_name(), compare(), compare_read_names(), FIRST_OF_PAIR, first_of_pair_sorts_before_second_of_pair(), forward_sorts_before_reverse(), has(), hit_index() (+32 more)

### Community 146 - "rans_nx16.rs"
Cohesion: 0.13
Nodes (25): compress(), encode_pack(), stripe_sizes(), stripe_transpose(), build_symbols(), CAT_FLAG_MASK, compress(), compress_order0() (+17 more)

### Community 147 - "record_parse_conformance.rs"
Cohesion: 0.26
Nodes (11): CASES, corpus(), every_record_decodes_as_the_reference_decodes_it(), header(), HEADER, java_double(), java_value(), render() (+3 more)

### Community 148 - "build_index.rs"
Cohesion: 0.21
Nodes (17): a_non_bam_input_is_rejected(), a_read_on_an_over_long_reference_is_binned_by_its_position(), a_read_past_the_bin_span_is_refused_not_a_panic(), bam_with(), build_bam_index(), BuildIndexError, Bgzf, Decode (+9 more)

### Community 149 - "query.rs"
Cohesion: 0.13
Nodes (28): Chunk, a_start_past_the_linear_index_answers_zero(), abutting_intervals_are_merged_not_kept(), an_empty_region_answers_none_rather_than_an_empty_list(), an_inverted_interval_overlaps_itself(), an_open_ended_interval_sorts_after_a_closed_one(), an_open_ended_query_takes_every_bin_of_the_reference(), chunks_are_adjacent() (+20 more)

### Community 150 - "bai.rs"
Cohesion: 0.17
Nodes (11): a_slice_past_the_linear_index_is_refused_not_a_panic(), BaiEntry, Chunk, compare_unsigned(), CramBaiIndexer, linear_offset(), max_bin_for_length(), MAX_BINS (+3 more)

### Community 151 - "NxError"
Cohesion: 0.32
Nodes (7): decode_name(), Stream, TokenStreams, uncompress(), NxError, Cram, Truncated

### Community 152 - "order0"
Cohesion: 0.26
Nodes (14): decode_rle(), decode_rle_meta(), decode_stripe(), fill_table(), Input<'a>, normalise_shift(), order0(), order1() (+6 more)

### Community 153 - "htsjdk-tribble/src/index.rs"
Cohesion: 0.14
Nodes (20): a_query_past_the_last_bin_is_empty_and_an_unknown_contig_is_refused(), a_zero_sized_merge_is_empty_too(), Block, chr(), ChrIndex, CONSOLIDATION_GAP, interval(), IntervalChrIndex (+12 more)

### Community 154 - "strict_expm1.rs"
Cohesion: 0.10
Nodes (18): expm1(), log10(), pow(), add_to_exponent(), expm1(), from_high(), HUGE, INVLN2 (+10 more)

### Community 156 - "coordinate.rs"
Cohesion: 0.35
Nodes (11): an_unmapped_read_sorts_after_every_mapped_read(), at_the_same_position_forward_sorts_before_reverse(), compare(), file_order_compare(), fully_equal_records_tie(), NO_ALIGNMENT_REFERENCE_INDEX, READ_NEGATIVE_STRAND, rec() (+3 more)

### Community 157 - "restore_bases_conformance.rs"
Cohesion: 0.23
Nodes (17): normalize_base(), restore_read_bases(), put(), resolve_quality_scores(), a_substitution_resolves_against_a_normalized_reference_base(), corpus(), escape(), every_case_restores_the_bases_the_reference_restored() (+9 more)

### Community 158 - "indexed_writer.rs"
Cohesion: 0.15
Nodes (27): a_header_only_file_is_indexed_too(), dictionary(), header(), INDEX_MAGIC_NUMBER, IndexedVcf, no_dictionary_is_refused_before_anything_is_written(), record(), SequenceEntry (+19 more)

### Community 160 - "HeaderLine"
Cohesion: 0.06
Nodes (63): Cardinality, A, G, R, Unbounded, HeaderLine, Compound, Contig (+55 more)

### Community 161 - "read_feature_conformance.rs"
Cohesion: 0.28
Nodes (15): alignment_end(), a_match_is_stored_as_nothing_whatever_the_cigar_says(), a_mismatch_splits_on_the_alphabet_and_not_on_the_cigar(), an_insertion_is_split_and_a_soft_clip_is_not(), bases(), cigar(), corpus(), every_case_produces_the_features_the_reference_produced() (+7 more)

### Community 162 - "TabixFormat"
Cohesion: 0.19
Nodes (13): TabixFormat, .BED, .GFF, .PSLTBL, .SAM, .VCF, build(), CASES (+5 more)

### Community 163 - "compression_header_conformance.rs"
Cohesion: 0.44
Nodes (11): crc32(), a_header_read_and_written_again_is_the_reference_block(), corpus(), hex(), major(), rows(), tags(), the_block_is_raw_and_says_it_carries_a_compression_header() (+3 more)

### Community 164 - "strict_exp.rs"
Cohesion: 0.12
Nodes (17): exp(), exp(), finish(), HALF, HUGE, INVLN2, LN2_HI, LN2_LO (+9 more)

### Community 165 - "poisson.rs"
Cohesion: 0.22
Nodes (16): a_mean_that_is_not_strictly_positive_is_refused(), a_nan_quantile_is_not_refused(), a_probability_outside_the_unit_interval_is_refused(), check_mean(), cumulative_probability(), DEFAULT_EPSILON, DEFAULT_MAX_ITERATIONS, inverse_cumulative_probability() (+8 more)

### Community 166 - "htsjdk.samtools.SAMFileHeader"
Cohesion: 0.17
Nodes (4): BamHeaderVersionDump, CigarClip3PrimeDump, DownsamplingDump, FilterDump

### Community 167 - ".create_hufftables_icf"
Cohesion: 0.21
Nodes (8): create_header(), expand_hufftables_icf(), flatten_ll(), Heap, reverse(), rl_encode(), set_huff_codes(), static_tables()

### Community 168 - "validation.rs"
Cohesion: 0.16
Nodes (13): is_valid_record(), PairEndInfo, read_group_present(), Report, SortOrder, Coordinate, Queryname, Unchecked (+5 more)

### Community 169 - "TrialCompressor"
Cohesion: 0.17
Nodes (11): a_jdk_block_inflates_back_and_an_empty_one_is_zlibs_empty_final_block(), compress(), compress_with(), Compressor, decompress(), Deflater, Jdk, Libdeflate (+3 more)

### Community 170 - "cram31_round_trip.rs"
Cohesion: 0.11
Nodes (26): CramReader, write_cram(), write_cram_indexed(), a_cram_read_on_many_threads_reads_as_on_one(), a_cram_written_a_record_at_a_time_is_the_one_written_whole(), a_missing_reference_fails_as_htsjdk_does(), a_regenerated_md_and_nm_are_dropped_on_the_way_back_out(), a_slice_of_placed_unmapped_reads_past_1_is_refused_as_5_0_0_refuses_it() (+18 more)

### Community 171 - ".push"
Cohesion: 0.20
Nodes (7): as_linked_hash_map(), check_ordering(), CreateError, IllegalArgument, MalformedFeatureFile, Feature, LinearIndexCreator

### Community 172 - "genotype_parse_conformance.rs"
Cohesion: 0.20
Nodes (15): CASES, COLUMNS_ONE, COLUMNS_TWO, COMMON_META, corpus(), every_genotype_decodes_as_the_reference_decodes_it(), header(), header_text() (+7 more)

### Community 173 - "run_fuzz.py"
Cohesion: 0.31
Nodes (7): corpus(), main(), minimise(), parse(), port(), _random(), reference()

### Community 175 - "binomial_inverse.rs"
Cohesion: 0.21
Nodes (9): numerical_variance(), a_zero_variance_skips_the_narrowing(), every_cumulative_probability_matches_the_golden(), every_quantile_matches_the_golden(), from_bits(), golden(), the_moments_match_the_golden(), the_range_check_refuses_only_what_the_reference_refuses() (+1 more)

### Community 176 - "comment_density.py"
Cohesion: 0.18
Nodes (6): load_floors(), main(), measure(), ratio(), self_test(), sources()

### Community 177 - "Z"
Cohesion: 0.22
Nodes (9): 0008. The BAM record has four places where a correct encoder still diverges, 1. Integer tag width is chosen from the value, by a ladder that is not monotone, 2. Tags are ordered by the packed short, which weights the second character, 3. The trailing nibble of an odd-length read is `=`, not `N`, 4. The indexing `bin` is computed, and readers never check it, Consequence, Finding, How it was verified (+1 more)

### Community 179 - "Stream<'a>"
Cohesion: 0.25
Nodes (3): crc32c(), dist_icf_code(), Stream<'a>

### Community 180 - "sam_files.rs"
Cohesion: 0.17
Nodes (13): BAI_INDEX, BAM, CRAM, CRAM_INDEX, CSI, find_index(), first_existing(), is_regular_file() (+5 more)

### Community 181 - "bai_conformance.rs"
Cohesion: 0.38
Nodes (10): build(), cases(), cigar(), every_bai_is_byte_identical_to_htsjdks(), golden_text(), goldens(), header(), read() (+2 more)

### Community 182 - "BitError"
Cohesion: 0.17
Nodes (10): BitError, EndOfStream, ExpectingOneToSixtyFourBits, ExpectingOneToThirtyTwoBits, ExpectingZeroToEightBits, MaskIndexOutOfBounds, MoreThanSixtyFourBitsRequested, BitInputStream<'a> (+2 more)

### Community 183 - "ReadFeature"
Cohesion: 0.13
Nodes (14): an_insertion_is_split_and_a_soft_clip_is_not(), ReadFeature, BaseQualityScore, Bases, Deletion, HardClip, InsertBase, Insertion (+6 more)

### Community 184 - "htsjdk-rs"
Cohesion: 0.12
Nodes (16): BAM and VCF files, BGZF, Bit-identity contract, Commit attribution, Conformance suites, Decisions, Every other operation, htsjdk-rs (+8 more)

### Community 185 - "htsjdk-cram/src/file.rs"
Cohesion: 0.08
Nodes (33): main(), container_headers(), ContainerError, BadMagic, Truncated, UnsupportedVersion, ContainerHeader, FILE_DEFINITION_LENGTH (+25 more)

### Community 186 - "record-bench.rs"
Cohesion: 0.23
Nodes (10): ALLOCATOR, decode_all(), files(), hex(), Lcg, main(), md5(), read_bam() (+2 more)

### Community 187 - "igzip_canary.rs"
Cohesion: 0.33
Nodes (6): decode(), EXPECTED, EXPECTED_HEX, INPUT, INPUT_HEX, nibble()

### Community 188 - "iterator_filter.rs"
Cohesion: 0.24
Nodes (12): a_placed_unmapped_read_spans_one_base_and_is_in_the_query(), alignment_end_for_filter(), compare_interval_to_record(), contained_and_overlapping_are_different_answers(), mapped(), MultipleIntervalsFilter, NO_ALIGNMENT_START, placed_unmapped() (+4 more)

### Community 189 - "bam_conformance.rs"
Cohesion: 0.26
Nodes (13): base(), Case, cases(), cigar(), every_record_encodes_to_htsjdks_bytes(), filled(), golden_text(), goldens() (+5 more)

### Community 191 - "comments_only.py"
Cohesion: 0.20
Nodes (6): base_text(), git(), main(), python_code(), rust_code(), without_docstrings()

### Community 192 - "slice_header_conformance.rs"
Cohesion: 0.28
Nodes (10): a_slice_carries_no_tags(), an_unmapped_slice_has_no_start_and_no_span(), corpus(), every_file_here_holds_one_slice(), every_header_round_trips_to_the_bytes_the_reference_wrote(), hex(), rows(), the_block_count_is_what_follows_the_header() (+2 more)

### Community 193 - "text_transformer.rs"
Cohesion: 0.20
Nodes (8): a_failed_escape_is_emitted_and_the_percent_is_re_examined(), decode_percent_encoded_chars(), parse_int_radix16(), TextTransformer, PassThru, PercentEncoded, the_guard_is_strictly_less_than(), the_sign_is_accepted_by_parse_int_and_that_decides_two_cases()

### Community 194 - "strict_log.rs"
Cohesion: 0.16
Nodes (15): log(), high_word(), LG1, LG2, LG3, LG4, LG5, LG6 (+7 more)

### Community 195 - "to_string.rs"
Cohesion: 0.09
Nodes (22): Big, Binary, decimal_length(), digits_of(), double_digits(), double_to_string(), estimate_exp10(), exact_integer_digits() (+14 more)

### Community 198 - "VcfReadDump"
Cohesion: 0.14
Nodes (3): Bcf2Dump, VcfLazyWriterSamplesDump, VcfReadDump

### Community 199 - "live_bytes.rs"
Cohesion: 0.22
Nodes (6): ALLOCATOR, COUNT, Counting, LIVE, main(), report()

### Community 201 - "strict_log1p.rs"
Cohesion: 0.16
Nodes (13): high(), LN2_HI, LN2_LO, log1p(), LP1, LP2, LP3, LP4 (+5 more)

### Community 202 - "against_gkl.rs"
Cohesion: 0.32
Nodes (9): bases(), byte_identical_to_gkl_at_levels_three_to_nine(), fixtures(), JavaRandom, levels_one_and_two_match_gkls_igzip(), recorded(), sha256(), the_fixtures_are_the_ones_the_oracle_compressed() (+1 more)

### Community 203 - "textual_index.rs"
Cohesion: 0.30
Nodes (12): BamIndex, PseudoBin, ReferenceContent, a_zero_linear_entry_is_skipped_rather_than_printed(), address_offset(), an_empty_reference_is_spaced_differently(), chunk_string(), hex() (+4 more)

### Community 204 - "ReadGroup"
Cohesion: 0.23
Nodes (12): ReadGroup, a_known_single_read_group_hashes_to_its_md5(), a_missing_tag_sorts_before_a_present_one(), calculate_read_group_record_checksum(), compare(), rg(), SORT_TAGS, the_hash_is_independent_of_read_group_input_order() (+4 more)

### Community 205 - "termination_conformance.rs"
Cohesion: 0.23
Nodes (13): FileTermination, Defective, HasHealthyLastBlock, HasTerminatorBlock, bgzf(), check_termination_matches_htsjdk(), expected(), GOLDENS (+5 more)

### Community 207 - "interval_list.rs"
Cohesion: 0.10
Nodes (32): a_blank_line_is_dropped_before_the_dictionary_is_needed(), a_trailing_tab_costs_a_field_rather_than_emptying_the_name(), an_empty_field_in_the_middle_survives_the_count_and_fails_the_strand(), an_unknown_contig_is_dropped_and_an_over_long_one_is_refused(), can_decode(), can_decode_matches_on_the_extension_and_does_not_strip_bgz(), decode(), header() (+24 more)

### Community 208 - "combinatorics.rs"
Cohesion: 0.33
Nodes (13): binomial_coefficient(), binomial_coefficient_double(), binomial_coefficient_log(), check_binomial(), CombinatoricsError, Negative, TooLarge, Unmeasured (+5 more)

### Community 209 - "oracle"
Cohesion: 0.25
Nodes (9): oracle, name, needs, strategy, runs-on, steps, strategy, fail-fast (+1 more)

### Community 210 - "substitution_matrix_conformance.rs"
Cohesion: 0.40
Nodes (10): base_blames_the_reference_base_in_its_message(), code_refuses_the_lower_case_reference_that_base_accepts(), corpus(), escape(), every_code_vector_is_the_one_the_reference_packed(), n_is_the_base_whose_row_has_no_lower_case_twin(), rows(), the_display_form_is_the_reference_display_form() (+2 more)

### Community 211 - "bit_stream_conformance.rs"
Cohesion: 0.33
Nodes (10): corpus(), every_read_returns_the_reference_values(), every_write_lands_the_reference_bytes(), hex(), parse_hex(), replay_write(), rows(), the_failures_are_the_reference_failures() (+2 more)

### Community 212 - "record_cigar_conformance.rs"
Cohesion: 0.32
Nodes (11): cigar_for_read_features(), NO_CODE, a_reference_only_operator_winds_the_read_cursor_back(), cigar(), corpus(), every_feature_list_rebuilds_the_reference_cigar(), parse_features(), rows() (+3 more)

### Community 214 - "Flavour"
Cohesion: 0.26
Nodes (9): Flavour, Gkl, Jdk, a_reused_deflater_answers_as_a_new_one(), deflate(), deflate_flavour(), deflate_gkl(), ReusableDeflater (+1 more)

### Community 215 - "sbi.rs"
Cohesion: 0.32
Nodes (8): a_wrong_length_digest_is_refused(), an_empty_index_still_carries_the_final_offset(), an_index_holds_one_more_offset_than_the_granularity_implies(), an_out_of_order_offset_is_refused_in_htsjdks_words(), DEFAULT_GRANULARITY, SBI_MAGIC, SbiIndexWriter, the_first_record_always_writes_an_offset()

### Community 216 - "sam_text_conformance.rs"
Cohesion: 0.32
Nodes (12): a_bam_record_survives_a_round_trip_through_sam_text(), base(), Case, cases(), cigar(), corpus(), every_record_renders_to_htsjdks_sam_line(), goldens() (+4 more)

### Community 217 - "record_write_conformance.rs"
Cohesion: 0.19
Nodes (11): every_index_prints_what_the_reference_prints(), unhex(), corpus(), every_slice_writes_the_reference_blocks(), features(), hex(), record(), reference_context() (+3 more)

### Community 218 - "histogram_conformance.rs"
Cohesion: 0.27
Nodes (7): build(), corpus(), every_statistic_matches_htsjdk_bit_for_bit(), is_nan_sign_only(), JavaRandom, stat(), the_corpus_covers_the_shapes_that_matter()

### Community 219 - "IndexError"
Cohesion: 0.23
Nodes (7): a_file_that_is_not_an_index_is_refused_by_its_magic(), IndexError, BadMagic, Truncated, UnknownContig, UnsupportedType, Reader<'a>

### Community 221 - "continued_fraction.rs"
Cohesion: 0.23
Nodes (12): a_nan_convergent_is_refused(), an_infinite_convergent_is_refused(), DEFAULT_EPSILON, Divergence, Infinite, NotANumber, evaluate(), is_zero() (+4 more)

### Community 222 - "CramCraiDump"
Cohesion: 0.15
Nodes (7): 0049. zlib's bytes and zlib's refusals, without zlib's cycles, Deflate, Inflate, and why it is not libdeflate, The decision, What it does not settle, BgzfBench, CramCraiDump

### Community 223 - ".finalize"
Cohesion: 0.16
Nodes (16): a_single_block_keeps_the_width_it_was_given(), a_sparse_contig_is_merged_until_one_block_is_left(), an_empty_file_is_refused_with_the_backwards_message(), BLACK, DEFAULT_BIN_WIDTH, DEFAULT_FEATURE_COUNT, feature(), IntervalIndexCreator (+8 more)

### Community 224 - "digest"
Cohesion: 0.31
Nodes (9): bgzf(), empty_input_is_just_the_terminator_block(), GOLDEN, lcg(), matches_htsjdk_block_compressed_output_stream(), md5_hex(), payload(), runs() (+1 more)

### Community 225 - "measure.rs"
Cohesion: 0.32
Nodes (4): apply(), main(), Stat, ulp_diff()

### Community 227 - "FastaError"
Cohesion: 0.36
Nodes (6): FastaError, ExpectedHeader, Io, MissingName, ValidationSetupError, Fasta

### Community 228 - "generate_ci.py"
Cohesion: 0.22
Nodes (7): cache_key(), gate_job(), main(), oracle_jobs(), render(), repin(), wrap()

### Community 229 - "manifest.json"
Cohesion: 0.15
Nodes (12): ci, suites_per_job, $why, $comment, default_java_props, goldens_handled_elsewhere, oracle, context (+4 more)

### Community 231 - "create_read_features"
Cohesion: 0.18
Nodes (15): add_mismatch_read_features(), an_alignment_start_of_zero_reads_before_the_reference(), cigar(), create_read_features(), is_upper_acgtn(), missing_qualities_and_an_empty_array_are_not_the_same_thing(), no_sequence_manufactures_ns_that_then_mismatch(), Qualities (+7 more)

### Community 232 - "bam_file_conformance.rs"
Cohesion: 0.31
Nodes (13): every_file_is_byte_identical_to_htsjdks(), every_header_encodes_to_htsjdks_text(), file_cases(), file_header(), golden_text(), goldens(), header_cases(), htsjdks_own_files_read_back_to_the_records_that_went_in() (+5 more)

### Community 233 - "State"
Cohesion: 0.17
Nodes (12): State, Body, CreateHdr, End, FlushIcfBuffer, FlushReadBuffer, Hdr, NewHdr (+4 more)

### Community 234 - "digest"
Cohesion: 0.27
Nodes (6): every_output_inflates_to_its_input(), every_path_matches_isal(), EXPECTED, inputs(), Lcg, sha256()

### Community 235 - "igzip_isal.rs"
Cohesion: 0.29
Nodes (7): agrees_with_linked_isal(), follows_linked_isal_wherever_its_stream_lives(), inputs(), deflate(), deflate_unchecked(), usable(), isal_usable()

### Community 236 - "record_conformance.rs"
Cohesion: 0.27
Nodes (11): allele(), base(), cases(), corpus(), every_encoded_record_matches_the_oracle(), every_format_vcf_double_case_matches_the_oracle(), gt(), header() (+3 more)

### Community 237 - "golomb_conformance.rs"
Cohesion: 0.42
Nodes (9): a_sequence_packs_the_way_the_reference_packed_it(), corpus(), golomb_long_writes_and_reads_what_the_reference_did(), golomb_rice_writes_and_reads_what_the_reference_did(), golomb_writes_and_reads_what_the_reference_did(), hex(), rows(), the_encoding_parameters_are_the_reference_bytes() (+1 more)

### Community 238 - "record_read_conformance.rs"
Cohesion: 0.35
Nodes (10): an_unmapped_record_reads_its_bases_from_the_series_the_next_record_uses(), corpus(), every_record_reads_back_the_way_the_reference_read_it(), features(), hex(), reference_context(), rows(), the_alignment_start_is_a_delta_in_both_directions() (+2 more)

### Community 239 - "IntervalTree"
Cohesion: 0.31
Nodes (3): Interval, IntervalTree, Node

### Community 240 - "DecodeError"
Cohesion: 0.39
Nodes (7): a_record_round_trips(), DecodeError, InvalidRecordLength, MalformedTags, Truncated, UnknownCigarOperator, read_tags()

### Community 241 - "Encoding"
Cohesion: 0.11
Nodes (27): byte_array_len(), create_encoding(), Encoding, Beta, ByteArrayLen, ByteArrayStop, ExternalByte, ExternalByteArray (+19 more)

### Community 242 - "Compressor"
Cohesion: 0.25
Nodes (7): Compressor, Fqzcomp, Gzip, NameTokeniser, Rans0, Rans1, WRITTEN

### Community 243 - "Commenting standard"
Cohesion: 0.20
Nodes (9): Commenting standard, Density, and why it is measured rather than mandated, Levels, Mechanics worth explaining, once per file at most, Order of work, Quoting a reference whose licence forbids transcription, Quoting the reference, The three questions (+1 more)

### Community 244 - "binomial.rs"
Cohesion: 0.33
Nodes (10): BinomialError, Beta, NegativeTrials, ProbabilityOutOfRange, cumulative_probability(), inverse_cumulative_probability(), numerical_mean(), the_constructor_checks_its_own_arguments() (+2 more)

### Community 246 - "jobs"
Cohesion: 0.18
Nodes (11): if, name, runs-on, name, runs-on, jobs, benchmark, guard (+3 more)

### Community 247 - "with"
Cohesion: 0.17
Nodes (12): name, runs-on, steps, determinism, with, components, fail-on-cache-miss, if-no-files-found (+4 more)

### Community 249 - "FastaReferenceWriterDump"
Cohesion: 0.35
Nodes (3): Body, FastaReferenceWriterDump, Outputs

### Community 254 - "util"
Cohesion: 0.24
Nodes (3): VcfHeaderDump, LinkedHashMap<String, String>, LinkedHashMap<String, String>

### Community 255 - "AlleleError"
Cohesion: 0.25
Nodes (6): AlleleError, NoCallAsReference, NullAllele, SpanDelAsReference, SymbolicAsReference, UnacceptableBases

### Community 257 - "Write"
Cohesion: 0.15
Nodes (14): byte_identical_to_zlib_at_every_level(), fixtures(), Lcg, round_trips(), zlib_deflate(), ALLOCATOR, deflate(), hex() (+6 more)

### Community 259 - "[0.1.0] - 2026-09-06"
Cohesion: 0.33
Nodes (6): [0.1.0] - 2026-09-06, Added, Changed, Fixed, Known limitations, The claim

### Community 260 - "interval_conformance.rs"
Cohesion: 0.33
Nodes (10): cases(), corpus(), dictionary(), every_interval_list_body_matches_htsjdks(), iv(), list(), named(), the_no_argument_uniqued_concatenates_names() (+2 more)

### Community 261 - "main.rs"
Cohesion: 0.14
Nodes (17): BLOCK, check(), main(), DEFLATE_GOLDEN, deflate_matches_jdk17_java_util_zip(), deflate_nowrap(), hex(), INPUT_GOLDEN (+9 more)

### Community 262 - "0039. Two surfaces: what is byte-identical to htsjdk, and what is deliberately more"
Cohesion: 0.22
Nodes (9): 0039. Two surfaces: what is byte-identical to htsjdk, and what is deliberately more, Decision, How a caller tells them apart, Sequencing, which is not negotiable, The conformance surface, The extension surface, The question, What this costs, said plainly (+1 more)

### Community 263 - "Integrating noodles, one pull request per format"
Cohesion: 0.25
Nodes (7): 1. What this repository is, in three sentences, 2. The two surfaces, and which one a change belongs to, 3. What has already been measured about noodles, 4. Invariants every pull request in this plan must satisfy, 6. Two things to measure once and cite everywhere after, 7. What would make this plan wrong, Integrating noodles, one pull request per format

### Community 264 - "core_codec_conformance.rs"
Cohesion: 0.56
Nodes (10): a_sequence_packs_with_no_alignment(), beta_writes_and_reads_what_the_reference_did(), corpus(), gamma_writes_and_reads_what_the_reference_did(), hex(), rows(), subexponential_writes_and_reads_what_the_reference_did(), the_bit_length_is_right_at_every_power_of_two() (+2 more)

### Community 265 - "CompressionMethod"
Cohesion: 0.13
Nodes (18): CompressionMethod, AdaptiveArithmetic, Bzip2, Fqzcomp, Gzip, Lzma, NameTokeniser, Rans (+10 more)

### Community 269 - "The bug fixes of htsjdk 5.0.1, 5.0.2 and 6.0.0, triaged"
Cohesion: 0.22
Nodes (7): 5.0.1 and 5.0.2, 6.0.0: indexes, tabix, FASTA, I/O, 6.0.0: VCF and BCF, Divergences to adopt with htsjdk 6, The bug fixes of htsjdk 5.0.1, 5.0.2 and 6.0.0, triaged, Where htsjdk-rs already differs from 5.0.0, B

### Community 270 - "ResortProbe"
Cohesion: 0.27
Nodes (4): ResortProbe, LinkedHashMap<String, String>, LinkedHashMap<String, String>, LinkedHashMap<String, String>

### Community 271 - "container_conformance.rs"
Cohesion: 0.46
Nodes (6): corpus(), every_container_header_parses_as_the_reference_parses_it(), every_file_id_is_padded_and_truncated_as_the_reference_does(), hex(), unhex(), walking_a_file_finds_the_containers_the_reference_found()

### Community 273 - "fastmath_exp.rs"
Cohesion: 0.44
Nodes (8): canonical_bits(), every_exp_is_bit_identical_to_the_reference(), every_logarithm_is_bit_identical_to_the_reference(), every_table_entry_equals_the_literal_the_reference_ships(), from_bits(), golden(), the_logarithm_table_matches_and_its_two_branches_agree(), the_two_branches_of_the_reference_disagree_on_exactly_417_entries()

### Community 274 - "gamma_erf_normal.rs"
Cohesion: 0.29
Nodes (7): call(), DEFAULT_EPSILON, every_answer_is_bit_identical_to_the_reference(), exception(), golden(), is_nan_sign_only(), NAN_SIGN_EXEMPT

### Community 278 - "VcfLazyGenotypesDump"
Cohesion: 0.31
Nodes (5): Mode, COPY, REBUILD, TOUCH, VcfLazyGenotypesDump

### Community 279 - "include"
Cohesion: 0.33
Nodes (6): group, index, probe, slug, suites, include

### Community 280 - "index_conformance.rs"
Cohesion: 0.42
Nodes (8): INTERVAL_TREE, MAGIC_NUMBER, decode_base64(), every_linear_index_parses_to_the_references_numbers(), every_query_resolves_to_the_references_blocks(), golden(), indexes(), rows()

### Community 281 - ".flush_block"
Cohesion: 0.23
Nodes (3): BlockTrees, Dynamic, Static

### Community 284 - "0026. The formatting tie rule was never licence-blocked"
Cohesion: 0.22
Nodes (9): 0026. The formatting tie rule was never licence-blocked, Addendum, 2026-08-04: two of the 68 were ours, One place the old rule was right, and why, The general lesson, The mistake in the reasoning, Verification, What it was worth, measured, What the remaining 66 are (+1 more)

### Community 285 - "The htsjdk classes a ported call site reaches"
Cohesion: 0.22
Nodes (8): 1. Named as a type or a message, not as behaviour (15), 2. Ported here under a different name (partial, 1), 3. htsjdk classes living in a repository that consumes htsjdk (12, in 9 rows), 4. Named as htsjdk and belonging to something else (1), 5. Named by nothing, because there was no copy to name (2), How to regenerate this, The htsjdk classes a ported call site reaches, What this changes

### Community 292 - "iso8601_date.rs"
Cohesion: 0.33
Nodes (9): an_offset_date_is_rewritten_in_utc(), an_unparseable_date_stays_as_written(), civil_from_days(), days_from_civil(), missing_fields_fall_back_to_the_epoch_and_fractions_are_dropped(), normalize(), parse(), the_calendar_is_lenient() (+1 more)

### Community 293 - "GenotypeLikelihoodsDump"
Cohesion: 0.42
Nodes (3): Bits, GenotypeLikelihoodsDump, Text

### Community 297 - "0030. GKL's default BAM bytes depend on SSE4.2, and now there is a port that says so"
Cohesion: 0.33
Nodes (6): 0030. GKL's default BAM bytes depend on SSE4.2, and now there is a port that says so, Decision, The answer, from Intel's own source, The consequence for H.4, What this does not undo, What was open

### Community 298 - "[0.4.0] - 2026-10-22"
Cohesion: 0.40
Nodes (4): [0.4.0] - 2026-10-22, Added, Changed, Fixed

### Community 299 - "lazy_genotypes_conformance.rs"
Cohesion: 0.40
Nodes (9): a_copied_record_keeps_the_files_own_format_order(), counting_the_genotypes_does_not_decode_them(), escape(), every_state_is_the_reference(), golden(), header_text(), line_of(), rows() (+1 more)

### Community 303 - "0005. Java has three incompatible math libraries, and the port must track which one each call site used"
Cohesion: 0.22
Nodes (9): 0005. Java has three incompatible math libraries, and the port must track which one each call site used, Addendum: `log1p` and `expm1` are exact now (decision 0051), Addendum: two of the three are GPL2, and this record did not say so, Corpus, Decision, Implementation path, Measurement, What this establishes (+1 more)

### Community 304 - "0007. `Math.pow` is deferred: its intrinsic depends on an approximate hardware instruction"
Cohesion: 0.25
Nodes (8): 0007. `Math.pow` is deferred: its intrinsic depends on an approximate hardware instruction, Addendum 2: `pow(x, 2)` is exactly `x * x`, so the earliest dependency is harmless, Addendum: measured, and the hazard did not materialise on AMD, Decision, Finding, Note on decision 0004, Priority, Why that is a problem for this project, not just for `pow`

### Community 305 - "0027. `pow` has a bound now, and it is the same one as `exp`"
Cohesion: 0.25
Nodes (8): 0027. `pow` has a bound now, and it is the same one as `exp`, Measured, The lesson from 0025, repeated exactly, Verification, What it does not change, What this changes, What was done, What was missing

### Community 306 - "0028. GKL is igzip below level 7 and zlib above it, and none of it is licence-blocked"
Cohesion: 0.25
Nodes (8): 0028. GKL is igzip below level 7 and zlib above it, and none of it is licence-blocked, Decision, The answer, The question, The second question, and how it is answered, What is in the library, What that changes, Which one runs

### Community 307 - "file_conformance.rs"
Cohesion: 0.44
Nodes (8): allele(), cases(), corpus(), every_file_matches_htsjdks(), header(), the_writer_preserves_record_order(), unescape(), vc()

### Community 308 - "jmath"
Cohesion: 0.46
Nodes (8): gkl-deflate, htsjdk-bam, htsjdk-bgzf, htsjdk-cram, htsjdk-metrics, htsjdk-tribble, htsjdk-vcf, jmath

### Community 316 - "run_suite.py"
Cohesion: 0.33
Nodes (6): container_command(), docker_run(), main(), run_pending(), run_probe(), run_suite()

### Community 318 - "0002. Sort ties must be stable and run-indexed; no heap pin is required"
Cohesion: 0.14
Nodes (12): 0002. Sort ties must be stable and run-indexed; no heap pin is required, Decision, Finding 1: the comparator is not a total order, Finding 2: the output is deterministic anyway, and heap-independent, Follow-up, Question, Why this matters beyond SortSam, 0003. The BGZF no-compression fallback is a status test, not a length test (+4 more)

### Community 319 - "0006. `log` and `log10` are correctly rounded, so round rather than port the intrinsic"
Cohesion: 0.29
Nodes (7): 0006. `log` and `log10` are correctly rounded, so round rather than port the intrinsic, Addendum: `exp` ported, 44,996/44,996 exact, Decision, Implementation, The bug that mattered, and why it was invisible, The experiment, The question

### Community 320 - "0010. The BAI index is where a divergence is least likely to be noticed"
Cohesion: 0.29
Nodes (7): 0010. The BAI index is where a divergence is least likely to be noticed, 1. The linear index is back-filled, and htsjdk says so in a comment, 2. "Adjacent blocks" means the block address plus one, 3. Pseudo-bin 37450 holds four statistics disguised as two chunks, Consequence, Finding, Verification

### Community 321 - "0011. Metrics number formatting depends on the JVM's locale, and nothing pins it"
Cohesion: 0.29
Nodes (7): 0011. Metrics number formatting depends on the JVM's locale, and nothing pins it, Addendum: cause A confirmed for `float`, not only `double`, Bearing on the calibration gate, Consequence, Decision: stop at a measured partial port rather than fit a rule, Finding 1: the locale, which is the important one, Finding 2: `HALF_DOWN` is not a decimal tie rule, and `Double.toString` is not shortest

### Community 322 - "0012. NaN sign bits are chosen by the FPU, so the port is not bit-identical to itself across architectures"
Cohesion: 0.29
Nodes (7): 0012. NaN sign bits are chosen by the FPU, so the port is not bit-identical to itself across architectures, Addendum: confirmed on x86-64, Consequence for the bit-identity claim, Decision, Finding, Scope: where it can and cannot be observed, Why this is not a porting defect, and what it is instead

### Community 323 - "0013. The last formatting divergences are blocked by a licence, not by difficulty"
Cohesion: 0.29
Nodes (7): 0013. The last formatting divergences are blocked by a licence, not by difficulty, Decision, The general lesson, which is bigger than this function, The situation, What could actually resolve it, Why it stopped, Why the obvious ways round are all worse

### Community 324 - "0017. The JVM's `%f` rounds a short decimal, not the value"
Cohesion: 0.29
Nodes (7): 0017. The JVM's `%f` rounds a short decimal, not the value, Decision, The finding, The problem, Verification, What it is worth, measured, Why this is better than the quarantine it replaces

### Community 325 - "0020. The interval tree need not be byte-exact, because the overlap set's order does not escape"
Cohesion: 0.29
Nodes (6): 0020. The interval tree need not be byte-exact, because the overlap set's order does not escape, Decision, Measured, not merely read, Reading the consumer, The question that decides 1273 lines, Why this is worth a decision and not just a code comment

### Community 326 - "0032. The sign of a NaN is not a measurement, and 160 of the 577 were only that"
Cohesion: 0.29
Nodes (6): 0032. The sign of a NaN is not a measurement, and 160 of the 577 were only that, Decision, How it surfaced, The correction to 0024, What this says about the other goldens, Why the existing reasoning did not cover it

### Community 327 - "B"
Cohesion: 0.38
Nodes (5): Changed, Fixed, [Unreleased], 6.0.0: SAM, BAM and CRAM, Z

### Community 328 - "0041: A patch sent upstream is not a dependency removed"
Cohesion: 0.29
Nodes (6): 0041: A patch sent upstream is not a dependency removed, The mistake the milestone made, The rule this leaves, What Milestone U was, What `noodles` is here now, Why the FASTA reader had to be ported rather than borrowed

### Community 329 - "0045. A correctly rounded `log` may be computed any way that is certain"
Cohesion: 0.29
Nodes (6): 0045. A correctly rounded `log` may be computed any way that is certain, Evidence, The answer is in 0006's own premise, The question, What this does not license, What was built (`crates/jmath/src/log.rs`)

### Community 330 - "0046. Java 17's number printing, reconstructed from its behaviour"
Cohesion: 0.29
Nodes (7): 0046. Java 17's number printing, reconstructed from its behaviour, Method, Verification, What Java 17 does, What this changes elsewhere, What was blocked, and what was not, Where it lives

### Community 331 - "0015. htsjdk's SAM writer emits records its own reader rejects"
Cohesion: 0.40
Nodes (5): 0015. htsjdk's SAM writer emits records its own reader rejects, Consequence for the conformance suite, Decision, Finding, Why this is a port problem and not a curiosity

### Community 336 - "pow-portability"
Cohesion: 0.50
Nodes (4): pow-portability, name, runs-on, steps

### Community 339 - "gather_conformance.rs"
Cohesion: 0.60
Nodes (5): Case, cases(), every_gather_case_is_byte_identical(), golden_text(), unhex()

### Community 340 - "steps"
Cohesion: 0.50
Nodes (4): test, name, runs-on, steps

### Community 341 - "0051. `log1p` and `expm1` are `StrictMath`'s, so FDLIBM is exact for `Math` too"
Cohesion: 0.40
Nodes (5): 0051. `log1p` and `expm1` are `StrictMath`'s, so FDLIBM is exact for `Math` too, Measured, The question, What this changes, What was done

### Community 344 - "0014. `Math.exp` is withdrawn: it was a transcription of GPL2-only source"
Cohesion: 0.33
Nodes (6): 0014. `Math.exp` is withdrawn: it was a transcription of GPL2-only source, On the disclosure, The rule this establishes, What happened, What was done, Why the neighbours are clean, and why that was luck

### Community 345 - "0023. commons-math3 may be transcribed; the JDK may not"
Cohesion: 0.33
Nodes (6): 0023. commons-math3 may be transcribed; the JDK may not, Attribution, Consequence, and one thing this does not fix, Decision, Finding, Why this matters now

### Community 346 - "0024. `FastMath` has two sources for its tables, and they produce different numbers"
Cohesion: 0.33
Nodes (6): 0024. `FastMath` has two sources for its tables, and they produce different numbers, A third sighting of decision 0012, Decision, Finding, What this does not say, Why it matters

### Community 347 - "0029. Only levels 1 and 2 are igzip; 3 to 9 are Intel's zlib fork"
Cohesion: 0.33
Nodes (6): 0029. Only levels 1 and 2 are igzip; 3 to 9 are Intel's zlib fork, The measurement that already said so, What 0028 got wrong, What still stands from 0028, What the code does, What this changes for H.4

### Community 348 - "0033. The whole of GKL cuts at SSE4.2, and nowhere else"
Cohesion: 0.33
Nodes (6): 0033. The whole of GKL cuts at SSE4.2, and nowhere else, igzip, Intel's zlib, Two questions, one answer, What this changes, What was not measured

### Community 355 - "Java math conformance"
Cohesion: 0.33
Nodes (5): Format, Java math conformance, Run, Sampling, Why three columns of output

### Community 359 - "build_index_conformance.rs"
Cohesion: 0.70
Nodes (4): build_bam_index_is_byte_identical_to_htsjdks_read_side_bai(), golden_text(), rows(), unhex()

### Community 360 - "HistogramError"
Cohesion: 0.50
Nodes (4): HistogramError, EmptyHistogram, NegativeCount, PercentileOutOfRange

### Community 362 - "0022. The format corpus was never checked against the oracle"
Cohesion: 0.20
Nodes (8): 0022. The format corpus was never checked against the oracle, What this does not settle, What was done, What was found, 0040. The format corpus came back green, What 0022 left open, What the runs say, What this does not settle

### Community 364 - "0021. The coordinate comparator is a total order, so byte-identity needs a stable in-memory sort"
Cohesion: 0.40
Nodes (4): 0021. The coordinate comparator is a total order, so byte-identity needs a stable in-memory sort, The consequence for the port, The question, What reading it settles

### Community 365 - "0025. FDLIBM is portable, and it is the *worse* stand-in for `Math.exp`"
Cohesion: 0.40
Nodes (5): 0025. FDLIBM is portable, and it is the *worse* stand-in for `Math.exp`, The question, The rule this generalises to, What this settles, What was measured

### Community 366 - "0047. The reference moves to htsjdk 5.0.0"
Cohesion: 0.17
Nodes (10): 0042: The reference version is pinned by the consumers, not by this repository, The pin, The rule, What is waiting, Why the issue is closed rather than left open, 0047. The reference moves to htsjdk 5.0.0, The decision, What moved, and why (+2 more)

### Community 368 - "ci"
Cohesion: 0.40
Nodes (5): if, name, needs, runs-on, ci

### Community 369 - "oracle-probes"
Cohesion: 0.40
Nodes (5): oracle-probes, name, needs, runs-on, steps

### Community 370 - "ci.yml"
Cohesion: 0.17
Nodes (11): concurrency, cancel-in-progress, group, env, CARGO_TERM_COLOR, name, on, pull_request (+3 more)

### Community 372 - "Differential fuzzing"
Cohesion: 0.40
Nodes (4): Differential fuzzing, Run, The seed is an argument, What a finding is

### Community 373 - "GKL probe"
Cohesion: 0.40
Nodes (4): GKL probe, `real-x86-64.txt`, Run, Which backend a level reaches

### Community 378 - "steps"
Cohesion: 0.50
Nodes (4): jvm-format-model, name, runs-on, steps

### Community 379 - "BGZF conformance harness"
Cohesion: 0.50
Nodes (3): BGZF conformance harness, Corpus design, Run

### Community 383 - "zlib conformance harness"
Cohesion: 0.50
Nodes (3): Run, Status, zlib conformance harness

### Community 406 - "metrics-bench.rs"
Cohesion: 0.11
Nodes (13): ALLOCATOR, Bench, BINS, histogram(), main(), ROWS, MetricBean, Value (+5 more)

### Community 410 - "reheader_conformance.rs"
Cohesion: 0.60
Nodes (5): Case, cases(), every_reheader_case_is_byte_identical(), golden_text(), unhex()

## Knowledge Gaps
- **397 isolated node(s):** `NewHdr`, `Body`, `FlushReadBuffer`, `CreateHdr`, `Hdr` (+392 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 2273 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **107 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Every other operation` connect `htsjdk-rs` to `MetricsBench.java`, `CramBench`, `BamOpsBench`, `htsjdk.variant.variantcontext.VariantContext`?**
  _High betweenness centrality (0.073) - this node is a cross-community bridge._
- **Are the 2 inferred relationships involving `Bcf2Error` (e.g. with `GenotypeError` and `.from()`) actually correct?**
  _`Bcf2Error` has 2 INFERRED edges - model-reasoned connections that need verification._
- **What connects `NewHdr`, `Body`, `FlushReadBuffer` to the rest of the system?**
  _397 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `read.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.07568027210884354 - nodes in this community are weakly interconnected._
- **Why does `htsjdk-rs` connect `htsjdk-rs` to `README.md`?**
  _High betweenness centrality (0.072) - this node is a cross-community bridge._
- **Should `VariantContext` be split into smaller, more focused modules?**
  _Cohesion score 0.05738615327656423 - nodes in this community are weakly interconnected._
- **Should `Genotype` be split into smaller, more focused modules?**
  _Cohesion score 0.062037037037037036 - nodes in this community are weakly interconnected._