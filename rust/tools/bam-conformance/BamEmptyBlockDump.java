/*
 * What htsjdk 5.0.0's SamReader does with an empty BGZF block that is not the last one.
 *
 * 5.0.0's BlockCompressedInputStream.read(buf, off, len) returns -1 when a call starts with the
 * current block used up and the next block empty, and returns short when it meets an empty
 * block after copying something; the following call then reads past it. BAMFileReader reads
 * each header and record field with its own call, so an empty block is invisible inside a
 * field, ends the records silently where a record's length is read, and is a premature EOF
 * anywhere else; two in a row inside a field act like one at its end.
 *
 * Output: raw <TAB> - <TAB> <hex of the uncompressed BAM: one @SQ, records r1 r2 r3>
 *         case <TAB> <name> <TAB> <offset:count,...> <TAB> ok <names> | err <class> after <names>
 * where each offset is into the uncompressed BAM and count empty blocks sit there. The Rust
 * side rebuilds the BGZF from the raw bytes and the cuts, so the deflater does not matter.
 */

import htsjdk.samtools.*;
import htsjdk.samtools.util.BlockCompressedInputStream;
import htsjdk.samtools.util.BlockCompressedOutputStream;
import htsjdk.samtools.util.BlockCompressedStreamConstants;
import java.io.*;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.file.Files;
import java.util.*;

public class BamEmptyBlockDump {

    static String hex(final byte[] b) {
        final StringBuilder sb = new StringBuilder();
        for (final byte x : b) sb.append(String.format("%02x", x & 0xff));
        return sb.toString();
    }

    static byte[] deflate(final byte[] raw, final int from, final int to) throws IOException {
        if (from == to) return new byte[0];
        final ByteArrayOutputStream out = new ByteArrayOutputStream();
        final BlockCompressedOutputStream bc = new BlockCompressedOutputStream(out, (File) null);
        bc.write(raw, from, to - from);
        bc.flush();
        final byte[] b = out.toByteArray();
        return b; // flush() wrote the data blocks; the terminator only comes with close()
    }

    static String run(final byte[] raw, final int[][] cuts, final File dir, final String name) throws IOException {
        final ByteArrayOutputStream file = new ByteArrayOutputStream();
        int at = 0;
        for (final int[] cut : cuts) {
            file.write(deflate(raw, at, cut[0]));
            for (int i = 0; i < cut[1]; i++) file.write(BlockCompressedStreamConstants.EMPTY_GZIP_BLOCK);
            at = cut[0];
        }
        file.write(deflate(raw, at, raw.length));
        file.write(BlockCompressedStreamConstants.EMPTY_GZIP_BLOCK);
        final File f = new File(dir, name + ".bam");
        Files.write(f.toPath(), file.toByteArray());
        final List<String> names = new ArrayList<>();
        try (SamReader r = SamReaderFactory.makeDefault()
                .validationStringency(ValidationStringency.SILENT)
                .open(f)) {
            for (final SAMRecord rec : r) names.add(rec.getReadName());
            return "ok " + String.join(",", names);
        } catch (final Exception e) {
            return "err " + e.getClass().getSimpleName() + " after " + String.join(",", names);
        }
    }

    public static void main(final String[] args) throws IOException {
        final File dir = Files.createTempDirectory("bam-empty").toFile();
        final SAMFileHeader h = new SAMFileHeader();
        h.addSequence(new SAMSequenceRecord("chr1", 1000));
        h.setSortOrder(SAMFileHeader.SortOrder.unsorted);
        final File plain = new File(dir, "plain.bam");
        try (SAMFileWriter w = new SAMFileWriterFactory().makeBAMWriter(h, true, plain)) {
            for (int i = 1; i <= 3; i++) {
                final SAMRecord r = new SAMRecord(h);
                r.setReadName("r" + i);
                r.setReferenceIndex(0);
                r.setAlignmentStart(10 * i);
                r.setCigarString("4M");
                r.setMappingQuality(30);
                r.setReadBases("ACGT".getBytes());
                r.setBaseQualities(new byte[] {30, 30, 30, 30});
                w.addAlignment(r);
            }
        }
        final byte[] raw;
        try (InputStream in = new BlockCompressedInputStream(plain)) {
            raw = in.readAllBytes();
        }
        System.out.println("raw\t-\t" + hex(raw));

        // Where the header ends and each record starts.
        final ByteBuffer bb = ByteBuffer.wrap(raw).order(ByteOrder.LITTLE_ENDIAN);
        int p = 8 + bb.getInt(4);
        final int nRef = bb.getInt(p);
        final int nRefAt = p;
        p += 4;
        final int seqNameLenAt = p;
        for (int i = 0; i < nRef; i++) p += 4 + bb.getInt(p) + 4;
        final int r1 = p;
        final int r2 = r1 + 4 + bb.getInt(r1);
        final int r3 = r2 + 4 + bb.getInt(r2);

        final Object[][] cases = {
            {"none", new int[][] {}},
            {"at_start", new int[][] {{0, 1}}},
            {"inside_magic", new int[][] {{2, 1}}},
            {"after_magic", new int[][] {{4, 1}}},
            {"inside_text", new int[][] {{10, 1}}},
            {"inside_text_twice", new int[][] {{10, 2}}},
            {"at_ref_count", new int[][] {{nRefAt, 1}}},
            {"at_ref_name", new int[][] {{seqNameLenAt + 4, 1}}},
            {"at_ref_name_nul", new int[][] {{seqNameLenAt + 4 + bb.getInt(seqNameLenAt) - 1, 1}}},
            {"before_records", new int[][] {{r1, 1}}},
            {"before_records_twice", new int[][] {{r1, 2}}},
            {"before_records_three_times", new int[][] {{r1, 3}}},
            {"record_boundary", new int[][] {{r2, 1}}},
            {"record_boundary_twice", new int[][] {{r2, 2}}},
            {"inside_length", new int[][] {{r2 + 2, 1}}},
            {"inside_length_twice", new int[][] {{r2 + 2, 2}}},
            {"after_length", new int[][] {{r2 + 4, 1}}},
            {"after_position", new int[][] {{r2 + 12, 1}}},
            {"after_name_length", new int[][] {{r2 + 13, 1}}},
            {"after_bin", new int[][] {{r2 + 16, 1}}},
            {"inside_rest", new int[][] {{r2 + 37, 1}}},
            {"inside_rest_twice", new int[][] {{r2 + 37, 2}}},
            {"inside_position_twice", new int[][] {{r2 + 10, 2}}},
            {"two_apart", new int[][] {{r2 + 2, 1}, {r2 + 37, 1}}},
            {"last_record_boundary", new int[][] {{r3, 1}}},
            {"after_last_length", new int[][] {{r3 + 4, 1}}},
            {"inside_last_rest_twice", new int[][] {{r3 + 37, 2}}},
            {"at_end", new int[][] {{raw.length, 1}}},
        };
        for (final Object[] c : cases) {
            final int[][] cuts = (int[][]) c[1];
            final StringBuilder spec = new StringBuilder();
            for (final int[] cut : cuts) spec.append(spec.length() == 0 ? "" : ",").append(cut[0]).append(':').append(cut[1]);
            System.out.println("case\t" + c[0] + "\t" + (spec.length() == 0 ? "-" : spec) + "\t" + run(raw, cuts, dir, (String) c[0]));
        }
    }
}
