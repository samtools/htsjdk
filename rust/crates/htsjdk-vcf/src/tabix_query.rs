//! A tabix-indexed `.vcf.gz` queried as `AbstractFeatureReader.getFeatureReader(path,
//! new VCFCodec(), true).query(chr, start, end)` of htsjdk 5.0.0, which is `TabixFeatureReader`.
//!
//! The header is read from the start of the file. A query is `TabixReader.query(tid, start - 1,
//! end)`, whose lines the codec decodes, and `FeatureIterator`'s own filter over the records:
//! one that starts past `end` ends the query, one that ends at or before `start - 1` is skipped.
//! A contig the index does not name answers nothing. Lines are Latin-1, as `TabixReader` builds
//! them. Suite `tabix-query`.

use std::io::{Read, Seek};

use htsjdk_bgzf::BgzfReader;
use htsjdk_tribble::tabix_reader::{latin1, TabixLines, TabixReadError, TabixReader};

use crate::header::VcfHeader;
use crate::header_parse::VcfVersion;
use crate::reader::{BodyDecoder, GenotypeParsing, ReadError, StreamError, VcfStreamReader};
use crate::variant::VariantContext;

/// Why a query stopped.
#[derive(Debug)]
pub enum QueryError {
    /// The index or a line's interval: `TabixReader`'s refusals, thrown as they are.
    Tabix(TabixReadError),
    /// The codec refused a line.
    Read(ReadError),
}

/// A `.vcf.gz` opened with its `.tbi`.
pub struct VcfTabixReader<S: Read> {
    tabix: TabixReader<S>,
    header: VcfHeader,
    codec_version: VcfVersion,
    line_number: usize,
    parsing: GenotypeParsing,
}

impl<S: Read + Seek> VcfTabixReader<S> {
    /// Reads the header from the start of `input`, then the `.tbi` (its bytes as on disk).
    pub fn new(
        mut input: BgzfReader<S>,
        tbi: &[u8],
        parsing: GenotypeParsing,
    ) -> Result<Self, StreamError> {
        let stream = VcfStreamReader::new(&mut input, parsing)?;
        let (header, codec_version, line_number) = (
            stream.header().clone(),
            stream.codec_version(),
            stream.line_number(),
        );
        drop(stream);
        let tabix = TabixReader::new(input, tbi).map_err(|e| {
            StreamError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        })?;
        Ok(Self {
            tabix,
            header,
            codec_version,
            line_number,
            parsing,
        })
    }

    pub fn header(&self) -> &VcfHeader {
        &self.header
    }

    /// `query(chr, start, end)`, 1-based and closed.
    pub fn query(&mut self, chr: &str, start: i32, end: i32) -> VcfQuery<'_, S> {
        // `getSequenceNames().contains(chr)`, else an `EmptyIterator`; the tid is then known.
        let known = self.tabix.chr2tid(chr) >= 0;
        // shortcut: each query's codec starts its line counter after the header, where htsjdk's
        // one codec keeps counting across queries; only a refusal's line number can differ.
        let body = BodyDecoder::new(
            &self.header,
            self.codec_version,
            self.line_number,
            self.parsing,
        );
        let lines = self.tabix.query_name(chr, start.wrapping_sub(1), end);
        VcfQuery {
            lines: known.then_some(lines),
            body,
            start: start.wrapping_sub(1) as i64,
            end: end as i64,
            done: false,
        }
    }
}

/// The records of one query.
pub struct VcfQuery<'a, S: Read> {
    lines: Option<TabixLines<'a, S>>,
    body: BodyDecoder<'a>,
    start: i64,
    end: i64,
    done: bool,
}

impl<S: Read + Seek> VcfQuery<'_, S> {
    /// `FeatureIterator.readNextRecord`.
    fn advance(&mut self) -> Result<Option<VariantContext>, QueryError> {
        let Some(lines) = self.lines.as_mut() else {
            return Ok(None);
        };
        for line in lines {
            let line = latin1(&line.map_err(QueryError::Tabix)?);
            let Some(variant) = self.body.decode(&line).map_err(QueryError::Read)? else {
                continue;
            };
            self.body.advance(&line);
            if variant.start > self.end {
                return Ok(None);
            }
            if variant.stop <= self.start {
                continue;
            }
            return Ok(Some(variant));
        }
        Ok(None)
    }
}

impl<S: Read + Seek> Iterator for VcfQuery<'_, S> {
    type Item = Result<VariantContext, QueryError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let item = self.advance().transpose();
        if !matches!(item, Some(Ok(_))) {
            self.done = true;
        }
        item
    }
}
