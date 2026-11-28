package htsjdk.variant.vcf;

import htsjdk.samtools.util.RuntimeIOException;
import htsjdk.tribble.util.ParsingUtils;
import htsjdk.variant.variantcontext.Allele;
import htsjdk.variant.variantcontext.Genotype;
import htsjdk.variant.variantcontext.GenotypeBuilder;
import htsjdk.variant.variantcontext.GenotypesContext;
import htsjdk.variant.variantcontext.LazyGenotypesContext;
import htsjdk.variant.variantcontext.VariantContext;
import htsjdk.variant.variantcontext.writer.IntGenotypeFieldAccessors;
import java.io.IOException;
import java.lang.reflect.Array;
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;

/**
 * Functions specific to encoding VCF records.
 *
 * <p>When the output version is 4.3 or later, INFO and FORMAT {@code String} and {@code Character} values in record
 * bodies are percent-encoded, each element of a list on its own. Genotypes still held as the text they were read
 * from are written as that text only when nothing about it would have to change: the source and the output are
 * both before 4.3 or both 4.3 or later, so the text needs neither encoding nor decoding, and a source of 4.4 or
 * later, whose genotypes may start with a phase indicator, goes to an output of 4.4 or later. Otherwise the
 * genotypes are decoded and encoded like any other.
 */
public class VCFEncoder {

    /** The encoding used for VCF files: UTF-8, as required by VCF 4.3+. */
    public static final Charset VCF_CHARSET = StandardCharsets.UTF_8;

    private static final String QUAL_FORMAT_STRING = "%.2f";
    private static final String QUAL_FORMAT_EXTENSION_TO_TRIM = ".00";

    private final IntGenotypeFieldAccessors GENOTYPE_FIELD_ACCESSORS = new IntGenotypeFieldAccessors();

    /** How the values of one INFO or FORMAT key are percent-encoded, decided from its header line. */
    enum ValueEncoding {
        /** Nothing: the output is before 4.3, or the values are {@code Integer}, {@code Float} or {@code Flag}. */
        NONE,
        /** One value: every special character in it is encoded, a comma included. */
        SCALAR,
        /**
         * A list of values: each element is encoded on its own and the commas between them are kept. A
         * {@code String} value of such a key is taken to be a list already joined with commas, as the reader
         * leaves a FORMAT value, so its commas are kept too.
         */
        LIST
    }

    private VCFHeader header;
    private final boolean percentEncode;
    private final boolean leadingPhaseAllowed;
    private final boolean laaFollowsGt;
    // Follows the header, which setVCFHeader can replace
    private boolean outputHasLaaFormat;

    private boolean allowMissingFieldsInHeader = false;

    private boolean outputTrailingFormatFields = false;

    /**
     * Prepare a VCFEncoder that will encode records appropriate to the given VCF header, optionally
     * allowing missing fields in the header. Uses the header's version with a floor of 4.2.
     */
    public VCFEncoder(
            final VCFHeader header,
            final boolean allowMissingFieldsInHeader,
            final boolean outputTrailingFormatFields) {
        this(header, allowMissingFieldsInHeader, outputTrailingFormatFields, resolveVersion(header));
    }

    /**
     * Prepare a VCFEncoder that will encode records using the given VCF version.
     *
     * @param header the VCF header
     * @param allowMissingFieldsInHeader if true, missing header lines are not an error
     * @param outputTrailingFormatFields if true, trailing missing FORMAT fields are kept
     * @param version the VCF version to encode for
     */
    public VCFEncoder(
            final VCFHeader header,
            final boolean allowMissingFieldsInHeader,
            final boolean outputTrailingFormatFields,
            final VCFHeaderVersion version) {
        if (header == null) {
            throw new NullPointerException("The VCF header must not be null.");
        }
        if (version == null) {
            throw new NullPointerException("The VCF version must not be null.");
        }
        this.header = header;
        this.allowMissingFieldsInHeader = allowMissingFieldsInHeader;
        this.outputTrailingFormatFields = outputTrailingFormatFields;
        this.percentEncode = version.percentEncodesText();
        this.leadingPhaseAllowed = version.leadingPhaseAllowed();
        this.laaFollowsGt = version.laaFollowsGt();
        this.outputHasLaaFormat = header.hasFormatLine(VCFConstants.FORMAT.LOCAL_ALTERNATE_ALLELES);
    }

    /**
     * Resolves the output version for a header: returns the header's version when it is 4.2 or later,
     * or 4.2 when the header declares none or an older version.
     */
    public static VCFHeaderVersion resolveVersion(final VCFHeader header) {
        if (header == null) {
            throw new NullPointerException("The VCF header must not be null.");
        }
        final VCFHeaderVersion v = header.getVCFHeaderVersion();
        if (v == null || v.isOlderThan(VCFHeaderVersion.VCF4_2)) {
            return VCFHeaderVersion.VCF4_2;
        }
        return v;
    }

    /**
     * @deprecated since 10/24/13 use the constructor
     */
    @Deprecated
    public void setVCFHeader(final VCFHeader header) {
        this.header = header;
        this.outputHasLaaFormat = header.hasFormatLine(VCFConstants.FORMAT.LOCAL_ALTERNATE_ALLELES);
    }

    /**
     * @deprecated since 10/24/13 use the constructor
     */
    @Deprecated
    public void setAllowMissingFieldsInHeader(final boolean allow) {
        this.allowMissingFieldsInHeader = allow;
    }

    /**
     * encodes a {@link VariantContext} as a VCF line
     *
     * Depending on the use case it may be more efficient to {@link #write(Appendable, VariantContext)} directly
     * instead of creating an intermediate string.
     *
     * @return the VCF line
     */
    public String encode(final VariantContext context) {
        try {
            final StringBuilder stringBuilder = new StringBuilder(1000);
            write(stringBuilder, context);
            return stringBuilder.toString();
        } catch (final IOException error) {
            throw new RuntimeIOException("Cannot encode variant", error);
        }
    }

    /**
     * encodes a {@link VariantContext} context as VCF, and writes it directly to an {@link Appendable}
     *
     * This may be more efficient than calling {@link #encode(VariantContext)} and then writing the result since it
     * avoids creating an intermediate string.
     *
     * @param vcfOutput the {@link Appendable} to write to
     * @param context the variant
     * @throws IOException
     */
    public void write(final Appendable vcfOutput, final VariantContext context) throws IOException {
        if (this.header == null) {
            throw new NullPointerException("The header field must be set on the VCFEncoder before encoding records.");
        }
        // CHROM
        vcfOutput
                .append(context.getContig())
                .append(VCFConstants.FIELD_SEPARATOR)
                // POS
                .append(String.valueOf(context.getStart()))
                .append(VCFConstants.FIELD_SEPARATOR)
                // ID
                .append(context.getID())
                .append(VCFConstants.FIELD_SEPARATOR)
                // REF
                .append(context.getReference().getDisplayString())
                .append(VCFConstants.FIELD_SEPARATOR);

        // ALT
        if (context.isVariant()) {
            Allele altAllele = context.getAlternateAllele(0);
            String alt = altAllele.getDisplayString();
            vcfOutput.append(alt);

            for (int i = 1; i < context.getAlternateAlleles().size(); i++) {
                altAllele = context.getAlternateAllele(i);
                alt = altAllele.getDisplayString();
                vcfOutput.append(',');
                vcfOutput.append(alt);
            }
        } else {
            vcfOutput.append(VCFConstants.EMPTY_ALTERNATE_ALLELE_FIELD);
        }

        vcfOutput.append(VCFConstants.FIELD_SEPARATOR);

        // QUAL
        if (!context.hasLog10PError()) {
            vcfOutput.append(VCFConstants.MISSING_VALUE_v4);
        } else {
            vcfOutput.append(formatQualValue(context.getPhredScaledQual()));
        }
        vcfOutput
                .append(VCFConstants.FIELD_SEPARATOR)
                // FILTER
                .append(getFilterString(context))
                .append(VCFConstants.FIELD_SEPARATOR);

        // INFO
        final Map<String, String> infoFields = new TreeMap<>();
        for (final Map.Entry<String, Object> field : context.getAttributes().entrySet()) {
            final VCFInfoHeaderLine infoLine = this.header.getInfoHeaderLine(field.getKey());
            if (infoLine == null) {
                fieldIsMissingFromHeaderError(context, field.getKey(), "INFO");
            }

            final String outputValue = formatVCFField(field.getValue(), valueEncoding(infoLine));
            if (outputValue != null) {
                infoFields.put(field.getKey(), outputValue);
            }
        }
        writeInfoString(infoFields, vcfOutput);

        // FORMAT
        final GenotypesContext gc = context.getGenotypes();
        if (gc.isLazyWithData()
                && ((LazyGenotypesContext) gc).getUnparsedGenotypeData() instanceof String
                && canPassThroughLazyGenotypes((LazyGenotypesContext) gc)) {
            vcfOutput.append(VCFConstants.FIELD_SEPARATOR);
            vcfOutput.append(
                    ((LazyGenotypesContext) gc).getUnparsedGenotypeData().toString());
        } else {
            final List<String> genotypeAttributeKeys = context.calcVCFGenotypeKeys(this.header);
            if (!genotypeAttributeKeys.isEmpty()) {
                for (final String format : genotypeAttributeKeys) {
                    if (!this.header.hasFormatLine(format)) {
                        fieldIsMissingFromHeaderError(context, format, "FORMAT");
                    }
                }
                final String genotypeFormatString =
                        ParsingUtils.join(VCFConstants.GENOTYPE_FIELD_SEPARATOR, genotypeAttributeKeys);

                vcfOutput.append(VCFConstants.FIELD_SEPARATOR);
                vcfOutput.append(genotypeFormatString);

                final Map<Allele, String> alleleStrings = buildAlleleStrings(context);
                appendGenotypeData(context, alleleStrings, genotypeAttributeKeys, vcfOutput);
            }
        }
    }

    VCFHeader getVCFHeader() {
        return this.header;
    }

    boolean getAllowMissingFieldsInHeader() {
        return this.allowMissingFieldsInHeader;
    }

    /**
     * Whether genotype text can be written as it was read, without decoding it: when the source and the output are
     * on the same side of 4.3, where percent-encoding begins; when the output can express a leading phase indicator
     * if the source (4.4 or later) could carry one; and, if the header defines LAA, when both are on the same side of
     * 4.5, from which LAA must follow GT. Text whose source version is not known is written as it is.
     */
    private boolean canPassThroughLazyGenotypes(final LazyGenotypesContext gc) {
        final VCFHeaderVersion source = gc.getHeaderVersion();
        if (source == null) {
            return true;
        }
        if (source.percentEncodesText() != percentEncode) {
            return false;
        }
        if (!leadingPhaseAllowed && source.leadingPhaseAllowed()) {
            return false;
        }
        if (outputHasLaaFormat && source.laaFollowsGt() != laaFollowsGt) {
            return false;
        }
        return true;
    }

    /**
     * How the values of a key are percent-encoded, from its header line. A key the header does not declare (allowed
     * with allowMissingFieldsInHeader) is treated as a list, so that its commas stay the delimiters the reader will
     * take them for.
     */
    private ValueEncoding valueEncoding(final VCFCompoundHeaderLine line) {
        if (!percentEncode) {
            return ValueEncoding.NONE;
        }
        if (line == null) {
            return ValueEncoding.LIST;
        }
        switch (line.getType()) {
            case Integer:
            case Float:
            case Flag:
                return ValueEncoding.NONE;
            default:
                return line.isFixedCount() && line.getCount() == 1 ? ValueEncoding.SCALAR : ValueEncoding.LIST;
        }
    }

    private String getFilterString(final VariantContext vc) {
        if (vc.isFiltered()) {
            for (final String filter : vc.getFilters()) {
                if (!this.header.hasFilterLine(filter)) {
                    fieldIsMissingFromHeaderError(vc, filter, "FILTER");
                }
            }

            return ParsingUtils.join(";", ParsingUtils.sortList(vc.getFilters()));
        } else {
            return vc.filtersWereApplied() ? VCFConstants.PASSES_FILTERS_v4 : VCFConstants.UNFILTERED;
        }
    }

    private static String formatQualValue(final double qual) {
        String s = String.format(Locale.US, QUAL_FORMAT_STRING, qual);
        if (s.endsWith(QUAL_FORMAT_EXTENSION_TO_TRIM)) {
            s = s.substring(0, s.length() - QUAL_FORMAT_EXTENSION_TO_TRIM.length());
        }
        return s;
    }

    private void fieldIsMissingFromHeaderError(final VariantContext vc, final String id, final String field) {
        if (!allowMissingFieldsInHeader) {
            throw new IllegalStateException("Key " + id + " found in VariantContext field " + field
                    + " at " + vc.getContig() + ":" + vc.getStart()
                    + " but this key isn't defined in the VCFHeader.  We require all VCFs to have"
                    + " complete VCF headers by default.");
        }
    }

    static String formatVCFField(final Object val) {
        return formatVCFField(val, ValueEncoding.NONE);
    }

    /**
     * Formats an INFO or FORMAT value as VCF text: a list or array as its elements joined with commas, a Double
     * as {@link #formatVCFDouble}, a Boolean as an empty string (true) or null (false), null as the missing value,
     * and anything else as its toString, percent-encoded as the key's {@link ValueEncoding} says. When nothing
     * needs encoding a String value is returned as it is.
     */
    @SuppressWarnings("rawtypes")
    static String formatVCFField(final Object val, final ValueEncoding encoding) {
        final String result;
        if (val == null) {
            result = VCFConstants.MISSING_VALUE_v4;
        } else if (val instanceof Double) {
            result = formatVCFDouble((Double) val);
        } else if (val instanceof Boolean) {
            result = (Boolean) val ? "" : null; // empty string for true, null for false
        } else if (val instanceof List) {
            final List list = (List) val;
            if (list.isEmpty()) {
                return formatVCFField(null, encoding);
            }
            final ValueEncoding elementEncoding = elementEncoding(encoding);
            final Iterator values = list.iterator();
            final StringBuilder sb = new StringBuilder(formatVCFField(values.next(), elementEncoding));
            while (values.hasNext()) {
                sb.append(',');
                sb.append(formatVCFField(values.next(), elementEncoding));
            }
            result = sb.toString();
        } else if (val.getClass().isArray()) {
            // Object[], int[] and double[] are read directly: reflective Array.get is slow on every element
            final int length = Array.getLength(val);
            if (length == 0) {
                return formatVCFField(null, encoding);
            }
            final ValueEncoding elementEncoding = elementEncoding(encoding);
            final StringBuilder sb = new StringBuilder(formatArrayElement(val, 0, elementEncoding));
            for (int i = 1; i < length; i++) {
                sb.append(',');
                sb.append(formatArrayElement(val, i, elementEncoding));
            }
            result = sb.toString();
        } else {
            final String text = val.toString();
            switch (encoding) {
                case SCALAR:
                    result = VCFPercentEncodedTextTransformer.percentEncode(text);
                    break;
                case LIST:
                    result = VCFPercentEncodedTextTransformer.percentEncodeJoinedList(text);
                    break;
                default:
                    result = text;
            }
        }

        return result;
    }

    /**
     * The encoding for each element of a list or array value: each element is one value, so a comma inside it is
     * literal, while the commas between elements are delimiters.
     */
    private static ValueEncoding elementEncoding(final ValueEncoding encoding) {
        return encoding == ValueEncoding.NONE ? ValueEncoding.NONE : ValueEncoding.SCALAR;
    }

    /** Formats element {@code i} of an array as {@link #formatVCFField} formats that element boxed. */
    private static String formatArrayElement(final Object array, final int i, final ValueEncoding encoding) {
        if (array instanceof Object[]) {
            return formatVCFField(((Object[]) array)[i], encoding);
        } else if (array instanceof int[]) {
            return Integer.toString(((int[]) array)[i]);
        } else if (array instanceof double[]) {
            return formatVCFDouble(((double[]) array)[i]);
        } else {
            return formatVCFField(Array.get(array, i), encoding);
        }
    }

    /**
     * Formats a double for a VCF field, choosing the style by the value's magnitude:
     * <ul>
     *     <li>magnitude 1 or more: {@code %.2f}</li>
     *     <li>magnitude at least 0.01 and less than 1: {@code %.3f}</li>
     *     <li>magnitude at least 1e-20 and less than 0.01: {@code %.3e}</li>
     *     <li>magnitude less than 1e-20, zero included: {@code 0.00}</li>
     * </ul>
     * A negative value is formatted as its magnitude is, with the sign kept, so -5.0 is {@code -5.00}.
     *
     * @param d the value to format
     * @return the value as VCF text
     */
    public static String formatVCFDouble(final double d) {
        final double magnitude = Math.abs(d);
        final String format;
        final String fixed;
        if (magnitude < 1) {
            if (magnitude < 0.01) {
                if (magnitude >= 1e-20) {
                    format = "%.3e";
                    fixed = null;
                } else {
                    // return a zero format
                    return "0.00";
                }
            } else {
                format = "%.3f";
                fixed = formatFixedPoint(d, 3);
            }
        } else {
            format = "%.2f";
            fixed = formatFixedPoint(d, 2);
        }

        return fixed != null ? fixed : String.format(Locale.US, format, d);
    }

    /** Scaled magnitudes below this are exact in a long and have at least one fractional bit to round on. */
    private static final double MAX_FIXED_POINT_SCALED = 0x1p52;

    /**
     * How far, in ulps of the scaled magnitude, it must be from a rounding tie for {@link #formatFixedPoint} to
     * answer. The decimal {@link java.util.Formatter} rounds is within an ulp of {@code d}, which is at most two ulps
     * of {@code d} scaled, and scaling adds half an ulp; the rest is margin.
     */
    private static final int FIXED_POINT_TIE_MARGIN_ULPS = 8;

    /**
     * Formats {@code d} with 2 or 3 decimal places as {@code String.format(Locale.US, "%.2f", d)} or {@code "%.3f"}
     * would, without the cost of a {@link java.util.Formatter}, or returns null where it can't be sure of matching
     * it.  Formatter rounds the magnitude half up on the decimal digits of {@code Double.toString(d)}, which lie
     * within an ulp of {@code d}, and puts the sign in front.  So when the magnitude scaled by 100 or 1000 is clearly
     * away from a halfway point, rounding the scaled magnitude to the nearest integer gives the same digits.  Near a
     * halfway point, and for zero, NaN, infinities and very large values, it returns null.
     */
    private static String formatFixedPoint(final double d, final int decimalPlaces) {
        final long scale = decimalPlaces == 2 ? 100 : 1000;
        final double scaled = Math.abs(d) * scale;
        if (!(scaled > 0 && scaled < MAX_FIXED_POINT_SCALED)) {
            return null;
        }
        final double whole = Math.floor(scaled);
        final double fraction = scaled - whole;
        if (Math.abs(fraction - 0.5) <= FIXED_POINT_TIE_MARGIN_ULPS * Math.ulp(scaled)) {
            return null;
        }
        final long rounded = (long) whole + (fraction > 0.5 ? 1 : 0);

        final String fractionDigits = Long.toString(scale + rounded % scale); // leading 1 keeps the zeros
        final StringBuilder sb = new StringBuilder(24);
        if (d < 0) {
            sb.append('-');
        }
        return sb.append(rounded / scale)
                .append('.')
                .append(fractionDigits, 1, fractionDigits.length())
                .toString();
    }

    /** True for "", "." and a list of missing values such as ".,.": nothing but '.' and ','. */
    static boolean isMissingValue(final String s) {
        for (int i = 0; i < s.length(); i++) {
            final char c = s.charAt(i);
            if (c != '.' && c != ',') {
                return false;
            }
        }
        return true;
    }

    /*
     * Add the genotype data
     */
    public void addGenotypeData(
            final VariantContext vc,
            final Map<Allele, String> alleleMap,
            final List<String> genotypeFormatKeys,
            final StringBuilder builder) {
        try {
            appendGenotypeData(vc, alleleMap, genotypeFormatKeys, builder);
        } catch (final IOException err) {
            throw new RuntimeIOException("addGenotypeData failed", err);
        }
    }

    /**
     * Add the genotype Data to a java.lang.Appendable
     * @param vc the variant
     * @param alleleMap
     * @param genotypeFormatKeys
     * @param vcfoutput VCF output
     * @throws IOException
     */
    private void appendGenotypeData(
            final VariantContext vc,
            final Map<Allele, String> alleleMap,
            final List<String> genotypeFormatKeys,
            final Appendable vcfoutput)
            throws IOException {
        final int ploidy = vc.getMaxPloidy(2);

        // what each key is and how its values are percent-encoded, worked out once per record rather than per sample
        final int nKeys = genotypeFormatKeys.size();
        final String[] keys = genotypeFormatKeys.toArray(new String[nKeys]);
        final boolean[] isGenotypeKey = new boolean[nKeys];
        final boolean[] isFilterKey = new boolean[nKeys];
        final IntGenotypeFieldAccessors.Accessor[] accessors = new IntGenotypeFieldAccessors.Accessor[nKeys];
        final ValueEncoding[] encodings = percentEncode ? new ValueEncoding[nKeys] : null;
        for (int k = 0; k < nKeys; k++) {
            isGenotypeKey[k] = keys[k].equals(VCFConstants.FORMAT.GENOTYPE);
            isFilterKey[k] = !isGenotypeKey[k] && keys[k].equals(VCFConstants.FORMAT.GENOTYPE_FILTER);
            if (!isGenotypeKey[k] && !isFilterKey[k]) {
                accessors[k] = GENOTYPE_FIELD_ACCESSORS.getAccessor(keys[k]);
            }
            if (encodings != null) {
                encodings[k] = valueEncoding(this.header.getFormatHeaderLine(keys[k]));
            }
        }
        final boolean hasGenotypeKey = genotypeFormatKeys.contains(VCFConstants.FORMAT.GENOTYPE);

        final List<String> samples = this.header.getGenotypeSamples();
        final GenotypesContext genotypes = vc.getGenotypes();
        final boolean inSampleOrder = isInSampleOrder(genotypes, samples);

        // the GT code of no-call and of each of the record's alleles, for lookup by identity before alleleMap
        final Allele[] knownAlleles;
        final String[] knownCodes;
        if (hasGenotypeKey) {
            final List<Allele> recordAlleles = vc.getAlleles();
            knownAlleles = new Allele[recordAlleles.size() + 1];
            knownCodes = new String[knownAlleles.length];
            knownAlleles[0] = Allele.NO_CALL;
            for (int i = 0; i < recordAlleles.size(); i++) {
                knownAlleles[i + 1] = recordAlleles.get(i);
            }
            for (int i = 0; i < knownAlleles.length; i++) {
                knownCodes[i] = alleleMap.get(knownAlleles[i]);
            }
        } else {
            knownAlleles = NO_KNOWN_ALLELES;
            knownCodes = NO_KNOWN_CODES;
        }

        for (int s = 0; s < samples.size(); s++) {
            final String sample = samples.get(s);
            vcfoutput.append(VCFConstants.FIELD_SEPARATOR);

            Genotype g = inSampleOrder ? genotypes.get(s) : vc.getGenotype(sample);
            if (g == null) {
                g = GenotypeBuilder.createMissing(sample, ploidy);
            }

            final List<String> attrs = new ArrayList<>(nKeys);
            for (int k = 0; k < nKeys; k++) {
                final String field = keys[k];
                if (isGenotypeKey[k]) {
                    if (g.isAvailable()) {
                        writeGtField(knownAlleles, knownCodes, alleleMap, vcfoutput, g, leadingPhaseAllowed);
                    } else {
                        // no GT: a missing one, as htslib writes it
                        vcfoutput.append(VCFConstants.MISSING_VALUE_v4);
                    }
                    continue;

                } else {
                    final String outputValue;
                    if (isFilterKey[k]) {
                        outputValue = g.isFiltered() ? g.getFilters() : VCFConstants.PASSES_FILTERS_v4;
                    } else {
                        final IntGenotypeFieldAccessors.Accessor accessor = accessors[k];
                        if (accessor != null) {
                            final int[] intValues = accessor.getValues(g);
                            // an empty array (e.g. an empty AD) is missing, as the BCF writer writes it
                            if (intValues == null || intValues.length == 0) {
                                outputValue = VCFConstants.MISSING_VALUE_v4;
                            } else if (intValues.length == 1) { // fast path
                                outputValue = Integer.toString(intValues[0]);
                            } else {
                                final StringBuilder sb = new StringBuilder();
                                sb.append(intValues[0]);
                                for (int i = 1; i < intValues.length; i++) {
                                    sb.append(',');
                                    sb.append(intValues[i]);
                                }
                                outputValue = sb.toString();
                            }
                        } else {
                            outputValue = g.hasExtendedAttribute(field)
                                    ? formatVCFField(
                                            g.getExtendedAttribute(field),
                                            encodings == null ? ValueEncoding.NONE : encodings[k])
                                    : VCFConstants.MISSING_VALUE_v4;
                        }
                    }

                    if (outputValue != null) {
                        attrs.add(outputValue);
                    }
                }
            }

            // strip off trailing missing values
            if (!outputTrailingFormatFields) {
                for (int i = attrs.size() - 1; i >= 0; i--) {
                    if (isMissingValue(attrs.get(i))) {
                        attrs.remove(i);
                    } else {
                        break;
                    }
                }
            }

            // an empty sample column is not valid VCF
            if (attrs.isEmpty() && !hasGenotypeKey) {
                vcfoutput.append(VCFConstants.MISSING_VALUE_v4);
            }
            for (int i = 0; i < attrs.size(); i++) {
                if (i > 0 || hasGenotypeKey) {
                    vcfoutput.append(VCFConstants.GENOTYPE_FIELD_SEPARATOR);
                }
                vcfoutput.append(attrs.get(i));
            }
        }
    }

    /**
     * True if the genotypes are exactly the header's samples, in the header's order, so each can be taken by position
     * rather than through a map from sample name that the GenotypesContext builds for every record.  The header's
     * sample names are unique, so this also means no sample has two genotypes.
     */
    private static boolean isInSampleOrder(final GenotypesContext genotypes, final List<String> samples) {
        if (genotypes.size() != samples.size()) {
            return false;
        }
        for (int i = 0; i < samples.size(); i++) {
            if (!samples.get(i).equals(genotypes.get(i).getSampleName())) {
                return false;
            }
        }
        return true;
    }

    /**
     * write the encoded GT field for a Genotype, for a version of VCF before 4.4
     * @param alleleMap a mapping of Allele to GT allele value (from {@link #buildAlleleStrings(VariantContext)})
     * @param vcfoutput the appendable to write to, to avoid inefficiency due to string copying
     * @param g the genotoype to encode
     * @throws IOException if appending fails with an IOException
     * @throws IllegalStateException if the genotype {@link Genotype#needsLeadingPhaseIndicator() needs a leading
     *     phase indicator}, which those versions do not have
     */
    public static void writeGtField(final Map<Allele, String> alleleMap, final Appendable vcfoutput, final Genotype g)
            throws IOException {
        writeGtField(alleleMap, vcfoutput, g, false);
    }

    /**
     * write the encoded GT field for a Genotype
     * @param alleleMap a mapping of Allele to GT allele value (from {@link #buildAlleleStrings(VariantContext)})
     * @param vcfoutput the appendable to write to, to avoid inefficiency due to string copying
     * @param g the genotoype to encode
     * @param leadingPhaseIndicatorAllowed whether the VCF being written is 4.4 or later, where a GT may start with a
     *     phase indicator ({@code |0/1})
     * @throws IOException if appending fails with an IOException
     * @throws IllegalStateException if the genotype needs a leading phase indicator and it is not allowed: dropping
     *     it would silently change the first allele's phase
     */
    public static void writeGtField(
            final Map<Allele, String> alleleMap,
            final Appendable vcfoutput,
            final Genotype g,
            final boolean leadingPhaseIndicatorAllowed)
            throws IOException {
        writeGtField(NO_KNOWN_ALLELES, NO_KNOWN_CODES, alleleMap, vcfoutput, g, leadingPhaseIndicatorAllowed);
    }

    private static final Allele[] NO_KNOWN_ALLELES = new Allele[0];
    private static final String[] NO_KNOWN_CODES = new String[0];

    /**
     * {@link #writeGtField(Map, Appendable, Genotype, boolean)}, finding each allele's code among
     * {@code knownAlleles} by identity first, which is the same answer as alleleMap without hashing the allele's bases.
     */
    private static void writeGtField(
            final Allele[] knownAlleles,
            final String[] knownCodes,
            final Map<Allele, String> alleleMap,
            final Appendable vcfoutput,
            final Genotype g,
            final boolean leadingPhaseIndicatorAllowed)
            throws IOException {
        if (g.needsLeadingPhaseIndicator()) {
            if (!leadingPhaseIndicatorAllowed) {
                throw new IllegalStateException("The genotype of sample " + g.getSampleName() + " ("
                        + g.getGenotypeString()
                        + ") gives its first allele a phase that only VCF 4.4 and later can express");
            }
            vcfoutput.append(g.isAllelePhased(0) ? VCFConstants.PHASED : VCFConstants.UNPHASED);
        }
        writeAllele(g.getAllele(0), knownAlleles, knownCodes, alleleMap, vcfoutput);
        for (int i = 1; i < g.getPloidy(); i++) {
            vcfoutput.append(g.isAllelePhased(i) ? VCFConstants.PHASED : VCFConstants.UNPHASED);
            writeAllele(g.getAllele(i), knownAlleles, knownCodes, alleleMap, vcfoutput);
        }
    }

    /*
     * Create the info string; assumes that no values are null
     */
    private void writeInfoString(final Map<String, String> infoFields, final Appendable vcfoutput) throws IOException {
        if (infoFields.isEmpty()) {
            vcfoutput.append(VCFConstants.EMPTY_INFO_FIELD);
            return;
        }

        boolean isFirst = true;
        for (final Map.Entry<String, String> entry : infoFields.entrySet()) {
            if (isFirst) {
                isFirst = false;
            } else {
                vcfoutput.append(VCFConstants.INFO_FIELD_SEPARATOR);
            }

            vcfoutput.append(entry.getKey());

            if (!entry.getValue().isEmpty()) {
                final VCFInfoHeaderLine metaData = this.header.getInfoHeaderLine(entry.getKey());
                if (metaData == null
                        || metaData.getCountType() != VCFHeaderLineCount.INTEGER
                        || metaData.getCount() != 0) {
                    vcfoutput.append('=');
                    vcfoutput.append(entry.getValue());
                }
            }
        }
    }

    /**
     * Easy way to generate the GT field for a Genotype.  This will be less efficient than using
     * {@link #writeGtField(Map, Appendable, Genotype)} because of redundant Map initializations
     * @param vc a VariantContext which must contain g or the results are likely to be incorrect
     * @param g a Genotype in vc
     * @return a String containing the encoding of the GT field of g
     */
    public static String encodeGtField(VariantContext vc, Genotype g) {
        final StringBuilder builder = new StringBuilder();
        try {
            writeGtField(VCFEncoder.buildAlleleStrings(vc), builder, g);
        } catch (final IOException e) {
            throw new RuntimeException("Somehow we failed to append to a StringBuilder, this shouldn't happen.", e);
        }
        return builder.toString();
    }

    /**
     * return a Map containing Allele -> String(allele position) for all Alleles in VC
     * (as well as NO_CALL)
     * ex: A,T,TC -> { A:0, T:1, TC:2, NO_CALL:EMPTY_ALLELE}
     * This may be efficient when looking up values for many genotypes per VC
     */
    public static Map<Allele, String> buildAlleleStrings(final VariantContext vc) {
        final Map<Allele, String> alleleMap = new HashMap<>(vc.getAlleles().size() + 1);
        alleleMap.put(Allele.NO_CALL, VCFConstants.EMPTY_ALLELE); // convenience for lookup

        final List<Allele> alleles = vc.getAlleles();
        for (int i = 0; i < alleles.size(); i++) {
            alleleMap.put(alleles.get(i), String.valueOf(i));
        }

        return alleleMap;
    }

    private static void writeAllele(
            final Allele allele, final Map<Allele, String> alleleMap, final Appendable vcfOutput) throws IOException {
        final String encoding = alleleMap.get(allele);
        if (encoding == null) {
            throw new RuntimeException("Allele " + allele + " is not an allele in the variant context");
        }
        vcfOutput.append(encoding);
    }

    private static void writeAllele(
            final Allele allele,
            final Allele[] knownAlleles,
            final String[] knownCodes,
            final Map<Allele, String> alleleMap,
            final Appendable vcfOutput)
            throws IOException {
        for (int i = 0; i < knownAlleles.length; i++) {
            if (knownAlleles[i] == allele && knownCodes[i] != null) {
                vcfOutput.append(knownCodes[i]);
                return;
            }
        }
        writeAllele(allele, alleleMap, vcfOutput);
    }
}
