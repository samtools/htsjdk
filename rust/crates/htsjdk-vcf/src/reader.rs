//! Reading a whole VCF file: the header, then every line after it, through one stateful codec.
//!
//! Ported from `htsjdk.variant.vcf.VCFCodec`, `AbstractVCFCodec.parseHeaderFromLines` and
//! `htsjdk.variant.vcf.VCFHeader` at htsjdk 4.2.0, driven the way `AbstractFeatureReader` drives
//! them: `readActualHeader` consumes lines up to and including `#CHROM`, and every line after it
//! goes to `decode`.
//!
//! [`crate::header_parse::read_header_frame`] reads the frame, [`crate::record_parse::decode_line`]
//! reads one line, and [`crate::genotype_parse::parse_genotypes`] reads one genotype block. Each
//! has its own conformance suite. What this adds is the state carried **between** those calls, and
//! that state is where the surprises are, because none of it is visible in any single line.
//!
//! # The header you get back is not the header the file contains
//!
//! Two rewrites happen before a caller ever sees it, and neither is in the format:
//!
//!  * **the file's `##fileformat` line is deleted and a different one is put back.** The
//!    `VCFHeader` constructor calls `removeVCFVersionLines`, and `getMetaDataInInputOrder`
//!    prepends a synthesized line: `VCFv4.3` when the header's own version is 4.3 or later, and
//!    `VCFv4.2` otherwise. So a v4.0 file reads back claiming to be v4.2, and a file declaring the
//!    version twice reads back with neither of its own lines;
//!  * **standard INFO and FORMAT lines are replaced when they disagree with htsjdk's**, because
//!    `doOnTheFlyModifications` defaults to true. See [`crate::standard_header_lines`].
//!
//! And the repair rebuilds the header through the constructor that takes no version, re-attaching
//! it **only for 4.3 and later**. So below 4.3 the header has forgotten which version it is while
//! the codec still knows: [`VcfFile::codec_version`] and [`VcfFile::header_version`] are different
//! answers to the same question and a port that keeps one field cannot give both.
//!
//! # The line counter is shared and incremented in two places
//!
//! `lineNo` counts header lines, then one per record **parsed**. `decodeLine`'s column-count check
//! runs before `parseVCFLine`'s increment and `generateException` runs after it, so the same
//! malformed line reports two different numbers depending on which check refuses it: a short line
//! at file line 13 says "Line 12" and a bad INFO field on that same line says "line number 13".
//! A `#` line increments nothing at all, because `decodeLine` returns before reaching the counter.
//!
//! # A `#` line in the body is a silently dropped record
//!
//! `decodeLine` returns `null` for it rather than a record or a refusal. A reader that collects
//! decode results without checking loses records with nothing to show for it, which is why
//! [`VcfFile::skipped`] is a field rather than a filter.

use crate::genotype_parse::{
    parse_genotypes, DeferredVcfGenotypes, GenotypeContext, VcfGenotypeSource,
};
use crate::genotypes_context::GenotypesContext;
use crate::header::{HeaderLine, VcfHeader};
use crate::header_lines::{parse_meta_line, HeaderLineError};
use crate::header_parse::{read_header_frame, InvalidHeader, VcfVersion};
use crate::record_parse::{decode_line_with, InfoTypes, RecordError, NUM_STANDARD_FIELDS};
use crate::variant::{Value, VariantContext};

/// What a whole-file read produced.
#[derive(Debug, Clone, PartialEq)]
pub struct VcfFile {
    pub header: VcfHeader,
    /// `codec.getVersion()`: the version the file declared, which the codec keeps.
    pub codec_version: VcfVersion,
    /// `header.getVCFHeaderVersion()`: `None` below 4.3, because the repair rebuilt the header
    /// through a constructor that takes no version and only re-attached it from 4.3 up.
    pub header_version: Option<VcfVersion>,
    pub records: Vec<VariantContext>,
    /// The zero-based index each dropped `#` line would have had among the records.
    pub skipped: Vec<usize>,
}

impl VcfFile {
    /// `VCFHeader.getMetaDataInInputOrder`, which prepends a `fileformat` line of its own.
    ///
    /// The prepended line is **not** the file's. It says 4.3 when the header's own version is 4.3
    /// or later and 4.2 in every other case, including for a file that declared 4.0.
    pub fn meta_data_in_input_order(&self) -> Vec<HeaderLine> {
        let version = match self.header_version {
            Some(v) if v.is_at_least(VcfVersion::Vcf4_3) => VcfVersion::Vcf4_3,
            _ => VcfVersion::Vcf4_2,
        };
        let mut lines = vec![HeaderLine::Unstructured {
            key: version.format_string().to_string(),
            value: version.version_string().to_string(),
        }];
        lines.extend(self.header.lines.iter().cloned());
        lines
    }
}

/// A read that failed, with everything it had managed to read first.
///
/// The partial records are kept because a file that fails at its last line is not the same file as
/// one that fails at its first, and a reader that returns nothing in both cases cannot say which
/// happened.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadFailure {
    pub error: ReadError,
    pub records: Vec<VariantContext>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// Anything `readActualHeader` or `parseHeaderFromLines` refused.
    Header(InvalidHeader),
    /// A typed header line that would not parse.
    HeaderLine(HeaderLineError),
    /// Anything a data line refused.
    Record(RecordError),
}

impl ReadError {
    /// The Java class name, as a dump reports it.
    pub fn class(&self) -> &'static str {
        match self {
            ReadError::Header(_) => "htsjdk.tribble.TribbleException$InvalidHeader",
            ReadError::HeaderLine(error) => error.class(),
            ReadError::Record(error) => error.class(),
        }
    }

    pub fn message(&self) -> String {
        match self {
            ReadError::Header(error) => error.message(),
            ReadError::HeaderLine(error) => error.message(),
            ReadError::Record(error) => error.message().to_string(),
        }
    }
}

/// The header, as the codec establishes it, and the counter it leaves behind.
struct EstablishedHeader {
    header: VcfHeader,
    codec_version: VcfVersion,
    header_version: Option<VcfVersion>,
    /// `lineNo` after `readActualHeader`: one per header line, `#CHROM` included.
    line_number: usize,
}

/// `VCFCodec.readActualHeader` followed by `parseHeaderFromLines`, `repairStandardHeaderLines` and
/// the `VCFHeader` constructor, in that order.
fn establish_header(text: &str) -> Result<EstablishedHeader, ReadError> {
    let frame = read_header_frame(text).map_err(ReadError::Header)?;

    let mut lines: Vec<HeaderLine> = Vec::new();
    let mut contig_index = 0;
    for line in &frame.meta_lines {
        match parse_meta_line(line, frame.version, contig_index) {
            Ok(parsed) => {
                if matches!(parsed, HeaderLine::Contig { .. }) {
                    contig_index += 1;
                }
                lines.push(parsed);
            }
            // The one silent drop: `parseHeaderFromLines`' fallback only builds a line when the
            // text contains an '=', so a `##` line without one is discarded. Every other failure
            // is a throw upstream and a refusal here.
            Err(HeaderLineError::IllegalArgument(message))
                if message.starts_with("no '=' in header line") => {}
            Err(other) => return Err(ReadError::HeaderLine(other)),
        }
    }

    // A `LinkedHashSet`, so a line repeated exactly collapses onto its first occurrence and one
    // repeated with a different value does not.
    let mut seen = std::collections::HashSet::with_capacity(lines.len());
    let mut deduped: Vec<HeaderLine> = Vec::with_capacity(lines.len());
    for line in lines {
        if seen.insert(equality_key(&line)) {
            deduped.push(line);
        }
    }

    // `repairStandardHeaderLines`, then `removeVCFVersionLines` in the constructor it calls. The
    // repair runs first upstream, on a header that still holds the fileformat line; the order is
    // immaterial because a fileformat line is never a compound one.
    let repaired: Vec<HeaderLine> = deduped
        .iter()
        .map(crate::standard_header_lines::repair)
        .filter(|line| !is_format_string(line.key()))
        .collect();

    Ok(EstablishedHeader {
        header: VcfHeader {
            lines: repaired,
            samples: frame.samples,
        },
        codec_version: frame.version,
        // `repairStandardHeaderLines` propagates the version only from 4.3 up.
        header_version: if frame.version.is_at_least(VcfVersion::Vcf4_3) {
            Some(frame.version)
        } else {
            None
        },
        line_number: frame.meta_lines.len() + 1,
    })
}

/// `VCFHeaderVersion.isFormatString`.
fn is_format_string(key: &str) -> bool {
    key == "fileformat" || key == "format"
}

/// What `VCFHeaderLine.equals` and its overrides compare, as a key, which is what the
/// `LinkedHashSet` deduplicates by: a set rather than a scan, so a header of thousands of contig
/// lines is not a quadratic read.
///
/// Compound lines compare on ID, count, type and description and **ignore any extra tags**, so two
/// `##INFO` lines differing only in a `Source` tag are one line to htsjdk. A dedup by rendered
/// string would keep both, which is why this is spelled out rather than left to the renderer.
fn equality_key(line: &HeaderLine) -> (String, String, String) {
    match line {
        HeaderLine::Compound {
            key,
            id,
            number,
            line_type,
            description,
            ..
        } => (
            key.clone(),
            id.clone(),
            format!("{number:?}\t{line_type:?}\t{description}"),
        ),
        // Everything else compares by key and rendered value, which for these variants is the
        // whole line. The empty third part keeps it apart from any compound key.
        other => (other.key().to_string(), other.render(), String::new()),
    }
}

/// Read a whole VCF file.
///
/// The genotypes are decoded here rather than deferred. `LazyGenotypesContext` defers them
/// upstream and the deferral is observable in *when* a failure appears, not in what the record
/// holds, so a reader that decodes eagerly answers the same questions in a different order.
pub fn read_vcf(text: &str) -> Result<VcfFile, ReadFailure> {
    read_vcf_with(text, GenotypeParsing::Eager)
}

/// When a reader parses the genotype columns (decision 0048).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GenotypeParsing {
    /// At the read: a malformed genotype is refused there, and no accessor can fail.
    #[default]
    Eager,
    /// On first access, as `LazyGenotypesContext`: a record nothing looks at is never parsed, and
    /// a malformed one is refused by [`GenotypesContext::try_get`] when something does. A file
    /// whose samples are not sorted is parsed at the read anyway, as `parseVCFLine` does.
    Deferred,
}

/// [`read_vcf`], with the genotype columns parsed as `parsing` says.
///
/// Deferred, the whole file is read before anything can look, so a parse names the counter and the
/// columns of the file's last record: what htsjdk's codec holds once a `VCFFileReader` has been
/// iterated to the end.
pub fn read_vcf_with(text: &str, parsing: GenotypeParsing) -> Result<VcfFile, ReadFailure> {
    let established = match establish_header(text) {
        Ok(established) => established,
        Err(error) => {
            return Err(ReadFailure {
                error,
                records: Vec::new(),
            })
        }
    };
    let EstablishedHeader {
        header,
        codec_version,
        header_version,
        line_number,
    } = established;

    let mut records = Vec::new();
    let mut skipped = Vec::new();
    let mut body = BodyDecoder::new(&header, codec_version, line_number, parsing);
    // The body is every line after the `#CHROM` one. `read_header_frame` stops there without
    // saying where, so the count of header lines is what locates it, and that count is the same
    // number the codec left in `lineNo`.
    let mut last = None;
    for line in text.lines().skip(line_number) {
        let variant = match body.decode(line) {
            Ok(Some(variant)) => variant,
            // A `#` line: no record, no refusal, and no increment of the counter either.
            Ok(None) => {
                skipped.push(records.len());
                continue;
            }
            Err(error) => return Err(ReadFailure { error, records }),
        };
        last = Some(line);
        // Room for the file at the length of its first line, without walking it to count them: a
        // growing vector would hold each size and twice that as it moved. A page of it nothing
        // writes costs nothing.
        if records.is_empty() {
            records.reserve(text.len() / line.len().max(64));
        }
        records.push(variant);
    }
    // Deferred, the whole file was read before anything could look, so a parse names the counter
    // and the columns of the file's last record.
    if let Some(line) = last {
        body.advance(line);
    }
    drop(body);

    Ok(VcfFile {
        header,
        codec_version,
        header_version,
        records,
        skipped,
    })
}

/// The codec's state between data lines: the counter, the deferred-genotype source and what every
/// record shares. [`read_vcf_with`] and [`VcfStreamReader`] both drive it, line by line, so the two
/// read the same records.
pub(crate) struct BodyDecoder<'h> {
    header: &'h VcfHeader,
    codec_version: VcfVersion,
    line_number: usize,
    info_types: InfoTypes,
    /// One allocation for the file's sample order, shared by every record's lazy context.
    samples: std::sync::Arc<[String]>,
    /// `VCFHeader.samplesWereAlreadySorted()`, `ParsingUtils.isSorted` over the sample names in
    /// `String.compareTo` order: `parseVCFLine` decodes every record of a file whose samples are
    /// not, so its genotypes are re-encoded on write (keys sorted after `GT`, trailing missing
    /// fields trimmed) rather than copied from the line.
    samples_were_already_sorted: bool,
    source: Option<std::sync::Arc<VcfGenotypeSource>>,
    shared_contig: Option<std::sync::Arc<str>>,
    /// What a [`SiteRecord`] left undecoded needs to decode itself, made at the first one.
    site_shared: Option<std::sync::Arc<SiteShared>>,
    /// Look every raw INFO key up at the read ([`VcfStreamReader::for_encoding`]).
    check_keys: bool,
}

impl<'h> BodyDecoder<'h> {
    pub(crate) fn new(
        header: &'h VcfHeader,
        codec_version: VcfVersion,
        line_number: usize,
        parsing: GenotypeParsing,
    ) -> Self {
        let samples_were_already_sorted = header.samples.windows(2).all(|pair| {
            crate::genotype_type::compare_sample_names(&pair[0], &pair[1])
                != std::cmp::Ordering::Greater
        });
        BodyDecoder {
            header,
            codec_version,
            line_number,
            info_types: InfoTypes::new(header),
            samples: std::sync::Arc::from(header.samples.clone()),
            samples_were_already_sorted,
            // A sites-only file has no genotype block to defer, and no line for a late parse to
            // quote: without samples, the source would only copy every line for nothing.
            source: (parsing == GenotypeParsing::Deferred
                && samples_were_already_sorted
                && !header.samples.is_empty())
            .then(|| VcfGenotypeSource::new(header.clone(), codec_version)),
            shared_contig: None,
            site_shared: None,
            check_keys: false,
        }
    }

    /// `decodeLine` then `parseVCFLine` on one data line; `None` for a `#` line.
    pub(crate) fn decode(&mut self, line: &str) -> Result<Option<VariantContext>, ReadError> {
        Ok(self.decode_site(line, false)?.map(|(variant, _)| variant))
    }

    /// [`Self::decode`], INFO kept as its text where `raw_info` asks and the text allows, which
    /// the second answer says.
    pub(crate) fn decode_site(
        &mut self,
        line: &str,
        raw_info: bool,
    ) -> Result<Option<(VariantContext, bool)>, ReadError> {
        let header = self.header;
        let decode = if raw_info {
            crate::record_parse::decode_line_raw_info
        } else {
            decode_line_with
        };
        let decoded = match decode(
            line,
            header,
            &self.info_types,
            self.line_number,
            self.codec_version,
        )
        .map_err(ReadError::Record)?
        {
            Some(decoded) => decoded,
            None => return Ok(None),
        };
        // `parseVCFLine` incremented on entry, which is why every field-level message on this line
        // carries a number one higher than the column check would have reported for it.
        self.line_number += 1;

        let mut variant = decoded.variant;
        match (decoded.genotype_block, &self.source) {
            (None, _) => {}
            // Parsed when something first looks (decision 0048).
            (Some(block), Some(source)) => {
                let contig = match &self.shared_contig {
                    Some(contig) if **contig == *variant.contig => std::sync::Arc::clone(contig),
                    _ => std::sync::Arc::<str>::from(variant.contig.as_str()),
                };
                self.shared_contig = Some(std::sync::Arc::clone(&contig));
                let parser = DeferredVcfGenotypes::on_shared_contig(
                    source,
                    variant.alleles.clone(),
                    contig,
                    variant.start,
                );
                variant.genotypes =
                    GenotypesContext::deferred_vcf(block, self.samples.clone(), parser);
            }
            (Some(block), None) => {
                let context = GenotypeContext {
                    line,
                    header,
                    version: self.codec_version,
                    contig: &variant.contig,
                    pos: variant.start,
                    line_number: self.line_number,
                };
                // The parsed genotypes AND the text they came from: an untouched record is written
                // from the text, which is `LazyGenotypesContext` (#222). Parsing here rather than
                // on first access keeps the refusal a malformed genotype produces at the read,
                // where every caller of this function already expects it.
                let genotypes = parse_genotypes(&block, &variant.alleles, &context)
                    .map_err(ReadError::Record)?;
                variant.genotypes = GenotypesContext::lazy(genotypes, block, self.samples.clone());
                if !self.samples_were_already_sorted {
                    variant.genotypes.decode();
                }
            }
        }
        Ok(Some((variant, decoded.info_kept)))
    }

    /// `line` as a [`SiteRecord`] left undecoded, when [`crate::record_parse::raw_site`] proves
    /// decoding it would refuse nothing and encoding it would give its site columns back, and its
    /// genotypes would be deferred anyway; counted as the decode counts it.
    fn raw_site(&mut self, buffer: &mut String, len: usize) -> Option<SiteRecord> {
        let line = &buffer[..len];
        let samples = !self.header.samples.is_empty();
        if samples && self.source.is_none() {
            return None;
        }
        let expected = NUM_STANDARD_FIELDS + usize::from(samples);
        let site = crate::record_parse::raw_site(
            line,
            expected,
            &self.info_types,
            self.check_keys,
            self.codec_version,
        )?;
        self.line_number += 1;
        self.advance(line);
        let shared = self.site_shared.get_or_insert_with(|| {
            std::sync::Arc::new(SiteShared {
                header: self.header.clone(),
                info_types: self.info_types.clone(),
                codec_version: self.codec_version,
                samples: self.samples.clone(),
                source: self.source.clone(),
            })
        });
        Some(SiteRecord {
            line: take_line(buffer, len),
            cols: site.cols,
            info_kept: site.info_kept,
            info_declared: site.info_declared,
            qual: site.qual,
            start: site.start,
            stop: site.stop,
            variant: None,
            filters: None,
            puts: Vec::new(),
            shared: Some(std::sync::Arc::clone(shared)),
        })
    }

    /// A line passed over undecoded still counts, so later refusals name the lines they would.
    pub(crate) fn skip(&mut self) {
        self.line_number += 1;
    }

    /// The codec has decoded `line`: what a deferred parse from now on names.
    pub(crate) fn advance(&self, line: &str) {
        if let Some(source) = &self.source {
            source.advance(self.line_number, line);
        }
    }
}

/// Why a [`VcfStreamReader`] stopped.
#[derive(Debug)]
pub enum StreamError {
    /// The input could not be read, or a line of it is not UTF-8.
    Io(std::io::Error),
    /// What [`read_vcf_with`] would have refused.
    Read(ReadError),
}

impl From<std::io::Error> for StreamError {
    fn from(error: std::io::Error) -> Self {
        StreamError::Io(error)
    }
}

/// A VCF read a record at a time from any [`std::io::BufRead`], for a file too big to hold: the
/// header is read by [`VcfStreamReader::new`], then [`VcfStreamReader::records`] yields what
/// [`read_vcf_with`] would have put in [`VcfFile::records`], one by one, with the same codec state.
///
/// A `.vcf.gz` is a `BgzfReader` of the file with `set_read_through(true)`: htsjdk's whole-file
/// read inflates it with `GZIPInputStream`, which reads through empty blocks. `#` lines in the body are skipped, as
/// [`VcfFile::skipped`] records them. The one difference is deliberate: a deferred genotype parse
/// names the counter and columns of the latest record read rather than the file's last, which is
/// what htsjdk's codec holds while a `VCFFileReader` is iterated.
pub struct VcfStreamReader<R> {
    input: R,
    header: VcfHeader,
    codec_version: VcfVersion,
    header_version: Option<VcfVersion>,
    line_number: usize,
    parsing: GenotypeParsing,
    lossy: bool,
    for_encoding: bool,
}

impl<R: std::io::BufRead> VcfStreamReader<R> {
    /// Reads the header: every `##` line and the `#CHROM` line after them.
    pub fn new(mut input: R, parsing: GenotypeParsing) -> Result<Self, StreamError> {
        let mut text = String::new();
        loop {
            let at = text.len();
            if input.read_line(&mut text)? == 0 || !text[at..].starts_with("##") {
                break;
            }
        }
        let established = establish_header(&text).map_err(StreamError::Read)?;
        Ok(VcfStreamReader {
            input,
            header: established.header,
            codec_version: established.codec_version,
            header_version: established.header_version,
            line_number: established.line_number,
            parsing,
            lossy: false,
            for_encoding: false,
        })
    }

    /// The records of a file whose header was read elsewhere: `file` is what [`read_vcf`] made of
    /// the header's `header_lines` lines (every `##` line and `#CHROM`), and `input` is at the
    /// first line after them. Its records are counted from there, as [`Self::new`] counts them.
    pub fn with_header(
        input: R,
        file: &VcfFile,
        header_lines: usize,
        parsing: GenotypeParsing,
    ) -> Self {
        VcfStreamReader {
            input,
            header: file.header.clone(),
            codec_version: file.codec_version,
            header_version: file.header_version,
            line_number: header_lines,
            parsing,
            lossy: false,
            for_encoding: false,
        }
    }

    /// Reads the record lines as `String::from_utf8_lossy` does, for a plain text file read the
    /// way a reader of its decoded characters would, where the default refuses a line that is
    /// not UTF-8 ("stream did not contain valid UTF-8").
    pub fn lossy(mut self) -> Self {
        self.lossy = true;
        self
    }

    /// For site records that will be encoded: each raw INFO key is looked up at the read, which an
    /// encoder whose header declares the same INFO ids then need not repeat. A reader that only
    /// reads should not pay for it.
    pub fn for_encoding(mut self) -> Self {
        self.for_encoding = true;
        self
    }

    pub fn header(&self) -> &VcfHeader {
        &self.header
    }

    /// [`VcfFile::codec_version`].
    pub fn codec_version(&self) -> VcfVersion {
        self.codec_version
    }

    /// The codec's line counter once the header is read.
    pub(crate) fn line_number(&self) -> usize {
        self.line_number
    }

    /// [`VcfFile::header_version`].
    pub fn header_version(&self) -> Option<VcfVersion> {
        self.header_version
    }

    /// The records, read as they are asked for. The first error ends the iteration.
    pub fn records(&mut self) -> VcfRecords<'_, R> {
        let mut body = BodyDecoder::new(
            &self.header,
            self.codec_version,
            self.line_number,
            self.parsing,
        );
        body.check_keys = self.for_encoding;
        VcfRecords {
            input: &mut self.input,
            body,
            line: String::new(),
            bytes: self.lossy.then(Vec::new),
            done: false,
            skip: None,
        }
    }

    /// [`Self::records`] as [`SiteRecord`]s, whose INFO stays text when re-encoding would give
    /// that text back: a tool that reads few INFO keys and writes the record pays for neither
    /// building the attributes nor formatting them ([`crate::encoder::VcfEncoder::encode_site_into`]).
    pub fn site_records(&mut self) -> VcfSiteRecords<'_, R> {
        VcfSiteRecords(self.records())
    }
}

/// A record as [`VcfStreamReader::site_records`] yields it: the line, decoded only when asked.
///
/// A line the read proves (see `record_parse::raw_site`) is not decoded at all: its site is
/// read from the text ([`Self::contig`], [`Self::start`], [`Self::stop`], [`Self::info_value`]),
/// FILTER and INFO can be changed without decoding ([`Self::set_filters`], [`Self::put_info`]),
/// and an encoder writes its columns as read. [`Self::variant`] decodes it, into what
/// [`VcfStreamReader::records`] would have given, except that INFO stays text when re-encoding
/// would give that text back: `attributes` then holds only what was put, which an encoder
/// merges into the text by key (an attribute replacing the text's value, `Value::Bool(false)`
/// removing it). Any other line is decoded at the read, as [`VcfStreamReader::records`] does.
#[derive(Debug, Clone)]
pub struct SiteRecord {
    line: String,
    /// Where each of the eight site columns ends in `line`.
    cols: [u32; NUM_STANDARD_FIELDS],
    info_kept: bool,
    /// Every key of the kept INFO is declared in the header it was read with.
    info_declared: bool,
    qual: crate::record_parse::QualText,
    start: i64,
    stop: i64,
    // Boxed: the record is moved through the iterators, and is rarely decoded.
    variant: Option<Box<VariantContext>>,
    /// FILTER set before the record was decoded.
    filters: Option<Option<Vec<String>>>,
    /// INFO put before the record was decoded.
    puts: Vec<(String, Value)>,
    shared: Option<std::sync::Arc<SiteShared>>,
}

/// What every undecoded [`SiteRecord`] of one reader shares to decode itself.
#[derive(Debug)]
pub(crate) struct SiteShared {
    header: VcfHeader,
    info_types: InfoTypes,
    codec_version: VcfVersion,
    samples: std::sync::Arc<[String]>,
    source: Option<std::sync::Arc<VcfGenotypeSource>>,
}

impl SiteRecord {
    /// A record decoded at the read.
    fn decoded_at_read(line: String, variant: VariantContext, info_kept: bool) -> Self {
        let mut tokens = [""; NUM_STANDARD_FIELDS + 1];
        // A decoded line has its eight columns; INFO is only read back when it was kept.
        let count = crate::record_parse::split_into(&line, '\t', &mut tokens, true);
        let mut cols = [0u32; NUM_STANDARD_FIELDS];
        for (end, column) in cols
            .iter_mut()
            .zip(&tokens[..count.min(NUM_STANDARD_FIELDS)])
        {
            *end = (column.as_ptr() as usize - line.as_ptr() as usize + column.len()) as u32;
        }
        SiteRecord {
            line,
            cols,
            info_kept,
            info_declared: false,
            qual: crate::record_parse::QualText::AsIs,
            start: variant.start,
            stop: variant.stop,
            variant: Some(Box::new(variant)),
            filters: None,
            puts: Vec::new(),
            shared: None,
        }
    }

    fn column(&self, index: usize) -> &str {
        let from = match index {
            0 => 0,
            _ => self.cols[index - 1] as usize + 1,
        };
        &self.line[from..self.cols[index] as usize]
    }

    pub(crate) fn line(&self) -> &str {
        &self.line
    }

    pub(crate) fn cols(&self) -> &[u32; NUM_STANDARD_FIELDS] {
        &self.cols
    }

    pub(crate) fn qual_text(&self) -> crate::record_parse::QualText {
        self.qual
    }

    pub(crate) fn info_kept(&self) -> bool {
        self.info_kept
    }

    /// The INFO types of the header that declares every key of the kept INFO, when one does.
    pub(crate) fn declared_by(&self) -> Option<&crate::record_parse::InfoTypes> {
        let shared = self.shared.as_ref().filter(|_| self.info_declared)?;
        Some(&shared.info_types)
    }

    pub(crate) fn puts(&self) -> &[(String, Value)] {
        &self.puts
    }

    pub(crate) fn set_filters_value(&self) -> Option<&Option<Vec<String>>> {
        self.filters.as_ref()
    }

    /// The decoded record, if something has decoded it.
    pub fn decoded(&self) -> Option<&VariantContext> {
        self.variant.as_deref()
    }

    /// INFO as text, when it was kept so.
    pub(crate) fn kept_info(&self) -> Option<&str> {
        self.info_kept.then(|| self.column(7))
    }

    /// CHROM.
    pub fn contig(&self) -> &str {
        match &self.variant {
            Some(variant) => &variant.contig,
            None => self.column(0),
        }
    }

    /// ID.
    pub fn id(&self) -> &str {
        match &self.variant {
            Some(variant) => &variant.id,
            None => self.column(2),
        }
    }

    /// REF then each ALT, as their alleles display: what `SplitVcfs` and the like type a site by.
    pub fn allele_texts(&self) -> Vec<std::borrow::Cow<'_, str>> {
        match &self.variant {
            Some(variant) => variant.alleles.iter().map(|a| a.display_str()).collect(),
            None => {
                let alts = self.column(4);
                let alts = (alts != ".").then(|| alts.split(','));
                std::iter::once(self.column(3))
                    .chain(alts.into_iter().flatten())
                    .map(std::borrow::Cow::Borrowed)
                    .collect()
            }
        }
    }

    /// POS.
    pub fn start(&self) -> i64 {
        self.variant.as_ref().map_or(self.start, |v| v.start)
    }

    /// The stop: `END` when INFO has one, else the last base of REF.
    pub fn stop(&self) -> i64 {
        self.variant.as_ref().map_or(self.stop, |v| v.stop)
    }

    /// The value an INFO key has: put since the read, else in the text, else `None`.
    pub fn info_value(&self, key: &str) -> Option<Value> {
        let put = match &self.variant {
            Some(variant) => &variant.attributes,
            None => &self.puts,
        };
        if let Some((_, value)) = put.iter().rev().find(|(k, _)| k == key) {
            return (!matches!(value, Value::Bool(false))).then(|| value.clone());
        }
        let raw = crate::record_parse::raw_info_value(self.kept_info()?, key)?;
        // A canonical text has no empty value, so "" is a bare key.
        Some(if raw.is_empty() {
            Value::Bool(true)
        } else if raw.contains(',') {
            Value::List(raw.split(',').map(|p| Value::Str(p.to_string())).collect())
        } else {
            Value::Str(raw.to_string())
        })
    }

    /// Sets FILTER, as `variant().filters = filters` does, without decoding the record.
    pub fn set_filters(&mut self, filters: Option<Vec<String>>) {
        match &mut self.variant {
            Some(variant) => variant.filters = filters,
            None => self.filters = Some(filters),
        }
    }

    /// Puts an INFO attribute, as `parseInfo`'s map is put to, without decoding the record.
    pub fn put_info(&mut self, key: &str, value: Value) {
        let attributes = match &mut self.variant {
            Some(variant) => &mut variant.attributes,
            None => &mut self.puts,
        };
        crate::record_parse::put(attributes, key.to_string(), value);
    }

    /// The record, decoded now if it was not at the read.
    pub fn variant(&mut self) -> &mut VariantContext {
        if self.variant.is_none() {
            let shared = self
                .shared
                .take()
                .expect("an undecoded record keeps what decodes it");
            let decoded = crate::record_parse::decode_line_raw_info(
                &self.line,
                &shared.header,
                &shared.info_types,
                0,
                shared.codec_version,
            )
            .ok()
            .flatten()
            .expect("the read proved the line decodes");
            let mut variant = decoded.variant;
            if let Some(block) = decoded.genotype_block {
                let source = shared
                    .source
                    .as_ref()
                    .expect("a genotyped line is left undecoded only for a deferred source");
                let parser = DeferredVcfGenotypes::on_shared_contig(
                    source,
                    variant.alleles.clone(),
                    std::sync::Arc::from(variant.contig.as_str()),
                    variant.start,
                );
                variant.genotypes =
                    GenotypesContext::deferred_vcf(block, shared.samples.clone(), parser);
            }
            if let Some(filters) = self.filters.take() {
                variant.filters = filters;
            }
            // The text left no attribute, so the puts are all there are.
            variant.attributes = std::mem::take(&mut self.puts);
            self.variant = Some(Box::new(variant));
        }
        self.variant.as_mut().expect("decoded just above")
    }

    /// The record with its INFO decoded too: what [`VcfStreamReader::records`] would have given,
    /// with whatever was set and put since the read on top.
    pub fn into_variant(mut self) -> VariantContext {
        self.variant();
        let kept = self.info_kept.then(|| self.column(7).to_string());
        let mut variant = *self.variant.take().expect("decoded just above");
        if let Some(raw) = kept {
            let added = std::mem::replace(
                &mut variant.attributes,
                crate::record_parse::raw_info_attributes(&raw),
            );
            for (key, value) in added {
                crate::record_parse::put(&mut variant.attributes, key, value);
            }
        }
        variant
    }
}

/// The iterator [`VcfStreamReader::site_records`] answers.
pub struct VcfSiteRecords<'a, R>(VcfRecords<'a, R>);

impl<'a, R> VcfSiteRecords<'a, R> {
    /// [`VcfRecords::skipping`].
    pub fn skipping(self, skip: impl FnMut(&str) -> bool + 'a) -> Self {
        VcfSiteRecords(self.0.skipping(skip))
    }
}

impl<R: std::io::BufRead> Iterator for VcfSiteRecords<'_, R> {
    type Item = Result<SiteRecord, StreamError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next_site(true).map(|next| {
            next.map(|next| match next {
                Next::Site(site) => site,
                Next::Variant(_) => unreachable!("sites are not asked for as records"),
            })
        })
    }
}

/// The iterator [`VcfStreamReader::records`] answers.
pub struct VcfRecords<'a, R> {
    input: &'a mut R,
    body: BodyDecoder<'a>,
    line: String,
    /// The raw line of a lossy read.
    bytes: Option<Vec<u8>>,
    done: bool,
    skip: Option<Skip<'a>>,
}

/// Which data lines [`VcfRecords::skipping`] passes over.
type Skip<'a> = Box<dyn FnMut(&str) -> bool + 'a>;

impl<'a, R> VcfRecords<'a, R> {
    /// The same records, less those whose data line `skip` answers `true` for: those are never
    /// decoded, so a malformed one is not refused, but they are counted, so the line numbers of
    /// later refusals do not move. `#` lines are not offered to `skip`.
    pub fn skipping(mut self, skip: impl FnMut(&str) -> bool + 'a) -> Self {
        self.skip = Some(Box::new(skip));
        self
    }
}

impl<R: std::io::BufRead> Iterator for VcfRecords<'_, R> {
    type Item = Result<VariantContext, StreamError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_site(false).map(|next| {
            next.map(|next| match next {
                Next::Variant(variant) => variant,
                Next::Site(_) => unreachable!("records are not asked for as sites"),
            })
        })
    }
}

/// `read_line`, with what is not UTF-8 replaced as `String::from_utf8_lossy` replaces it.
fn read_line_lossy(
    input: &mut impl std::io::BufRead,
    bytes: &mut Vec<u8>,
    line: &mut String,
) -> std::io::Result<usize> {
    bytes.clear();
    let read = input.read_until(b'\n', bytes)?;
    line.push_str(&String::from_utf8_lossy(bytes));
    Ok(read)
}

/// The read buffer's line, handed over rather than copied; the buffer starts again at about its
/// size, so a site record keeps little more than its line.
fn take_line(buffer: &mut String, len: usize) -> String {
    let mut line = std::mem::replace(buffer, String::with_capacity(len + len / 4 + 64));
    line.truncate(len);
    line
}

/// What [`VcfRecords::next_site`] read: a record, or a site record when asked for those.
enum Next {
    Variant(VariantContext),
    Site(SiteRecord),
}

impl<R: std::io::BufRead> VcfRecords<'_, R> {
    fn next_site(&mut self, sites: bool) -> Option<Result<Next, StreamError>> {
        while !self.done {
            self.line.clear();
            let read = match &mut self.bytes {
                None => self.input.read_line(&mut self.line),
                Some(bytes) => read_line_lossy(&mut *self.input, bytes, &mut self.line),
            };
            match read {
                Ok(0) => self.done = true,
                Ok(_) => {
                    // `str::lines`: a `\n` or a `\r\n` ends a line; a lone `\r` at the end stays.
                    let len = match self.line.strip_suffix('\n') {
                        Some(line) => line.strip_suffix('\r').unwrap_or(line),
                        None => &self.line,
                    }
                    .len();
                    let line = &self.line[..len];
                    if !line.starts_with('#') && self.skip.as_mut().is_some_and(|skip| skip(line)) {
                        self.body.skip();
                        continue;
                    }
                    if sites {
                        if let Some(site) = self.body.raw_site(&mut self.line, len) {
                            return Some(Ok(Next::Site(site)));
                        }
                    }
                    let line = &self.line[..len];
                    match self.body.decode_site(line, sites) {
                        Ok(None) => continue,
                        Ok(Some((variant, info_kept))) => {
                            self.body.advance(line);
                            return Some(Ok(if sites {
                                let line = take_line(&mut self.line, len);
                                Next::Site(SiteRecord::decoded_at_read(line, variant, info_kept))
                            } else {
                                Next::Variant(variant)
                            }));
                        }
                        Err(error) => {
                            self.done = true;
                            return Some(Err(StreamError::Read(error)));
                        }
                    }
                }
                Err(error) => {
                    self.done = true;
                    return Some(Err(StreamError::Io(error)));
                }
            }
        }
        None
    }
}

/// The site columns as the splitter left them, which the genotype layer needs only because one of
/// its messages quotes them.
#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "##fileformat=VCFv4.2\n\
                          ##INFO=<ID=DP,Number=1,Type=Integer,Description=\"Depth\">\n\
                          #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\n";

    /// The dedup is `VCFHeaderLine.equals`: a compound line repeated with only an extra tag is one
    /// line, the first; one with another description is two; a contig repeated exactly is one.
    #[test]
    fn repeated_header_lines_collapse_as_htsjdk_compares_them() {
        let text = "##fileformat=VCFv4.2\n\
                    ##INFO=<ID=DP,Number=1,Type=Integer,Description=\"Depth\">\n\
                    ##INFO=<ID=DP,Number=1,Type=Integer,Description=\"Depth\",Source=\"x\">\n\
                    ##INFO=<ID=DP,Number=1,Type=Integer,Description=\"Other\">\n\
                    ##contig=<ID=1,length=10>\n\
                    ##contig=<ID=1,length=10>\n\
                    #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\n";
        let lines: Vec<String> = read_vcf(text)
            .unwrap()
            .header
            .lines
            .iter()
            .map(HeaderLine::render)
            .collect();
        assert_eq!(
            lines,
            [
                "INFO=<ID=DP,Number=1,Type=Integer,Description=\"Depth\">",
                "INFO=<ID=DP,Number=1,Type=Integer,Description=\"Other\">",
                "contig=<ID=1,length=10>",
            ]
        );
    }

    /// A two-sample file with the samples in the given order, one record whose FORMAT keys are
    /// not sorted after `GT`.
    fn two_samples(first: &str, second: &str) -> String {
        format!(
            "##fileformat=VCFv4.2\n\
             ##FORMAT=<ID=GT,Number=1,Type=String,Description=\"Genotype\">\n\
             ##FORMAT=<ID=DP,Number=1,Type=Integer,Description=\"Depth\">\n\
             ##FORMAT=<ID=AD,Number=R,Type=Integer,Description=\"Allelic depths\">\n\
             #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\t{first}\t{second}\n\
             chr1\t100\t.\tA\tT\t50\tPASS\t.\tGT:DP:AD\t0/1:10:5,5\t1/1:8:0,8\n"
        )
    }

    #[test]
    fn sorted_samples_keep_the_genotype_text() {
        let file = read_vcf(&two_samples("alpha", "beta")).expect("the fixture reads");
        assert_eq!(
            file.records[0].genotypes.unparsed(),
            Some("GT:DP:AD\t0/1:10:5,5\t1/1:8:0,8")
        );
    }

    #[test]
    fn unsorted_samples_decode_every_record_as_the_codec_does() {
        // `parseVCFLine`: `if (!header.samplesWereAlreadySorted()) lazy.decode();`, so the
        // writer re-encodes the block instead of copying it.
        let file = read_vcf(&two_samples("beta", "alpha")).expect("the fixture reads");
        assert_eq!(file.records[0].genotypes.unparsed(), None);
    }

    #[test]
    fn sample_order_is_string_compare_to_and_not_byte_order() {
        // U+FF61 is one UTF-16 unit, U+1F600 two surrogates starting at 0xD83D: Java orders the
        // surrogate first, UTF-8 bytes (0xEF.. against 0xF0..) the other way round.
        let file = read_vcf(&two_samples("\u{1F600}", "\u{FF61}")).expect("the fixture reads");
        assert!(file.records[0].genotypes.unparsed().is_some());
        let file = read_vcf(&two_samples("\u{FF61}", "\u{1F600}")).expect("the fixture reads");
        assert_eq!(file.records[0].genotypes.unparsed(), None);
    }

    #[test]
    fn a_file_is_its_header_then_one_record_per_line() {
        let file = read_vcf(&format!(
            "{HEADER}chr1\t100\t.\tA\tT\t50\tPASS\tDP=10\nchr1\t200\t.\tC\tG\t50\tPASS\tDP=20\n"
        ))
        .expect("the fixture reads");
        assert_eq!(file.records.len(), 2);
        assert_eq!(file.records[1].start, 200);
    }

    /// The dropped record has no other trace, which is the reason `skipped` exists.
    #[test]
    fn a_hash_line_in_the_body_is_dropped_without_a_refusal() {
        let file = read_vcf(&format!(
            "{HEADER}chr1\t100\t.\tA\tT\t50\tPASS\tDP=10\n# a comment\nchr1\t200\t.\tC\tG\t50\tPASS\tDP=20\n"
        ))
        .expect("the fixture reads");
        assert_eq!(file.records.len(), 2);
        assert_eq!(file.skipped, vec![1]);
    }

    /// Three header lines, so the first data line is file line 4 and the column check reports 3.
    #[test]
    fn the_column_check_reports_the_line_before_the_one_that_failed() {
        let failure =
            read_vcf(&format!("{HEADER}chr1\t100\t.\tA\tT\t50\tPASS\n")).expect_err("too few");
        assert!(
            failure.error.message().starts_with("Line 3: "),
            "{}",
            failure.error.message()
        );
        assert!(failure.records.is_empty());
    }

    /// The same line, refused by a check that runs after the increment, reports 4.
    #[test]
    fn a_field_level_refusal_on_that_line_reports_the_line_itself() {
        let failure = read_vcf(&format!("{HEADER}chr1\t100\t.\tA\tT\t50\tPASS\tDP=1 0\n"))
            .expect_err("space");
        assert!(
            failure
                .error
                .message()
                .contains("at approximately line number 4:"),
            "{}",
            failure.error.message()
        );
    }

    #[test]
    fn the_records_read_before_a_refusal_are_kept() {
        let failure = read_vcf(&format!(
            "{HEADER}chr1\t100\t.\tA\tT\t50\tPASS\tDP=10\nchr1\t200\t.\tC\tG\t50\tPASS\n"
        ))
        .expect_err("the second line is short");
        assert_eq!(failure.records.len(), 1);
    }

    /// Below 4.3 the header has forgotten its version and the codec has not.
    #[test]
    fn the_two_versions_disagree_below_four_three() {
        let file = read_vcf(HEADER).expect("a header-only file reads");
        assert_eq!(file.codec_version, VcfVersion::Vcf4_2);
        assert_eq!(file.header_version, None);
    }

    /// A v4.0 file reads back declaring v4.2, because the line it declared was deleted.
    #[test]
    fn the_fileformat_line_handed_back_is_not_the_file_s() {
        let text = "##fileformat=VCFv4.0\n#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\n";
        let file = read_vcf(text).expect("a v4.0 file reads");
        assert_eq!(file.codec_version, VcfVersion::Vcf4_0);
        assert_eq!(
            file.meta_data_in_input_order()[0].render(),
            "fileformat=VCFv4.2"
        );
        assert!(
            !file.header.lines.iter().any(|l| l.key() == "fileformat"),
            "the file's own line is removed from the stored metadata"
        );
    }

    /// The same data line, two files, two meanings.
    #[test]
    fn a_percent_escape_is_decoded_only_from_four_three() {
        let body = "chr1\t100\t.\tA\tT\t50\tPASS\tDP=%341\n";
        let head = |version| {
            format!(
                "##fileformat={version}\n\
                 ##INFO=<ID=DP,Number=1,Type=String,Description=\"Depth\">\n\
                 #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\n"
            )
        };
        let at42 = read_vcf(&format!("{}{body}", head("VCFv4.2"))).expect("4.2 reads");
        let at43 = read_vcf(&format!("{}{body}", head("VCFv4.3"))).expect("4.3 reads");
        assert_eq!(at42.records[0].attributes[0].1.format().unwrap(), "%341");
        assert_eq!(at43.records[0].attributes[0].1.format().unwrap(), "41");
    }
}
