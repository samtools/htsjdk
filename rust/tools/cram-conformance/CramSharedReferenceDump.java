/*
 * One ReferenceSource shared by two CRAM readers whose @SQ orders differ, as htsjdk 5.0.0 has it.
 *
 * SamReaderFactory.referenceSequence(fa) builds one ReferenceSource for every open() from that
 * factory, which is how Picard opens its inputs. 5.0.0's ReferenceSource caches the last contig
 * by sequence index alone, so the second reader is handed the first reader's contig 0 and the
 * slice's reference MD5 check refuses it.
 *
 * The reference is c1 = 40 A, c2 = 40 C. A has @SQ c1,c2 and B has c2,c1 (or c1,c2 for the
 * control); each holds one 8M read at 1 on contig 0 that matches it.
 *
 * Output: <case> <TAB> ok A <rname> <bases> B <rname> <bases> | err <exception class>
 */

import htsjdk.samtools.*;
import java.io.*;
import java.nio.file.*;

public class CramSharedReferenceDump {

    static File cram(final File dir, final String name, final File fa, final String[] order) throws IOException {
        final SAMFileHeader h = new SAMFileHeader();
        for (final String c : order) h.addSequence(new SAMSequenceRecord(c, 40));
        h.setSortOrder(SAMFileHeader.SortOrder.coordinate);
        final File f = new File(dir, name + ".cram");
        try (SAMFileWriter w = new SAMFileWriterFactory().makeCRAMWriter(h, new FileOutputStream(f), fa.toPath())) {
            final SAMRecord r = new SAMRecord(h);
            r.setReadName(name);
            r.setReferenceIndex(0);
            r.setAlignmentStart(1);
            r.setCigarString("8M");
            r.setMappingQuality(30);
            r.setReadBases((order[0].equals("c1") ? "AAAAAAAA" : "CCCCCCCC").getBytes());
            r.setBaseQualities(new byte[] {30, 30, 30, 30, 30, 30, 30, 30});
            w.addAlignment(r);
        }
        return f;
    }

    static SamReaderFactory factory(final File fa) {
        return SamReaderFactory.makeDefault().validationStringency(ValidationStringency.SILENT).referenceSequence(fa);
    }

    static void run(final String name, final File a, final File b, final SamReaderFactory fa, final SamReaderFactory fb) {
        String out;
        try (SamReader ra = fa.open(a); SamReader rb = fb.open(b)) {
            final SAMRecord x = ra.iterator().next();
            final SAMRecord y = rb.iterator().next();
            out = "ok A " + x.getReferenceName() + " " + x.getReadString() + " B " + y.getReferenceName() + " "
                    + y.getReadString();
        } catch (final Exception e) {
            out = "err " + e.getClass().getName();
        }
        System.out.println(name + "\t" + out);
    }

    public static void main(final String[] args) throws IOException {
        final File dir = Files.createTempDirectory("shared-ref").toFile();
        final File fa = new File(dir, "r.fa");
        Files.writeString(fa.toPath(), ">c1\n" + "A".repeat(40) + "\n>c2\n" + "C".repeat(40) + "\n");
        Files.writeString(new File(dir, "r.fa.fai").toPath(), "c1\t40\t4\t40\t41\nc2\t40\t49\t40\t41\n");
        final File a = cram(dir, "A", fa, new String[] {"c1", "c2"});
        final File b = cram(dir, "B", fa, new String[] {"c2", "c1"});
        final File same = cram(dir, "S", fa, new String[] {"c1", "c2"});
        run("separate", a, b, factory(fa), factory(fa));
        final SamReaderFactory shared = factory(fa);
        run("shared", a, b, shared, shared);
        final SamReaderFactory sharedSame = factory(fa);
        run("shared_same_order", a, same, sharedSame, sharedSame);
    }
}
