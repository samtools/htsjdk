/*
 * Indexed BAM queries end to end: SamReader.query, queryAlignmentStart and queryUnmapped of
 * htsjdk 5.0.0, over a BAM and BAI it writes itself.
 *
 * A query is the index's chunks for each interval, merged, then a seek to each chunk start and a
 * read of records until the file pointer reaches the chunk's end, then a filter. Things the port
 * has to get right that no reading of the specification gives:
 *
 *   - A RECORD IS READ WHILE THE POINTER IS BEFORE THE CHUNK END, so the record that straddles
 *     the end is read and the filter decides;
 *   - OVERLAPPING COUNTS A PLACED UNMAPPED READ, which has a position and no length, and
 *     CONTAINED needs the whole alignment inside, so a read whose N-skip spans the interval
 *     overlaps it and is not contained;
 *   - AN OPEN END (end 0) RUNS TO THE END OF THE REFERENCE, and a reference with no reads, an
 *     interval past the reference's end, or a reference the index does not hold answers nothing;
 *   - TWO INTERVALS IN ONE WINDOW SHARE CHUNKS, which the merge reads once;
 *   - INTERVALS MUST BE OPTIMIZED: unsorted or overlapping ones are refused before any read;
 *   - queryUnmapped STARTS AT THE LAST LINEAR BIN and skips placed reads up to the first unplaced
 *     one.
 *
 * Output:
 *
 *     bam\t<file>\t<hex>
 *     bai\t<file>\t<hex>
 *     query\t<label>\t<count>\t<names, space-separated, or ->
 *     err\t<label>\t<class>\t<message>
 *
 * Usage: BamQueryDump
 */
import htsjdk.samtools.*;
import htsjdk.samtools.util.BlockCompressedOutputStream;
import htsjdk.samtools.util.CloseableIterator;
import htsjdk.samtools.util.zip.DeflaterFactory;
import java.io.File;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;

public class BamQueryDump {

    static String hex(final byte[] bytes) {
        final StringBuilder sb = new StringBuilder();
        for (final byte b : bytes) sb.append(String.format("%02x", b));
        return sb.toString();
    }

    static long state = 12345;

    static int next(final int bound) {
        state = state * 6364136223846793005L + 1442695040888963407L;
        return (int) ((state >>> 33) % bound);
    }

    static SAMRecord read(final SAMFileHeader h, final String name, final int ref,
                          final int start, final String cigar, final boolean unmapped) {
        final SAMRecord r = new SAMRecord(h);
        r.setReadName(name);
        r.setReferenceIndex(ref);
        r.setAlignmentStart(start);
        if (unmapped) {
            r.setReadUnmappedFlag(true);
            r.setMappingQuality(0);
            r.setCigarString("*");
        } else {
            r.setMappingQuality(60);
            r.setCigarString(cigar);
        }
        final int len = unmapped ? 40 : TextCigarCodec.decode(cigar).getReadLength();
        final byte[] bases = new byte[len];
        final byte[] quals = new byte[len];
        // Constant, so the golden stays small: the records still fill a dozen blocks.
        java.util.Arrays.fill(bases, (byte) 'A');
        java.util.Arrays.fill(quals, (byte) 30);
        r.setReadBases(bases);
        r.setBaseQualities(quals);
        return r;
    }

    static SamReader reader;

    static void query(final String label, final Function<SamReader, CloseableIterator<SAMRecord>> q) {
        try (CloseableIterator<SAMRecord> it = q.apply(reader)) {
            final List<String> names = new ArrayList<>();
            while (it.hasNext()) names.add(it.next().getReadName());
            System.out.println("query\t" + label + "\t" + names.size() + "\t"
                    + (names.isEmpty() ? "-" : String.join(" ", names)));
        } catch (final Exception e) {
            System.out.println("err\t" + label + "\t" + e.getClass().getSimpleName() + "\t" + e.getMessage());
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
        BlockCompressedOutputStream.setDefaultDeflaterFactory(new DeflaterFactory());

        final SAMFileHeader h = new SAMFileHeader();
        final SAMSequenceDictionary d = new SAMSequenceDictionary();
        d.addSequence(new SAMSequenceRecord("chr1", 200000));
        d.addSequence(new SAMSequenceRecord("chr2", 50000));
        d.addSequence(new SAMSequenceRecord("chr3", 20000));
        d.addSequence(new SAMSequenceRecord("chr4", 10000));
        h.setSequenceDictionary(d);
        h.setSortOrder(SAMFileHeader.SortOrder.coordinate);

        final List<SAMRecord> records = new ArrayList<>();
        final String[] cigars = {"50M", "100M", "10S40M", "20M5000N30M", "30M2D20M", "25M100000N25M"};
        int n = 0;
        // chr1: dense, with long N skips, so bins at several levels hold reads.
        for (int i = 0; i < 2500; i++) {
            final String cigar = cigars[next(cigars.length)];
            final int span = TextCigarCodec.decode(cigar).getReferenceLength();
            final int start = 1 + next(200000 - span);
            records.add(read(h, "r" + n++, 0, start, cigar, next(40) == 0));
        }
        // chr2: sparse, in two clusters.
        for (int i = 0; i < 300; i++) {
            final int start = (i < 150 ? 1000 : 40000) + next(2000);
            records.add(read(h, "r" + n++, 1, start, "50M", false));
        }
        // chr3: placed unmapped reads only. chr4: nothing.
        for (int i = 0; i < 5; i++) {
            records.add(read(h, "r" + n++, 2, 5000 + 1000 * i, null, true));
        }
        // Unplaced unmapped, at the end.
        for (int i = 0; i < 40; i++) {
            records.add(read(h, "r" + n++, -1, 0, null, true));
        }
        records.sort(new SAMRecordCoordinateComparator());

        final File bam = File.createTempFile("bam-query-dump-", ".bam");
        bam.deleteOnExit();
        final SAMFileWriter w = new SAMFileWriterFactory()
                .setCreateIndex(true)
                .setCreateMd5File(false)
                .setUseAsyncIo(false)
                .makeBAMWriter(h, true, bam);
        for (final SAMRecord r : records) w.addAlignment(r);
        w.close();
        final File bai = new File(bam.getPath().replaceAll("\\.bam$", ".bai"));
        bai.deleteOnExit();
        System.out.println("bam\tqueries\t" + hex(Files.readAllBytes(bam.toPath())));
        System.out.println("bai\tqueries\t" + hex(Files.readAllBytes(bai.toPath())));

        reader = SamReaderFactory.makeDefault()
                .validationStringency(ValidationStringency.SILENT)
                .open(SamInputResource.of(bam).index(bai));

        both("chr1:1000-2000", 0, 1000, 2000);
        both("chr1:1-1", 0, 1, 1);
        both("chr1:50000-", 0, 50000, 0);
        both("chr1:199990-200000", 0, 199990, 200000);
        both("chr1:150000-150100", 0, 150000, 150100);
        both("chr1 whole", 0, 1, 0);
        both("three intervals", 0, 100, 200, 0, 5000, 6000, 1, 1, 100);
        both("abutting", 0, 3000, 3999, 0, 4000, 5000);
        both("two in one window", 0, 1000, 1100, 0, 1200, 1300);
        both("chr2:1-0", 1, 1, 0);
        both("chr2 gap", 1, 5000, 30000);
        both("chr3 placed unmapped", 2, 1, 0);
        both("chr3:6000-6000", 2, 6000, 6000);
        both("chr4 empty", 3, 1, 0);
        both("past the end", 0, 300000, 400000);
        both("no such reference", 7, 1, 100);
        both("unsorted", 0, 5000, 6000, 0, 100, 200);
        both("overlapping intervals", 0, 100, 200, 0, 150, 300);
        query("none", r -> r.query(new QueryInterval[0], false));
        query("start chr1 first", r -> r.queryAlignmentStart("chr1", records.get(0).getAlignmentStart()));
        query("start chr1 at 100000", r -> r.queryAlignmentStart("chr1", 100000));
        query("start chr2 at 1500", r -> r.queryAlignmentStart("chr2", records.stream()
                .filter(x -> x.getReferenceIndex() == 1).skip(20).findFirst().get().getAlignmentStart()));
        query("start chr3 at 7000", r -> r.queryAlignmentStart("chr3", 7000));
        query("start chr4", r -> r.queryAlignmentStart("chr4", 1));
        query("unmapped", SamReader::queryUnmapped);
        reader.close();
    }
}
