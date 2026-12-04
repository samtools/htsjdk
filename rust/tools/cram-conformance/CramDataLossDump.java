/*
 * The CRAM inputs htsjdk 5.0.0 loses data on, written and read back by 5.0.0 itself.
 *
 * htsjdk 6.0.0 fixed six of them (#1837, #1843, #1840, #1887, #1891, #1876). htsjdk-rs matches
 * 5.0.0, the htsjdk GATK 4.7.0.0 and Picard 3.5.0 ship, so these rows are what it must lose too:
 *
 *   - A MAPPED READ WITH SEQ `*` is read back `0M`, and its NM and MD are dropped unchecked;
 *   - UNSIGNED `B` ARRAYS (`B:C`, `B:S`, `B:I`) are written signed;
 *   - A `Z` TAG WITH A CHAR PAST 0x7F is written with `?` for it. (A read name with one is left
 *     out: 5.0.0's name tokeniser writes each char's low byte and then cannot read its own CRAM
 *     back, a `BufferOverflowException` that hangs on the JVM's default charset);
 *   - AN UNPAIRED READ'S 0x2, 0x8, 0x20 AND 0x40 FLAGS and its RNEXT and PNEXT are dropped;
 *   - AN `RG` TAG NAMING NO `@RG` LINE is dropped;
 *   - A CRAM WITH AN EOF CONTAINER PARTWAY THROUGH (`samtools cat` before 1.13) ends there.
 *
 * Each case is one record, given as the SAM line both sides parse; `high-byte-tag` then sets a `Z`
 * tag to a string with U+00E9, which SAM text in ASCII cannot carry. Written with
 * `makeCRAMWriter` against a reference written beside it, read back with `SamReaderFactory` at
 * SILENT. Chars past 0x7F in a `back` row are written `\\uXXXX`, so the rows are ASCII.
 *
 * Output:
 *
 *     ref\t<name>\t<bases>
 *     in\t<label>\t<SAM line>
 *     cram\t<label>\t<hex of the CRAM 5.0.0 wrote>
 *     back\t<label>\t<count>\t<each record's getSAMString(), trimmed, joined by |>
 *     err\t<label>\t<stage>\t<class>: <message>
 *
 * Usage: CramDataLossDump
 */

import htsjdk.samtools.SAMFileHeader;
import htsjdk.samtools.SAMFileWriter;
import htsjdk.samtools.SAMFileWriterFactory;
import htsjdk.samtools.SAMRecord;
import htsjdk.samtools.SamInputResource;
import htsjdk.samtools.SamReader;
import htsjdk.samtools.SamReaderFactory;
import htsjdk.samtools.ValidationStringency;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

public class CramDataLossDump {

    static final String HEADER = "@HD\tVN:1.6\tSO:coordinate\n@SQ\tSN:chr1\tLN:2000\n@RG\tID:rg1\tSM:s\n";
    static String bases;
    static File reference;

    public static void main(final String[] args) throws Exception {
        System.out.println("# CramDataLossDump: what htsjdk 5.0.0 loses writing and reading CRAM");
        bases = contig(2000, 7);
        final Path dir = Files.createTempDirectory("cram-data-loss");
        reference = dir.resolve("ref.fa").toFile();
        Files.write(reference.toPath(), (">chr1\n" + bases + "\n").getBytes(StandardCharsets.US_ASCII));
        Files.write(dir.resolve("ref.fa.fai"), "chr1\t2000\t6\t2000\t2001\n".getBytes(StandardCharsets.US_ASCII));
        System.out.println("ref\tchr1\t" + bases);

        final String q = "IIIIIIIIII";
        write("no-sequence", "ns\t0\tchr1\t100\t30\t10M\t*\t0\t0\t*\t*\tNM:i:1\tMD:Z:4A5\tRG:Z:rg1");
        write("unsigned-arrays", "ua\t0\tchr1\t200\t30\t10M\t*\t0\t0\t" + at(200) + "\t" + q
                + "\tXC:B:C,1,200\tXS:B:S,1,60000\tXI:B:I,1,4000000000\tRG:Z:rg1");
        write("high-byte-tag", "hb\t0\tchr1\t300\t30\t10M\t*\t0\t0\t" + at(300) + "\t" + q + "\tRG:Z:rg1");
        write("unpaired-mate-fields", "um\t106\tchr1\t400\t30\t10M\t=\t450\t0\t" + at(400) + "\t" + q + "\tRG:Z:rg1");
        write("orphan-rg", "or\t0\tchr1\t500\t30\t10M\t*\t0\t0\t" + at(500) + "\t" + q + "\tRG:Z:nope");

        // Two CRAMs joined as `samtools cat` before 1.13 joined them: the first whole, EOF
        // container included, then the second's containers after its SAM header container.
        final byte[] first = cram(List.of(parse("m1\t0\tchr1\t600\t30\t10M\t*\t0\t0\t" + at(600) + "\t" + q)));
        final byte[] second = cram(List.of(parse("m2\t0\tchr1\t700\t30\t10M\t*\t0\t0\t" + at(700) + "\t" + q)));
        final int skip = afterHeaderContainer(second);
        final byte[] joined = Arrays.copyOf(first, first.length + second.length - skip);
        System.arraycopy(second, skip, joined, first.length, second.length - skip);
        System.out.println("cram\tmid-file-eof\t" + hex(joined));
        back("mid-file-eof", joined);
    }

    static void write(final String label, final String line) {
        System.out.println("in\t" + label + "\t" + line);
        final byte[] bytes;
        try {
            final SAMRecord record = parse(line);
            if (label.equals("high-byte-tag")) {
                record.setAttribute("XZ", "caf\u00e9");
            }
            bytes = cram(List.of(record));
        } catch (final Exception e) {
            System.out.println("err\t" + label + "\twrite\t" + e.getClass().getName() + ": " + e.getMessage());
            return;
        }
        System.out.println("cram\t" + label + "\t" + hex(bytes));
        back(label, bytes);
    }

    static void back(final String label, final byte[] bytes) {
        final List<String> lines = new ArrayList<>();
        try (final SamReader reader = SamReaderFactory.makeDefault()
                .validationStringency(ValidationStringency.SILENT)
                .referenceSequence(reference)
                .open(SamInputResource.of(new ByteArrayInputStream(bytes)))) {
            for (final SAMRecord record : reader) {
                lines.add(escape(record.getSAMString().trim()));
            }
        } catch (final Exception e) {
            System.out.println("err\t" + label + "\tread\t" + e.getClass().getName() + ": " + e.getMessage());
            return;
        }
        System.out.println("back\t" + label + "\t" + lines.size() + "\t" + String.join("|", lines));
    }

    static SAMRecord parse(final String line) throws Exception {
        final byte[] text = (HEADER + line + "\n").getBytes(StandardCharsets.US_ASCII);
        try (final SamReader reader = SamReaderFactory.makeDefault()
                .validationStringency(ValidationStringency.SILENT)
                .open(SamInputResource.of(new ByteArrayInputStream(text)))) {
            return reader.iterator().next();
        }
    }

    static byte[] cram(final List<SAMRecord> records) throws Exception {
        final SAMFileHeader header = records.get(0).getHeader();
        final ByteArrayOutputStream out = new ByteArrayOutputStream();
        final SAMFileWriter writer = new SAMFileWriterFactory().makeCRAMWriter(header, out, reference);
        for (final SAMRecord record : records) {
            writer.addAlignment(record);
        }
        writer.close();
        return out.toByteArray();
    }

    /** The 26-byte file definition, then the SAM header container: its length and its header. */
    static int afterHeaderContainer(final byte[] cram) {
        int at = 26;
        final int length = (cram[at] & 0xff) | (cram[at + 1] & 0xff) << 8 | (cram[at + 2] & 0xff) << 16
                | (cram[at + 3] & 0xff) << 24;
        at += 4;
        // reference id, start, span, records (ITF8), counter (LTF8), bases (LTF8), blocks (ITF8),
        // landmarks (an ITF8 count of ITF8s), then the CRC32.
        for (int i = 0; i < 4; i++) at = itf8(cram, at);
        for (int i = 0; i < 2; i++) at = ltf8(cram, at);
        at = itf8(cram, at);
        final int landmarks = itf8Value(cram, at);
        at = itf8(cram, at);
        for (int i = 0; i < landmarks; i++) at = itf8(cram, at);
        return at + 4 + length;
    }

    static int itf8(final byte[] b, final int at) {
        final int first = b[at] & 0xff;
        if ((first & 0x80) == 0) return at + 1;
        if ((first & 0x40) == 0) return at + 2;
        if ((first & 0x20) == 0) return at + 3;
        if ((first & 0x10) == 0) return at + 4;
        return at + 5;
    }

    static int itf8Value(final byte[] b, final int at) {
        final int first = b[at] & 0xff;
        if ((first & 0x80) == 0) return first;
        if ((first & 0x40) == 0) return (first & 0x7f) << 8 | (b[at + 1] & 0xff);
        throw new IllegalStateException("more landmarks than this dump reads");
    }

    static int ltf8(final byte[] b, final int at) {
        final int first = b[at] & 0xff;
        int n = 1;
        for (int mask = 0x80; mask != 0 && (first & mask) != 0; mask >>= 1) n++;
        return at + Math.min(n, 9);
    }

    static String at(final int start) {
        return bases.substring(start - 1, start - 1 + 10);
    }

    /** The linear congruential walk over ACGT that the port's CRAM tests use. */
    static String contig(final int length, final long seed) {
        long x = seed;
        final StringBuilder out = new StringBuilder();
        for (int i = 0; i < length; i++) {
            x = x * 6364136223846793005L + 1442695040888963407L;
            out.append("ACGT".charAt((int) ((x >>> 33) % 4)));
        }
        return out.toString();
    }

    static String escape(final String s) {
        final StringBuilder out = new StringBuilder();
        for (final char c : s.toCharArray()) {
            if (c < 0x80) out.append(c);
            else out.append(String.format("\\u%04x", (int) c));
        }
        return out.toString();
    }

    static String hex(final byte[] bytes) {
        final StringBuilder out = new StringBuilder();
        for (final byte b : bytes) out.append(String.format("%02x", b & 0xff));
        return out.toString();
    }
}
