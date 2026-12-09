package htsjdk.samtools;

import htsjdk.HtsjdkTest;
import htsjdk.samtools.util.CollectionUtil;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.stream.Collectors;
import org.testng.Assert;
import org.testng.annotations.Test;

public class SAMFileWriterTest extends HtsjdkTest {
    @Test
    public void testWritingPresortedData() throws Exception {
        final SAMRecordSetBuilder builder = new SAMRecordSetBuilder(false, SAMFileHeader.SortOrder.queryname);
        builder.addFrag("q1", 0, 1000, false);
        builder.addFrag("q2", 0, 1000, false);
        builder.addFrag("q3", 0, 1000, false);
        builder.addFrag("q4", 0, 1000, false);
        builder.addFrag("q5", 0, 1000, false);
        builder.addFrag("q6", 0, 1000, false);
        builder.addFrag("q7", 0, 1000, false);
        builder.addFrag("q8", 0, 1000, false);
        builder.addFrag("q9", 0, 1000, false);
        builder.addFrag("q10", 0, 1000, false);

        // First check that it all fails when writing without turning off checking
        for (final String ext : CollectionUtil.makeList(".sam", ".bam")) {
            final Path file = Files.createTempFile("test.", ext);
            final SAMFileWriter writer = new SAMFileWriterFactory().makeSAMOrBAMWriter(builder.getHeader(), true, file);

            try {
                builder.forEach(writer::addAlignment);
                writer.close();
                Assert.fail("Should have thrown an exception on out of order records to a " + ext + " file.");
            } catch (IllegalArgumentException e) {
                Assert.assertTrue(e.getMessage().contains("Alignments added out of order"));
            }
        }

        // Then test that it succeeds with checking turned off
        for (final String ext : CollectionUtil.makeList(".sam", ".bam")) {
            final Path file = Files.createTempFile("test.", ext);
            final SAMFileWriter writer = new SAMFileWriterFactory().makeSAMOrBAMWriter(builder.getHeader(), true, file);
            writer.setSortOrderChecking(false);
            builder.forEach(writer::addAlignment);
            writer.close();

            // Read the file back and ensure the records are in the right order
            final SamReader in = SamReaderFactory.makeDefault().open(file);
            final List<SAMRecord> recs = in.iterator().stream().collect(Collectors.toList());
            Assert.assertEquals(recs, builder.getRecords());
            Assert.assertEquals(recs.get(0).getReadName(), "q1");
            Assert.assertEquals(recs.get(9).getReadName(), "q10");
        }
    }

    @Test
    public void testOutOfOrderMessageNamesPrecedingCoordinateRecord() throws Exception {
        final SAMRecordSetBuilder builder = new SAMRecordSetBuilder(false, SAMFileHeader.SortOrder.coordinate);
        builder.addFrag("q1", 0, 100, false);
        builder.addFrag("q2", 0, 500, false);
        builder.addFrag("q3", 0, 200, false); // out of order relative to q2

        for (final String ext : CollectionUtil.makeList(".sam", ".bam")) {
            final Path file = Files.createTempFile("test.", ext);
            file.toFile().deleteOnExit();
            final SAMFileWriter writer = new SAMFileWriterFactory().makeSAMOrBAMWriter(builder.getHeader(), true, file);

            try {
                builder.forEach(writer::addAlignment);
                writer.close();
                Assert.fail("Should have thrown an exception on out of order records to a " + ext + " file.");
            } catch (IllegalArgumentException e) {
                // The message must name the record that precedes the offending one, not the offending
                // record twice.
                Assert.assertTrue(
                        e.getMessage().contains("Offending records are at [chr1:500] and [chr1:200]"),
                        "Unexpected message for a " + ext + " file: " + e.getMessage());
            } finally {
                writer.close();
            }
        }
    }

    @Test
    public void testOutOfOrderMessageNamesPrecedingQuerynameRecord() throws Exception {
        final SAMRecordSetBuilder builder = new SAMRecordSetBuilder(false, SAMFileHeader.SortOrder.queryname);
        builder.addFrag("q1", 0, 1000, false);
        builder.addFrag("q3", 0, 1000, false);
        builder.addFrag("q2", 0, 1000, false); // out of order relative to q3

        for (final String ext : CollectionUtil.makeList(".sam", ".bam")) {
            final Path file = Files.createTempFile("test.", ext);
            file.toFile().deleteOnExit();
            final SAMFileWriter writer = new SAMFileWriterFactory().makeSAMOrBAMWriter(builder.getHeader(), true, file);

            try {
                builder.forEach(writer::addAlignment);
                writer.close();
                Assert.fail("Should have thrown an exception on out of order records to a " + ext + " file.");
            } catch (IllegalArgumentException e) {
                Assert.assertTrue(
                        e.getMessage().contains("Offending records are at [q3] and [q2]"),
                        "Unexpected message for a " + ext + " file: " + e.getMessage());
            } finally {
                writer.close();
            }
        }
    }

    @Test
    public void testWritingUnknownSortOrderWithoutPresorted() throws Exception {
        final SAMRecordSetBuilder builder = new SAMRecordSetBuilder(false, SAMFileHeader.SortOrder.unknown);
        builder.addFrag("q3", 0, 3000, false);
        builder.addFrag("q1", 0, 1000, false);
        builder.addFrag("q2", 0, 2000, false);

        for (final String ext : CollectionUtil.makeList(".sam", ".bam")) {
            final Path file = Files.createTempFile("test.", ext);
            try (final SAMFileWriter writer =
                    new SAMFileWriterFactory().makeSAMOrBAMWriter(builder.getHeader(), false, file)) {
                builder.forEach(writer::addAlignment);
            }

            // Nothing to sort by, so the records come back in the order they were added
            try (final SamReader in = SamReaderFactory.makeDefault().open(file)) {
                Assert.assertEquals(in.getFileHeader().getSortOrder(), SAMFileHeader.SortOrder.unknown);
                Assert.assertEquals(in.iterator().stream().collect(Collectors.toList()), builder.getRecords());
            }
        }
    }
}
