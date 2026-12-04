/*
 * Indexed BAM queries through a CSI index: BAMFileReader of htsjdk 5.0.0 with a CSIIndex, over
 * queries.bam (BamQueryDump's BAM, committed) and two CSIs of it that samtools 1.25 wrote
 * (`samtools index -c`, min shift 14, and `-m 10`), since htsjdk reads CSI and does not write it.
 *
 * CSI is not BAI with other parameters. Things worth measuring rather than reading:
 *
 *   - THERE IS NO LINEAR INDEX: the minimum offset is the l_offset of the lowest-level bin holding
 *     the start, else of the nearest sibling to its left, else of its parent, up to bin 0;
 *   - getStartOfLastLinearBin IS THE LAST BIN'S l_offset in the file, pseudo-bins included, which
 *     is where queryUnmapped starts;
 *   - THE BINS COME FROM min_shift AND depth, so the same query reads other chunks under -m 10.
 *
 * Output:
 *
 *     query\t<csi>/<label>\t<count>\t<names, space-separated, or ->
 *     err\t<csi>/<label>\t<class>\t<message>
 *
 * Usage: BamCsiQueryDump [<directory holding queries.bam and its .csi files>]
 */
import htsjdk.samtools.*;
import htsjdk.samtools.util.CloseableIterator;
import java.io.File;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;

public class BamCsiQueryDump {

    static SamReader reader;
    static String prefix;
    static File dir;

    static void query(final String label, final Function<SamReader, CloseableIterator<SAMRecord>> q) {
        try (CloseableIterator<SAMRecord> it = q.apply(reader)) {
            final List<String> names = new ArrayList<>();
            while (it.hasNext()) names.add(it.next().getReadName());
            System.out.println("query\t" + prefix + label + "\t" + names.size() + "\t"
                    + (names.isEmpty() ? "-" : String.join(" ", names)));
        } catch (final Exception e) {
            // The message names the BAM's path, which is the run's, not htsjdk's.
            System.out.println("err\t" + prefix + label + "\t" + e.getClass().getSimpleName() + "\t"
                    + String.valueOf(e.getMessage()).replace(dir.getPath(), "<dir>"));
        }
    }

    static QueryInterval[] iv(final int... v) {
        final QueryInterval[] out = new QueryInterval[v.length / 3];
        for (int i = 0; i < out.length; i++) out[i] = new QueryInterval(v[3 * i], v[3 * i + 1], v[3 * i + 2]);
        return out;
    }

    static void both(final String label, final int... v) {
        query(label + " overlapping", r -> r.query(iv(v), false));
        query(label + " contained", r -> r.query(iv(v), true));
    }

    public static void main(final String[] args) throws Exception {
        dir = new File(args.length > 0 ? args[0] : "/harness");
        final File bam = new File(dir, "queries.bam");
        final List<SAMRecord> records = new ArrayList<>();
        try (SamReader all = SamReaderFactory.makeDefault().validationStringency(ValidationStringency.SILENT).open(bam)) {
            for (final SAMRecord r : all) records.add(r);
        }
        for (final String csi : new String[] {"queries.m14.csi", "queries.m10.csi"}) {
            prefix = csi + "/";
            reader = SamReaderFactory.makeDefault()
                    .validationStringency(ValidationStringency.SILENT)
                    .open(SamInputResource.of(bam).index(new File(dir, csi)));
            both("chr1:1000-2000", 0, 1000, 2000);
            both("chr1:1-1", 0, 1, 1);
            both("chr1:50000-", 0, 50000, 0);
            both("chr1:199990-200000", 0, 199990, 200000);
            both("chr1:150000-150100", 0, 150000, 150100);
            both("chr1 whole", 0, 1, 0);
            both("three intervals", 0, 100, 200, 0, 5000, 6000, 1, 1, 100);
            both("chr2:1-0", 1, 1, 0);
            both("chr2 gap", 1, 5000, 30000);
            both("chr2:41000-41100", 1, 41000, 41100);
            both("chr3 placed unmapped", 2, 1, 0);
            both("chr3:6000-6000", 2, 6000, 6000);
            both("chr4 empty", 3, 1, 0);
            both("past the end", 0, 300000, 400000);
            both("no such reference", 7, 1, 100);
            for (int start = 1; start < 200000; start += 9973) {
                both("chr1:" + start + "-" + (start + 99), 0, start, start + 99);
            }
            query("start chr1 first", r -> r.queryAlignmentStart("chr1", records.get(0).getAlignmentStart()));
            query("start chr1 at 100000", r -> r.queryAlignmentStart("chr1", 100000));
            query("start chr2 at 1500", r -> r.queryAlignmentStart("chr2", records.stream()
                    .filter(x -> x.getReferenceIndex() == 1).skip(20).findFirst().get().getAlignmentStart()));
            query("start chr3 at 7000", r -> r.queryAlignmentStart("chr3", 7000));
            query("unmapped", SamReader::queryUnmapped);
            reader.close();
        }
    }
}
