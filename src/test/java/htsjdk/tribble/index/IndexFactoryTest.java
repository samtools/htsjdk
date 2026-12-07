/*
 * The MIT License
 *
 * Copyright (c) 2013 The Broad Institute
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in
 * all copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
 * THE SOFTWARE.
 */
package htsjdk.tribble.index;

import com.google.common.jimfs.Configuration;
import com.google.common.jimfs.Jimfs;
import htsjdk.HtsjdkTest;
import htsjdk.samtools.SAMSequenceDictionary;
import htsjdk.samtools.SAMSequenceRecord;
import htsjdk.samtools.util.IOUtil;
import htsjdk.samtools.util.Interval;
import htsjdk.tribble.AbstractFeatureReader;
import htsjdk.tribble.AsciiFeatureCodec;
import htsjdk.tribble.SimpleFeature;
import htsjdk.tribble.TestUtils;
import htsjdk.tribble.Tribble;
import htsjdk.tribble.TribbleException;
import htsjdk.tribble.VCFRedirectCodec;
import htsjdk.tribble.bed.BEDCodec;
import htsjdk.tribble.gff.Gff3Codec;
import htsjdk.tribble.index.tabix.TabixFormat;
import htsjdk.tribble.index.tabix.TabixIndex;
import htsjdk.tribble.readers.LineIterator;
import htsjdk.variant.bcf2.BCF2Codec;
import htsjdk.variant.bcf2.BCFFileReader;
import htsjdk.variant.bcf2.BCFVersion;
import htsjdk.variant.variantcontext.Allele;
import htsjdk.variant.variantcontext.VariantContext;
import htsjdk.variant.variantcontext.VariantContextBuilder;
import htsjdk.variant.variantcontext.writer.Options;
import htsjdk.variant.variantcontext.writer.VariantContextWriter;
import htsjdk.variant.variantcontext.writer.VariantContextWriterBuilder;
import htsjdk.variant.vcf.VCFCodec;
import htsjdk.variant.vcf.VCFFileReader;
import htsjdk.variant.vcf.VCFHeader;
import java.io.IOException;
import java.nio.file.FileSystem;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.Set;
import org.testng.Assert;
import org.testng.annotations.DataProvider;
import org.testng.annotations.Test;

/**
 * User: jacob
 * Date: 2012-Aug-23
 */
public class IndexFactoryTest extends HtsjdkTest {

    @DataProvider(name = "bedDataProvider")
    public Object[][] getLinearIndexFactoryTypes() {
        return new Object[][] {
            {Path.of(TestUtils.DATA_DIR, "bed/Unigene.sample.bed")},
            {Path.of(TestUtils.DATA_DIR, "bed/Unigene.sample.bed.gz")}
        };
    }

    @Test(dataProvider = "bedDataProvider")
    public void testCreateLinearIndexFromBED(final Path inputBEDFIle) {
        Index index = IndexFactory.createLinearIndex(inputBEDFIle, new BEDCodec());
        String chr = "chr2";

        Assert.assertTrue(index.getSequenceNames().contains(chr));
        Assert.assertTrue(index.containsChromosome(chr));
        Assert.assertEquals(1, index.getSequenceNames().size());
        List<Block> blocks = index.getBlocks(chr, 1, 50);
        Assert.assertEquals(1, blocks.size());

        Block block = blocks.get(0);
        Assert.assertEquals(78, block.getSize());
    }

    @Test(expectedExceptions = TribbleException.MalformedFeatureFile.class, dataProvider = "indexFactoryProvider")
    public void testCreateIndexUnsorted(IndexFactory.IndexType type) {
        final Path unsortedBedFile = Path.of(TestUtils.DATA_DIR, "bed/unsorted.bed");
        IndexFactory.createIndex(unsortedBedFile, new BEDCodec(), type);
    }

    @Test(expectedExceptions = TribbleException.MalformedFeatureFile.class, dataProvider = "indexFactoryProvider")
    public void testCreateIndexDiscontinuousContigs(IndexFactory.IndexType type) throws Exception {
        final Path discontinuousFile = Path.of(TestUtils.DATA_DIR, "bed/disconcontigs.bed");
        IndexFactory.createIndex(discontinuousFile, new BEDCodec(), type);
    }

    @DataProvider(name = "indexFactoryProvider")
    public Object[][] getIndexFactoryTypes() {
        return new Object[][] {
            new Object[] {IndexFactory.IndexType.TABIX},
            new Object[] {IndexFactory.IndexType.LINEAR},
            new Object[] {IndexFactory.IndexType.INTERVAL_TREE}
        };
    }

    @Test
    public void testCreateTabixIndexOnBlockCompressed() {
        // index a VCF
        final Path inputFileVcf = Paths.get("src/test/resources/htsjdk/tribble/tabix/testTabixIndex.vcf");
        final VCFFileReader readerVcf = new VCFFileReader(inputFileVcf, false);
        final SAMSequenceDictionary vcfDict = readerVcf.getFileHeader().getSequenceDictionary();
        final TabixIndex tabixIndexVcf =
                IndexFactory.createTabixIndex(inputFileVcf, new VCFCodec(), TabixFormat.VCF, vcfDict);

        // index the same bgzipped VCF
        final Path inputFileVcfGz = Paths.get("src/test/resources/htsjdk/tribble/tabix/testTabixIndex.vcf.gz");
        final VCFFileReader readerVcfGz = new VCFFileReader(inputFileVcfGz, false);
        final TabixIndex tabixIndexVcfGz = IndexFactory.createTabixIndex(
                inputFileVcfGz,
                new VCFCodec(),
                TabixFormat.VCF,
                readerVcfGz.getFileHeader().getSequenceDictionary());

        // assert that each sequence in the header that represents some VCF row ended up in the index
        // for both the VCF and bgzipped VCF
        for (SAMSequenceRecord samSequenceRecord : vcfDict.getSequences()) {
            Assert.assertTrue(
                    tabixIndexVcf.containsChromosome(samSequenceRecord.getSequenceName()),
                    "Tabix indexed VCF does not contain sequence: " + samSequenceRecord.getSequenceName());

            Assert.assertTrue(
                    tabixIndexVcfGz.containsChromosome(samSequenceRecord.getSequenceName()),
                    "Tabix indexed (bgzipped) VCF does not contain sequence: " + samSequenceRecord.getSequenceName());
        }
    }

    @Test
    public void testTabixOnNonDefaultFileSystem() throws IOException {
        try (final FileSystem fs = Jimfs.newFileSystem(Configuration.unix())) {
            final Path vcfInJimfs = TestUtils.getTribbleFileInJimfs(
                    "src/test/resources/htsjdk/tribble/tabix/testTabixIndex.vcf.gz", null, fs);
            // IndexFactory doesn't write the output, so we just want to make sure it doesn't throw
            IndexFactory.createTabixIndex(vcfInJimfs, new VCFCodec(), TabixFormat.VCF, null);
        }
    }

    @DataProvider(name = "vcfDataProvider")
    public Object[][] getVCFIndexData() {
        return new Object[][] {
            new Object[] {
                Path.of(TestUtils.DATA_DIR, "tabix/4featuresHG38Header.vcf.gz"),
                new Interval("chr6", 33414233, 118314029)
            },
            new Object[] {
                Path.of(TestUtils.DATA_DIR, "tabix/4featuresHG38Header.vcf"), new Interval("chr6", 33414233, 118314029)
            },
        };
    }

    @Test(dataProvider = "vcfDataProvider")
    public void testCreateTabixIndexFromVCF(final Path inputVCF, final Interval queryInterval) throws IOException {
        // copy the original file and create the index for the copy
        final Path tempDir = IOUtil.createTempDir("testCreateTabixIndexFromVCF");
        tempDir.toFile().deleteOnExit();
        final Path tmpVCF = tempDir.resolve(inputVCF.getFileName().toString());
        Files.copy(inputVCF, tmpVCF);
        tmpVCF.toFile().deleteOnExit();

        // this test creates a TABIX index (.tbi)
        final TabixIndex tabixIndexGz =
                IndexFactory.createTabixIndex(tmpVCF, new VCFCodec(), (SAMSequenceDictionary) null);
        tabixIndexGz.writeBasedOnFeaturePath(tmpVCF);
        final Path tmpIndex = Tribble.tabixIndexPath(tmpVCF);
        tmpIndex.toFile().deleteOnExit();

        try (final VCFFileReader originalReader = new VCFFileReader(inputVCF, false);
                final VCFFileReader tmpReader = new VCFFileReader(tmpVCF, tmpIndex, true)) {
            Iterator<VariantContext> originalIt = originalReader.iterator();
            Iterator<VariantContext> tmpIt =
                    tmpReader.query(queryInterval.getContig(), queryInterval.getStart(), queryInterval.getEnd());
            while (originalIt.hasNext()) {
                Assert.assertTrue(tmpIt.hasNext(), "variants missing from gzip query");
                VariantContext vcTmp = tmpIt.next();
                VariantContext vcOrig = originalIt.next();
                Assert.assertEquals(vcOrig.getContig(), vcTmp.getContig());
                Assert.assertEquals(vcOrig.getStart(), vcTmp.getStart());
                Assert.assertEquals(vcOrig.getEnd(), vcTmp.getEnd());
            }
        }
    }

    @DataProvider(name = "bcfDataFactory")
    public Object[][] getBCFData() {
        return new Object[][] {
            // TODO: this needs more test cases, including block compressed and indexed, but bcftools can't
            // generate indices for BCF2.1 files, which is all HTSJDK can read, and htsjdk also can't read/write
            // block compressed BCFs (https://github.com/samtools/htsjdk/issues/946)
            new Object[] {Path.of("src/test/resources/htsjdk/variant/serialization_test.bcf")}
        };
    }

    @Test(dataProvider = "bcfDataFactory")
    public void testCreateLinearIndexFromBCF(final Path inputBCF) throws IOException {
        // copy the original file and create the index for the copy
        final Path tempDir = IOUtil.createTempDir("testCreateIndexFromBCF");
        tempDir.toFile().deleteOnExit();
        final Path tmpBCF = tempDir.resolve(inputBCF.getFileName().toString());
        Files.copy(inputBCF, tmpBCF);
        tmpBCF.toFile().deleteOnExit();

        // NOTE: this test creates a LINEAR index (.idx)
        final Index index = IndexFactory.createIndex(tmpBCF, new BCF2Codec(), IndexFactory.IndexType.LINEAR);
        index.writeBasedOnFeaturePath(tmpBCF);
        final Path tempIndex = Tribble.indexPath(tmpBCF);
        tempIndex.toFile().deleteOnExit();

        try (final VCFFileReader originalReader = new VCFFileReader(inputBCF, false);
                final VCFFileReader tmpReader = new VCFFileReader(tmpBCF, tempIndex, true)) {
            final Iterator<VariantContext> originalIt = originalReader.iterator();
            while (originalIt.hasNext()) {
                // we don't have an externally generated index file for the original input, so iterate through each
                // variant
                // and use the generated index to query for the same variant in the indexed copy of the input
                final VariantContext vcOrig = originalIt.next();
                final Iterator<VariantContext> tmpIt = tmpReader.query(vcOrig);
                Assert.assertTrue(tmpIt.hasNext(), "Variant not returned from indexed file");
                final VariantContext vcTmp = tmpIt.next();
                Assert.assertEquals(vcOrig.getContig(), vcTmp.getContig());
                Assert.assertEquals(vcOrig.getStart(), vcTmp.getStart());
                Assert.assertEquals(vcOrig.getEnd(), vcTmp.getEnd());
                Assert.assertFalse(tmpIt.hasNext()); // make sure there is only one matching variant
            }
        }
    }

    @DataProvider
    public Object[][] getRedirectFiles() {
        return new Object[][] {
            {VCFRedirectCodec.REDIRECTING_CODEC_TEST_FILE_ROOT + "vcf.gz.redirect", IndexFactory.IndexType.TABIX},
            {VCFRedirectCodec.REDIRECTING_CODEC_TEST_FILE_ROOT + "vcf.redirect", IndexFactory.IndexType.INTERVAL_TREE},
            {VCFRedirectCodec.REDIRECTING_CODEC_TEST_FILE_ROOT + "vcf.redirect", IndexFactory.IndexType.LINEAR}
        };
    }

    @Test(dataProvider = "getRedirectFiles")
    public void testIndexRedirectedFiles(String input, IndexFactory.IndexType type) throws IOException {
        final VCFRedirectCodec codec = new VCFRedirectCodec();
        final Path dir = IOUtil.createTempDir("redirec-test.dir");
        try {
            final Path tmpInput = dir.resolve(Path.of(input).getFileName().toString());
            Files.copy(Path.of(input), tmpInput);
            final Path tmpDataFile = Path.of(codec.getPathToDataFile(tmpInput.toString()));
            Files.createDirectories(tmpDataFile.getParent());
            final Path originalDataFile = Path.of(codec.getPathToDataFile(input));
            Files.copy(originalDataFile, tmpDataFile);

            try (final AbstractFeatureReader<VariantContext, LineIterator> featureReader =
                    AbstractFeatureReader.getFeatureReader(
                            tmpInput.toAbsolutePath().toString(), codec, false)) {
                Assert.assertFalse(featureReader.hasIndex());
            }
            final Index index = IndexFactory.createIndex(tmpInput, codec, type);
            index.writeBasedOnFeaturePath(tmpDataFile);

            try (final AbstractFeatureReader<VariantContext, LineIterator> featureReader =
                    AbstractFeatureReader.getFeatureReader(
                            tmpInput.toAbsolutePath().toString(), codec)) {
                Assert.assertTrue(featureReader.hasIndex());
                Assert.assertEquals(
                        featureReader.query("20", 1110696, 1230237).stream().count(), 2);
            }
        } finally {
            IOUtil.recursiveDelete(dir);
        }
    }

    // A malformed line stops indexing with a MalformedFeatureFile naming the file

    /** Writes {@code text} to a new temporary file with the given extension. */
    private static Path writeTempFile(final String extension, final String text) throws IOException {
        final Path path = Files.createTempFile("IndexFactoryTest.", extension);
        IOUtil.deleteOnExit(path);
        Files.writeString(path, text);
        return path;
    }

    private static final String MALFORMED_BED_LINE = "chr1\tabc\t200";

    private static final String BED_WITH_MALFORMED_LINE = "chr1\t10\t100\n" + MALFORMED_BED_LINE + "\n";

    private static void assertMessageContains(final Exception e, final String... expectedParts) {
        for (final String expected : expectedParts) {
            Assert.assertTrue(e.getMessage().contains(expected), e.getMessage());
        }
    }

    @Test
    public void aMalformedBedLineFailsALinearIndexNamingTheFileColumnAndLine() throws IOException {
        final Path bed = writeTempFile(".bed", BED_WITH_MALFORMED_LINE);
        final TribbleException e = Assert.expectThrows(
                TribbleException.MalformedFeatureFile.class, () -> IndexFactory.createLinearIndex(bed, new BEDCodec()));
        assertMessageContains(e, bed.toString(), "chromStart 'abc'", MALFORMED_BED_LINE);
    }

    @Test
    public void aMalformedBedLineFailsAnIntervalIndexNamingTheFileColumnAndLine() throws IOException {
        final Path bed = writeTempFile(".bed", BED_WITH_MALFORMED_LINE);
        final TribbleException e = Assert.expectThrows(
                TribbleException.MalformedFeatureFile.class,
                () -> IndexFactory.createIntervalIndex(bed, new BEDCodec()));
        assertMessageContains(e, bed.toString(), "chromStart 'abc'", MALFORMED_BED_LINE);
    }

    @Test
    public void aMalformedBedLineFailsATabixIndexNamingTheFileColumnAndLine() throws IOException {
        final Path bed = writeTempFile(".bed", BED_WITH_MALFORMED_LINE);
        final TribbleException e = Assert.expectThrows(
                TribbleException.MalformedFeatureFile.class,
                () -> IndexFactory.createTabixIndex(bed, new BEDCodec(), (SAMSequenceDictionary) null));
        assertMessageContains(e, bed.toString(), "chromStart 'abc'", MALFORMED_BED_LINE);
    }

    @Test
    public void aMalformedGff3LineFailsIndexingNamingTheFileAndColumn() throws IOException {
        final Path gff3 =
                writeTempFile(".gff3", "##gff-version 3\n" + "chr1\tsrc\tgene\t10\t100\thigh\t+\t.\tID=gene1\n");
        final TribbleException e = Assert.expectThrows(
                TribbleException.MalformedFeatureFile.class,
                () -> IndexFactory.createIndex(gff3, new Gff3Codec(), IndexFactory.IndexType.LINEAR));
        assertMessageContains(e, gff3.toString(), "score 'high'");
    }

    @Test
    public void aNumberFormatExceptionFromACodecFailsIndexingNamingTheFile() throws IOException {
        // a codec that leaves an unparseable position to Integer.parseInt
        final AsciiFeatureCodec<SimpleFeature> codec = new AsciiFeatureCodec<>(SimpleFeature.class) {
            @Override
            public SimpleFeature decode(final String line) {
                final String[] columns = line.split("\t");
                final int position = Integer.parseInt(columns[1]);
                return new SimpleFeature(columns[0], position, position);
            }

            @Override
            public Object readActualHeader(final LineIterator reader) {
                return null;
            }

            @Override
            public boolean canDecode(final String path) {
                return true;
            }
        };
        final Path input = writeTempFile(".txt", "chr1\t10\nchr1\tabc\n");
        final TribbleException e = Assert.expectThrows(
                TribbleException.MalformedFeatureFile.class,
                () -> IndexFactory.createIndex(input, codec, IndexFactory.IndexType.LINEAR));
        assertMessageContains(e, input.toString(), "abc");
    }

    /** Writes a BCF of two SNPs on chr1, BGZF-compressed BCF 2.2 or raw BCF 2.1, without an index. */
    private static Path writeBcf(final BCFVersion version) throws IOException {
        final SAMSequenceDictionary dictionary =
                new SAMSequenceDictionary(List.of(new SAMSequenceRecord("chr1", 10000)));
        final VCFHeader header = new VCFHeader(Set.of(), List.of());
        header.setSequenceDictionary(dictionary);
        final Path bcf = Files.createTempFile("IndexFactoryTest.", ".bcf");
        bcf.toFile().deleteOnExit();
        try (VariantContextWriter writer = new VariantContextWriterBuilder()
                .setOutputPath(bcf)
                .setReferenceDictionary(dictionary)
                .setBCFVersion(version)
                .unsetOption(Options.INDEX_ON_THE_FLY)
                .build()) {
            writer.writeHeader(header);
            for (final int position : new int[] {100, 300}) {
                writer.add(new VariantContextBuilder(
                                "test", "chr1", position, position, List.of(Allele.REF_A, Allele.ALT_C))
                        .make());
            }
        }
        return bcf;
    }

    @Test
    public void csiIndexOfABgzfBcfIsTheIndexBcfFileReaderBuilds() throws IOException {
        final Path bcf = writeBcf(BCFVersion.BCF_2_2);
        final Index index = IndexFactory.createIndex(bcf, new BCF2Codec(), IndexFactory.IndexType.CSI, null);
        try (BCFFileReader reader = new BCFFileReader(bcf, null)) {
            Assert.assertEquals(index, reader.createCsiIndex());
        }
    }

    @Test
    public void tabixIndexOfABcfIsRefused() throws IOException {
        final Path bcf = writeBcf(BCFVersion.BCF_2_2);
        final TribbleException e = Assert.expectThrows(
                TribbleException.class,
                () -> IndexFactory.createIndex(bcf, new BCF2Codec(), IndexFactory.IndexType.TABIX, null));
        assertMessageContains(e, "TBI index cannot address a BCF", IndexFactory.IndexType.CSI.toString());
    }

    @Test
    public void tabixIndexOfAMissingVcfFailsWithATribbleException() {
        final Path missing = Path.of("does-not-exist.vcf.gz");
        Assert.assertThrows(
                TribbleException.class,
                () -> IndexFactory.createIndex(missing, new VCFCodec(), IndexFactory.IndexType.TABIX, null));
    }

    @Test
    public void csiIndexOfARawBcfIsRefused() throws IOException {
        final Path bcf = writeBcf(BCFVersion.BCF_2_1);
        final TribbleException e = Assert.expectThrows(
                TribbleException.class,
                () -> IndexFactory.createIndex(bcf, new BCF2Codec(), IndexFactory.IndexType.CSI, null));
        assertMessageContains(e, "needs a BGZF-compressed BCF");
    }

    @Test
    public void dynamicIndexFeatureLengthStatsDescribeFeatureLengths() throws IOException {
        final Path bed = Files.createTempFile("features", ".bed");
        bed.toFile().deleteOnExit();
        final DynamicIndexCreator creator =
                new DynamicIndexCreator(bed, IndexFactory.IndexBalanceApproach.FOR_SEEK_TIME);
        final int[] lengths = {10, 10, 600, 10, 10};
        int start = 1;
        long filePosition = 0;
        for (final int length : lengths) {
            creator.addFeature(new SimpleFeature("chr1", start, start + length - 1), filePosition);
            start += 1000;
            filePosition += 100;
        }
        final Map<String, String> properties =
                creator.finalizeIndex(filePosition).getProperties();
        Assert.assertEquals(Double.parseDouble(properties.get("FEATURE_LENGTH_MEAN")), 128.0, 1e-9);
    }
}
