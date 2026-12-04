//! Port of htsjdk's VCF support.
//!
//! Ported from htsjdk 4.2.0 `htsjdk.variant.vcf` and
//! `htsjdk.variant.variantcontext.writer`.

pub mod allele;
pub mod attributes;
pub mod bcf2;
pub mod chromosome_counts;
pub mod comparator;
pub mod encoder;
pub mod genotype_likelihoods;
pub mod genotype_parse;
pub mod genotype_type;
pub mod genotypes_context;
pub mod gz_writer;
pub mod header;
pub mod header_lines;
pub mod header_parse;
pub mod indexed_writer;
pub mod jformat;
pub mod merge;
pub mod reader;
pub mod record_parse;
pub mod standard_header_lines;
pub mod tabix_query;
pub mod text_transformer;
pub mod variant;
pub mod vcf_file;

pub use header::{Cardinality, HeaderLine, LineType, VcfHeader};
