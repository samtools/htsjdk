//! Encoding a variant as a VCF data line.
//!
//! Ported from `htsjdk.variant.vcf.VCFEncoder` at htsjdk 4.2.0.
//!
//! Two orderings decide the bytes, and neither is stated in the VCF specification:
//!
//!   * **INFO** is written from `new TreeMap<>()`, so the keys come out in ASCII order of the
//!     key, discarding whatever order the caller set them in.
//!   * **FILTER** is written from `ParsingUtils.sortList`, so the filters are sorted too.
//!
//! Taken with the two already recorded, that makes four distinct ordering rules in one library:
//! SAM header attributes keep insertion order (decision 0009); VCF header lines sort by the
//! rendered text of the whole line (decision 0016); VCF INFO sorts by key alone; and the FORMAT
//! column sorts, except for `GT` which is prepended after the sort. A port that picked one
//! convention and applied it throughout would be wrong three times out of four, and every one
//! of those wrongs produces a file that reads back correctly.
//!
//! The third thing worth knowing is the **trailing-field trim**. Per sample, trailing fields
//! whose value is entirely `.` and `,` are removed, so two samples on the same record can end
//! up with different numbers of colons. `isMissingValue` counts those two characters and
//! compares to the length, which also makes the *empty string* a missing value.

use std::borrow::Cow;
use std::collections::HashSet;

use crate::allele::Allele;
use crate::header::{HeaderLine, VcfHeader};
use crate::reader::SiteRecord;
use crate::record_parse::{IdSet, QualText};
use crate::variant::{Genotype, Value, VariantContext};

/// Missing-from-header handling, mirroring `allowMissingFieldsInHeader`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MissingFields {
    /// `allowMissingFieldsInHeader = false`, htsjdk's default: refuse.
    #[default]
    Refuse,
    Allow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// `fieldIsMissingFromHeaderError`.
    MissingFromHeader {
        key: String,
        field: &'static str,
        contig: String,
        start: i64,
    },
    /// A genotype's allele is not one of the record's alleles, so it has no GT index.
    AlleleNotInVariant(String),
    /// `"GTs cannot be missing for some samples if they are available for others in the record"`.
    UnavailableGenotype(String),
    /// A deferred genotype block that did not parse when the encoder needed it (decision 0048).
    Genotypes(crate::genotypes_context::GenotypeError),
}

/// What [`VcfEncoder`] looks up in its header for every record: the INFO, FORMAT and FILTER ids
/// the header declares, and whether no sample is named twice. Collected once: the per-key checks
/// used to scan every header line, `##contig` included, for every key of every record. It owns
/// its ids, so a caller can keep it beside the header it was built from
/// ([`VcfEncoder::with_ids`]); it is that header's only.
#[derive(Debug, Clone)]
pub struct HeaderIds {
    info_ids: IdSet,
    format_ids: IdSet,
    filter_ids: IdSet,
    /// For [`VariantContext::genotype_in`].
    samples_unique: bool,
}

impl HeaderIds {
    pub fn new(header: &VcfHeader) -> Self {
        let (mut info_ids, mut format_ids, mut filter_ids) =
            (IdSet::default(), IdSet::default(), IdSet::default());
        // The same shapes [`VcfHeader::has_info_line`], `has_format_line` and `has_filter_line`
        // accept, both FILTER shapes included.
        for line in &header.lines {
            match line {
                HeaderLine::Compound { key, id, .. } if key == "INFO" => {
                    info_ids.insert(id.clone());
                }
                HeaderLine::Compound { key, id, .. } if key == "FORMAT" => {
                    format_ids.insert(id.clone());
                }
                HeaderLine::Filter { id, .. } => {
                    filter_ids.insert(id.clone());
                }
                HeaderLine::Structured { key, fields } if key == "FILTER" => {
                    for (name, value) in fields {
                        if name == "ID" {
                            filter_ids.insert(value.clone());
                        }
                    }
                }
                _ => {}
            }
        }
        Self {
            info_ids,
            format_ids,
            filter_ids,
            samples_unique: names_are_unique(&header.samples),
        }
    }
}

pub struct VcfEncoder<'a> {
    header: &'a VcfHeader,
    ids: Cow<'a, HeaderIds>,
    missing_fields: MissingFields,
    /// `outputTrailingFormatFields`. htsjdk defaults it to false, i.e. trailing missing fields
    /// *are* trimmed.
    output_trailing_format_fields: bool,
    /// The [`InfoTypes`](crate::record_parse::InfoTypes) build last checked against the INFO ids,
    /// shifted left one, with the low bit set when the ids hold every one of its keys.
    covered: std::sync::atomic::AtomicU64,
}

impl<'a> VcfEncoder<'a> {
    /// Collects the header's [`HeaderIds`], which costs about as much as encoding a record of a
    /// header with hundreds of INFO lines: an encoder made per record should use
    /// [`Self::with_ids`].
    pub fn new(header: &'a VcfHeader) -> Self {
        Self::encoder(header, Cow::Owned(HeaderIds::new(header)))
    }

    /// [`Self::new`] with `ids` collected from `header` by the caller, once for many encoders.
    pub fn with_ids(header: &'a VcfHeader, ids: &'a HeaderIds) -> Self {
        Self::encoder(header, Cow::Borrowed(ids))
    }

    fn encoder(header: &'a VcfHeader, ids: Cow<'a, HeaderIds>) -> Self {
        Self {
            header,
            ids,
            missing_fields: MissingFields::default(),
            output_trailing_format_fields: false,
            covered: std::sync::atomic::AtomicU64::new(0),
        }
    }

    pub fn with_missing_fields(mut self, m: MissingFields) -> Self {
        self.missing_fields = m;
        self
    }

    pub fn with_trailing_format_fields(mut self, yes: bool) -> Self {
        self.output_trailing_format_fields = yes;
        self
    }

    /// Whether the header's INFO ids hold every id of `types`, remembered for the last `types`.
    fn covers(&self, types: &crate::record_parse::InfoTypes) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        let seen = self.covered.load(Relaxed);
        if seen >> 1 == types.id() {
            return seen & 1 == 1;
        }
        let covered = types.ids().all(|id| self.ids.info_ids.contains(id));
        self.covered
            .store(types.id() << 1 | u64::from(covered), Relaxed);
        covered
    }

    fn check_header(
        &self,
        present: bool,
        key: &str,
        field: &'static str,
        (contig, start): (&str, i64),
    ) -> Result<(), EncodeError> {
        if present || self.missing_fields == MissingFields::Allow {
            Ok(())
        } else {
            Err(EncodeError::MissingFromHeader {
                key: key.to_string(),
                field,
                contig: contig.to_string(),
                start,
            })
        }
    }

    /// `VCFEncoder.encode`.
    ///
    /// A convenience over [`Self::encode_into`] for a caller that wants one record on its own. The
    /// whole-file writer uses the other one, because a `String` per record is an allocation per
    /// record and then a copy of it.
    pub fn encode(&self, vc: &VariantContext) -> Result<String, EncodeError> {
        let mut out = String::new();
        self.encode_into(vc, &mut out)?;
        Ok(out)
    }

    /// `VCFEncoder.encode`, appending rather than returning.
    ///
    /// Byte for byte what [`Self::encode`] produced before this existed; the conformance suites are
    /// the gate on that and there are three over this function alone. What changed is only where
    /// the bytes land: straight into the caller's buffer, so a file of N records allocates once
    /// rather than N times.
    pub fn encode_into(&self, vc: &VariantContext, out: &mut String) -> Result<(), EncodeError> {
        self.encode_with_info(vc, None, out)
    }

    /// [`Self::encode_into`] for a [`SiteRecord`]: what encoding [`SiteRecord::into_variant`] gives,
    /// without decoding the INFO text to get there. Untouched, that text is copied; with
    /// attributes put since the read, they are merged into it by key.
    pub fn encode_site_into(&self, site: &SiteRecord, out: &mut String) -> Result<(), EncodeError> {
        match site.decoded() {
            Some(vc) => self.encode_with_info(vc, site.kept_info(), out),
            None => self.encode_raw_site(site, out),
        }
    }

    fn encode_with_info(
        &self,
        vc: &VariantContext,
        raw_info: Option<&str>,
        out: &mut String,
    ) -> Result<(), EncodeError> {
        out.push_str(&vc.contig);
        out.push('\t');
        push_int(out, vc.start);
        out.push('\t');
        out.push_str(&vc.id);
        out.push('\t');
        out.push_str(&vc.reference().display_str());
        out.push('\t');

        // ALT
        if vc.is_variant() {
            for (index, allele) in vc.alternate_alleles().iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&allele.display_str());
            }
        } else {
            out.push('.');
        }
        out.push('\t');

        // QUAL
        if vc.has_log10_p_error() {
            format_qual_value_into(vc.phred_scaled_qual(), out);
        } else {
            out.push('.');
        }
        out.push('\t');

        let site = (vc.contig.as_str(), vc.start);
        self.write_filters(vc.filters.as_deref(), site, out)?;
        out.push('\t');
        self.write_info(&vc.attributes, raw_info, false, site, out)?;

        // FORMAT and the sample columns.
        //
        // A record read from a file and never looked at is written from the file's own text, FORMAT
        // column included, so its key order is the INPUT's rather than the recomputed one. That is
        // `isLazyWithData()` in the reference, and it is the difference between
        // `GT:GQ:DP` copied through and `GT:DP:GQ` rebuilt (#222). The header's samples are not
        // consulted: the text is copied under a reordered, subset, superset or sites-only header
        // alike, columns as the file had them. A file whose samples are not sorted never gets
        // here untouched, because the read decodes it, as `parseVCFLine` does.
        if let Some(unparsed) = vc.genotypes.unparsed() {
            out.push('\t');
            out.push_str(unparsed);
            return Ok(());
        }
        // `calcVCFGenotypeKeys` reaches the genotypes, which is where a deferred block is parsed
        // and, if it is malformed, refused.
        vc.genotypes.try_peek().map_err(EncodeError::Genotypes)?;
        let keys = vc.calc_vcf_genotype_keys(!self.header.samples.is_empty());
        if !keys.is_empty() {
            for key in &keys {
                self.check_header(
                    self.ids.format_ids.contains(key.as_str()),
                    key,
                    "FORMAT",
                    (&vc.contig, vc.start),
                )?;
            }
            out.push('\t');
            for (index, key) in keys.iter().enumerate() {
                if index > 0 {
                    out.push(':');
                }
                out.push_str(key);
            }
            self.append_genotype_data(vc, &keys, out)?;
        }

        Ok(())
    }

    /// [`Self::encode_site_into`] for a record never decoded: its columns as read, but FILTER and
    /// INFO where something was set or put. The read proved the text is what encoding the decoded
    /// record would write, so the header checks are all that is left of the encoder.
    fn encode_raw_site(&self, record: &SiteRecord, out: &mut String) -> Result<(), EncodeError> {
        let (line, cols) = (record.line(), record.cols());
        let site = (record.contig(), record.start());
        // CHROM through ALT, then QUAL as `formatQualValue` writes it.
        let qual_from = cols[4] as usize + 1;
        let qual = &line[qual_from..cols[5] as usize];
        out.push_str(&line[..qual_from]);
        match record.qual_text() {
            QualText::AsIs => out.push_str(qual),
            QualText::Pad => {
                out.push_str(qual);
                out.push('0');
            }
            QualText::Whole => out.push_str(qual.split_once('.').map_or(qual, |(whole, _)| whole)),
            QualText::Value => {
                let log10_p_error =
                    crate::record_parse::parse_qual(qual).expect("the read proved QUAL parses");
                if log10_p_error != crate::variant::NO_LOG10_PERROR {
                    // `getPhredScaledQual()`, as the decoded record would answer it.
                    format_qual_value_into((log10_p_error * -10.0) + 0.0, out);
                } else {
                    out.push('.');
                }
            }
        }
        out.push('\t');
        match record.set_filters_value() {
            Some(filters) => self.write_filters(filters.as_deref(), site, out)?,
            None => {
                let filter = &line[cols[5] as usize + 1..cols[6] as usize];
                if filter != "." && filter != "PASS" {
                    for f in filter.split(';') {
                        self.check_header(self.ids.filter_ids.contains(f), f, "FILTER", site)?;
                    }
                }
                out.push_str(filter);
            }
        }
        out.push('\t');
        let info = &line[cols[6] as usize + 1..cols[7] as usize];
        // The read found every key in its header's INFO types: when this header declares them all
        // too, no key of the text can be missing from it.
        let checked = record.declared_by().is_some_and(|types| self.covers(types));
        let raw_info = record.info_kept().then_some(info);
        self.write_info(record.puts(), raw_info, checked, site, out)?;
        // The genotype block, tab included, copied as `unparsed()` is.
        out.push_str(&line[cols[7] as usize..]);
        Ok(())
    }

    /// `getFilterString`.
    ///
    /// The three states are distinct in the output: filtered prints the sorted filters, applied
    /// and passed prints `PASS`, never applied prints `.`.
    fn write_filters(
        &self,
        filters: Option<&[String]>,
        site: (&str, i64),
        out: &mut String,
    ) -> Result<(), EncodeError> {
        match filters {
            Some(listed) if !listed.is_empty() => {
                // Sorted by reference: the strings stay where they are and only the pointers move.
                let mut filters: Vec<&str> = listed.iter().map(String::as_str).collect();
                for f in &filters {
                    self.check_header(self.ids.filter_ids.contains(*f), f, "FILTER", site)?;
                }
                filters.sort_unstable();
                for (index, f) in filters.iter().enumerate() {
                    if index > 0 {
                        out.push(';');
                    }
                    out.push_str(f);
                }
            }
            Some(_) => out.push_str("PASS"),
            None => out.push('.'),
        }
        Ok(())
    }

    /// INFO: the attributes, merged by key into `raw_info` when the read kept it as text.
    ///
    /// The TreeMap is the ordering: keys come out in ASCII order, the last value put for a key
    /// winning and a dropped one (`false`) not put at all. A stable sort of the borrowed entries
    /// is that map, without building it or copying a value.
    fn write_info(
        &self,
        attributes: &[(String, Value)],
        raw_info: Option<&str>,
        raw_checked: bool,
        site: (&str, i64),
        out: &mut String,
    ) -> Result<(), EncodeError> {
        let raw_fields = raw_info.map(crate::record_parse::info_fields);
        if self.missing_fields != MissingFields::Allow && !raw_checked {
            for (_, key, _) in raw_fields.clone().into_iter().flatten() {
                self.check_header(self.ids.info_ids.contains(key), key, "INFO", site)?;
            }
        }
        for (key, _) in attributes {
            self.check_header(self.ids.info_ids.contains(key.as_str()), key, "INFO", site)?;
        }
        match raw_fields {
            // The text is canonical: sorted, one field per key, each as it would format.
            Some(_) if attributes.is_empty() => out.push_str(raw_info.unwrap_or_default()),
            raw_fields => {
                let mut info: Vec<(&str, &Value)> = attributes
                    .iter()
                    .map(|(key, value)| (key.as_str(), value))
                    .collect();
                info.sort_by(|a, b| a.0.cmp(b.0));
                let mut first = true;
                let mut rest = &info[..];
                // A text field goes out unless an attribute names its key, which replaces it.
                for (field, key, _) in raw_fields.into_iter().flatten() {
                    let before = rest.iter().take_while(|(k, _)| *k < key).count();
                    write_info_runs(&rest[..before], &mut first, out);
                    rest = &rest[before..];
                    if rest.first().is_some_and(|(k, _)| *k == key) {
                        continue;
                    }
                    if !first {
                        out.push(';');
                    }
                    first = false;
                    out.push_str(field);
                }
                write_info_runs(rest, &mut first, out);
                if first {
                    out.push('.');
                }
            }
        }

        Ok(())
    }

    /// `writeInfoString`.
    ///
    /// A key whose formatted value is empty prints bare, with no `=`. That happens for a `true`
    /// boolean, whose formatted value is the empty string. The `getCount() != 0` guard in
    /// htsjdk is a second route to the same thing, but `Number=0` is rejected by
    /// `VCFCompoundHeaderLine.validate` for every type but `Flag`, so the guard is reachable
    /// only for lines that are flags already. Verified against the oracle, which throws
    /// `Invalid count number, with fixed count the number should be 1 or higher` on the attempt.
    /// `appendGenotypeData`.
    ///
    /// The samples come from the **header**, in header order, not from the record. A record
    /// carrying genotypes for a subset of samples gets a synthesised no-call for the rest, at
    /// the record's own maximum ploidy - so a record with one triploid sample gives the absent
    /// sample `././.` rather than `./.`.
    fn append_genotype_data(
        &self,
        vc: &VariantContext,
        keys: &[String],
        out: &mut String,
    ) -> Result<(), EncodeError> {
        let ploidy = vc.max_ploidy(2);
        let allele_index = build_allele_indices(vc);
        let has_gt = keys.iter().any(|k| k == "GT");

        let mut aligned = None;
        for (index, sample) in self.header.samples.iter().enumerate() {
            out.push('\t');
            let owned;
            let g = match vc.genotype_in(
                &self.header.samples,
                index,
                self.ids.samples_unique,
                &mut aligned,
            ) {
                Some(g) => g,
                None => {
                    owned = Genotype::missing(sample, ploidy);
                    &owned
                }
            };

            // GT is written first wherever it sits in the keys, as `writeGtField` runs before the
            // other fields are joined; the rest go straight into `out`, and the trailing missing
            // ones `attrs` would have popped are cut off at the end.
            if has_gt {
                if !g.is_available() {
                    return Err(EncodeError::UnavailableGenotype(sample.clone()));
                }
                write_gt_field(&allele_index, g, out)?;
            }
            let mut written = 0;
            let mut keep = out.len();
            for field in keys {
                if field == "GT" {
                    continue;
                }
                let separator = out.len();
                if written > 0 || has_gt {
                    out.push(':');
                }
                let at = out.len();
                if field == "FT" {
                    out.push_str(if g.is_filtered() {
                        g.filters.as_deref().unwrap_or_default()
                    } else {
                        "PASS"
                    });
                } else if !write_int_field(g, field, out) {
                    match g.get(field) {
                        Some(v) => {
                            if !v.format_into(out) {
                                out.truncate(separator);
                                continue;
                            }
                        }
                        // An absent extended attribute becomes the *string* ".", which then
                        // goes through formatVCFField unchanged.
                        None => out.push('.'),
                    }
                }
                written += 1;
                if self.output_trailing_format_fields || !is_missing_value(&out[at..]) {
                    keep = out.len();
                }
            }
            out.truncate(keep);
        }
        Ok(())
    }
}

/// `VCFConstants.MAX_GENOTYPE_QUAL`.
const MAX_GENOTYPE_QUAL: i32 = 99;

/// The four fields `IntGenotypeFieldAccessors` handles, which bypass `formatVCFField` entirely,
/// written to `out`: false, with nothing written, for any other field. A sample without a value
/// prints `.`, since an accessor returning null does.
fn write_int_field(g: &Genotype, field: &str, out: &mut String) -> bool {
    // `GQAccessor`: `Math.min(g.getGQ(), VCFConstants.MAX_GENOTYPE_QUAL)`. The genotype keeps
    // its real GQ, which annotations such as `GQ_MEAN` read; only the written text is capped.
    let one;
    let ints: Option<&[i32]> = match field {
        "GQ" => {
            one = g.gq.map(|v| [v.min(MAX_GENOTYPE_QUAL)]);
            one.as_ref().map(|v| &v[..])
        }
        "DP" => {
            one = g.dp.map(|v| [v]);
            one.as_ref().map(|v| &v[..])
        }
        "AD" => g.ad.as_deref(),
        "PL" => g.pl.as_deref(),
        _ => return false,
    };
    match ints {
        None => out.push('.'),
        Some(v) => {
            for (i, n) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                push_int(out, i64::from(*n));
            }
        }
    }
    true
}

/// `buildAlleleStrings`: allele to its index in the record, with the no-call mapped to `.`.
///
/// The map is keyed by allele *including its reference flag*, so a genotype holding an allele
/// with the wrong reference flag does not resolve and the encode fails. That is htsjdk's
/// behaviour and not an accident of the port: `SimpleAllele.equals` compares `isRef`.
fn build_allele_indices(vc: &VariantContext) -> Vec<(Allele, String)> {
    let mut map = vec![(Allele::no_call(), ".".to_string())];
    for (i, a) in vc.alleles.iter().enumerate() {
        map.push((a.clone(), i.to_string()));
    }
    map
}

/// `writeGtField`.
fn write_gt_field(
    index: &[(Allele, String)],
    g: &Genotype,
    out: &mut String,
) -> Result<(), EncodeError> {
    let lookup = |a: &Allele| -> Result<&str, EncodeError> {
        index
            .iter()
            // A later entry wins, matching `HashMap.put` overwriting on a duplicate allele.
            .rev()
            .find(|(k, _)| k == a)
            .map(|(_, v)| v.as_str())
            .ok_or_else(|| EncodeError::AlleleNotInVariant(a.display_string()))
    };
    out.push_str(lookup(&g.alleles[0])?);
    for a in &g.alleles[1..] {
        out.push(if g.phased { '|' } else { '/' });
        out.push_str(lookup(a)?);
    }
    Ok(())
}

/// `formatQualValue`: `%.2f` with a trailing `.00` removed.
///
/// The trim is unconditional on the *text*, not on the value, so it fires for any quality whose
/// first two decimals round to zero. QUAL 0.001 and QUAL 0 both print `0`, and QUAL 100000.0004
/// prints `100000`. The format is lossy before the trim and the trim makes it look exact.
pub fn format_qual_value(qual: f64) -> String {
    let mut out = String::new();
    format_qual_value_into(qual, &mut out);
    out
}

/// [`format_qual_value`], appended to `out`.
pub fn format_qual_value_into(qual: f64, out: &mut String) {
    // `%.2f` rounds Java's digit string half-up at the first dropped digit. Those digits read back
    // to `qual`, so they are within an ulp of it; away from a tie, that rounding is the rounding
    // of `qual * 100` itself. Below 1e7 an ulp times 100 is under 2e-7, well inside the margin.
    let hundredths = qual * 100.0;
    if qual > 0.0 && qual < 1e7 && (hundredths.fract() - 0.5).abs() > 1e-4 {
        let x = hundredths.round() as u64;
        push_int(out, (x / 100) as i64);
        if !x.is_multiple_of(100) {
            out.push('.');
            out.push((b'0' + (x % 100 / 10) as u8) as char);
            out.push((b'0' + (x % 10) as u8) as char);
        }
        return;
    }
    format_qual_value_exact_into(qual, out);
}

/// `Long.toString`, appended: the digits `write!` gives, without its formatting machinery, which
/// cost as much as the rest of a sites-only record's site columns.
fn push_int(out: &mut String, n: i64) {
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    let mut rest = n.unsigned_abs();
    loop {
        at -= 1;
        digits[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    if n < 0 {
        out.push('-');
    }
    // Pushed as chars: they are ASCII, which a `from_utf8` of the slice would check again.
    for &digit in &digits[at..] {
        out.push(digit as char);
    }
}

/// [`format_qual_value_into`] through `%.2f` on Java's digits, for every value.
fn format_qual_value_exact_into(qual: f64, out: &mut String) {
    let at = out.len();
    crate::jformat::format_fixed_into(qual, 2, out);
    if out[at..].ends_with(".00") {
        out.truncate(out.len() - 3);
    }
}

/// `writeInfoString` over entries sorted by key, after `first` says whether any were written
/// before: of each run of one key, the last that is not dropped. The caller writes `.` when
/// nothing was.
fn write_info_runs(info: &[(&str, &Value)], first: &mut bool, out: &mut String) {
    let mut start = 0;
    while start < info.len() {
        let key = info[start].0;
        let end = start + info[start..].iter().take_while(|(k, _)| *k == key).count();
        if let Some((_, value)) = info[start..end]
            .iter()
            .rev()
            .find(|(_, value)| !matches!(value, Value::Bool(false)))
        {
            if !*first {
                out.push(';');
            }
            *first = false;
            out.push_str(key);
            let at = out.len();
            out.push('=');
            value.format_into(out);
            // An empty value (a flag) is the bare key.
            if out.len() == at + 1 {
                out.truncate(at);
            }
        }
        start = end;
    }
}

/// `isMissingValue`: the string consists only of `.` and `,`.
///
/// Counting rather than matching makes the **empty string** a missing value too, since zero
/// occurrences equals a length of zero. That is what lets a formatted `true` flag be trimmed
/// off the end of a sample's fields.
pub fn is_missing_value(s: &str) -> bool {
    s.bytes().filter(|&b| b == b'.' || b == b',').count() == s.len()
}

impl VcfHeader {
    /// INFO and FORMAT share the `Compound` variant, distinguished by their `key`, exactly as
    /// `VCFCompoundHeaderLine` is shared between `VCFInfoHeaderLine` and `VCFFormatHeaderLine`.
    fn has_compound(&self, kind: &str, wanted: &str) -> bool {
        self.lines.iter().any(
            |l| matches!(l, HeaderLine::Compound { key, id, .. } if key == kind && id == wanted),
        )
    }

    pub fn has_info_line(&self, id: &str) -> bool {
        self.has_compound("INFO", id)
    }

    pub fn has_format_line(&self, id: &str) -> bool {
        self.has_compound("FORMAT", id)
    }

    /// Whether the header declares this filter.
    ///
    /// TWO SHAPES CARRY A FILTER LINE. A header built in code holds
    /// [`HeaderLine::Filter`]; a header PARSED from a file holds a [`HeaderLine::Structured`] whose
    /// key is `FILTER`, because [`crate::header_parse`] types only INFO, FORMAT and contig lines.
    /// Checking one shape and not the other made every parsed record carrying a filter other than
    /// `PASS` unencodable: the round trip refused a file it had just read, and htsjdk does not.
    pub fn has_filter_line(&self, wanted: &str) -> bool {
        self.lines.iter().any(|l| match l {
            HeaderLine::Filter { id, .. } => id == wanted,
            HeaderLine::Structured { key, fields } => {
                key == "FILTER"
                    && fields
                        .iter()
                        .any(|(name, value)| name == "ID" && value == wanted)
            }
            _ => false,
        })
    }
}

/// Whether `names` has no name twice.
pub(crate) fn names_are_unique(names: &[String]) -> bool {
    let mut seen = HashSet::with_capacity(names.len());
    names.iter().all(|n| seen.insert(n.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_qual_trim_hides_a_lossy_format() {
        assert_eq!(format_qual_value(30.0), "30");
        assert_eq!(format_qual_value(0.0), "0");
        assert_eq!(
            format_qual_value(0.001),
            "0",
            "not distinguishable from zero"
        );
        assert_eq!(format_qual_value(29.5), "29.50");
        assert_eq!(format_qual_value(1234.5678), "1234.57");
    }

    /// The shortcut agrees with `%.2f` on Java's digits: on every two-decimal QUAL as the codec
    /// reads it (`/ -10` then `* -10`), and on values spread over the range and near ties.
    #[test]
    fn ints_print_as_long_to_string() {
        for n in [
            0,
            1,
            -1,
            9,
            10,
            -10,
            1234567,
            i64::MAX,
            i64::MIN,
            i64::from(i32::MIN),
        ] {
            let mut out = String::from("x");
            push_int(&mut out, n);
            assert_eq!(out, format!("x{n}"));
        }
    }

    #[test]
    fn the_qual_shortcut_is_the_exact_format() {
        let check = |qual: f64| {
            let (mut fast, mut exact) = (String::new(), String::new());
            format_qual_value_into(qual, &mut fast);
            format_qual_value_exact_into(qual, &mut exact);
            assert_eq!(fast, exact, "{qual:?}");
        };
        for hundredths in (0..2_000_000u64).step_by(3) {
            let text = format!("{}.{:02}", hundredths / 100, hundredths % 100);
            let value: f64 = text.parse().unwrap();
            check(value / -10.0 * -10.0);
            check(value);
            check(value + 0.005);
            check(value + 0.0049999);
        }
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        for _ in 0..300_000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let unit = (state >> 11) as f64 / (1u64 << 53) as f64;
            check(unit * 10f64.powi((state % 12) as i32 - 3));
        }
    }

    /// The empty string counts as missing, because the test counts characters.
    #[test]
    fn missing_values_are_dots_and_commas_and_nothing() {
        assert!(is_missing_value("."));
        assert!(is_missing_value(".,."));
        assert!(is_missing_value(","));
        assert!(is_missing_value(""));
        assert!(!is_missing_value("0"));
        assert!(!is_missing_value(".0"));
    }
}

#[cfg(test)]
mod filter_line_tests {
    use crate::reader::read_vcf;
    use crate::vcf_file::write_vcf;

    const FILE: &str = "##fileformat=VCFv4.2\n\
                        ##FILTER=<ID=LowQual,Description=\"Low quality\">\n\
                        ##FORMAT=<ID=GT,Number=1,Type=String,Description=\"Genotype\">\n\
                        ##contig=<ID=chr1,length=240>\n\
                        #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\tNA12878\n\
                        chr1\t20\t.\tT\tG\t.\tLowQual\t.\tGT\t0/1\n";

    #[test]
    fn a_parsed_filter_line_is_a_declaration() {
        let file = read_vcf(FILE).expect("the file reads");
        assert!(
            file.header.has_filter_line("LowQual"),
            "a FILTER line the parser typed as Structured still declares its filter"
        );
        assert!(!file.header.has_filter_line("Absent"));
    }

    #[test]
    fn a_record_carrying_a_declared_filter_writes_back_out() {
        let file = read_vcf(FILE).expect("the file reads");
        let written = write_vcf(&file.header, &file.records).expect("the record encodes");
        assert_eq!(written, FILE, "the round trip is the file it read");
    }
}

#[cfg(test)]
mod genotype_quality_tests {
    use crate::reader::read_vcf;
    use crate::vcf_file::write_vcf;

    const HEADER: &str = "##fileformat=VCFv4.2\n\
                          ##FORMAT=<ID=GQ,Number=1,Type=Integer,Description=\"Genotype Quality\">\n\
                          ##FORMAT=<ID=GT,Number=1,Type=String,Description=\"Genotype\">\n\
                          ##contig=<ID=chr1,length=240>\n\
                          #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\tNA12878\n";

    /// `GQAccessor` writes `min(GQ, 99)`, while the genotype itself keeps the larger value.
    #[test]
    fn a_genotype_quality_past_ninety_nine_is_written_as_ninety_nine() {
        let file = read_vcf(&format!(
            "{HEADER}chr1\t20\t.\tT\tG\t.\t.\t.\tGT:GQ\t0/1:7\n"
        ))
        .expect("the file reads");
        let mut records = file.records.clone();
        let genotypes: Vec<_> = records[0]
            .genotypes
            .iter()
            .map(|g| {
                let mut g = g.clone();
                g.gq = Some(342);
                g
            })
            .collect();
        records[0].genotypes = crate::genotypes_context::GenotypesContext::new(genotypes);
        assert_eq!(records[0].genotypes.iter().next().unwrap().gq, Some(342));
        let written = write_vcf(&file.header, &records).expect("the record encodes");
        assert!(written.ends_with("GT:GQ\t0/1:99\n"), "{written}");
    }
}
