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
package htsjdk.samtools;

import htsjdk.HtsjdkTest;
import htsjdk.samtools.SamPairUtil.SetMateInfoIterator;
import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import org.testng.Assert;
import org.testng.annotations.DataProvider;
import org.testng.annotations.Test;

public class SamPairUtilTest extends HtsjdkTest {

    @Test(dataProvider = "testGetPairOrientation")
    public void testGetPairOrientation(
            final String testName,
            final int read1Start,
            final int read1Length,
            final boolean read1Reverse,
            final int read2Start,
            final int read2Length,
            final boolean read2Reverse,
            final SamPairUtil.PairOrientation expectedOrientation) {
        final SAMFileHeader header = new SAMFileHeader();
        header.addSequence(new SAMSequenceRecord("chr1", 100000000));
        final SAMRecord rec1 = makeSamRecord(header, read1Start, read1Length, read1Reverse, true);
        final SAMRecord rec2 = makeSamRecord(header, read2Start, read2Length, read2Reverse, false);
        SamPairUtil.setMateInfo(rec1, rec2, true);
        Assert.assertEquals(SamPairUtil.getPairOrientation(rec1), expectedOrientation, testName + " first end");
        Assert.assertEquals(SamPairUtil.getPairOrientation(rec2), expectedOrientation, testName + " second end");
    }

    @Test(dataProvider = "testGetPairOrientationFail", expectedExceptions = IllegalArgumentException.class)
    public void testGetPairOrientationFail(final SAMRecord record) {
        SamPairUtil.getPairOrientation(record);
    }

    /**
     * Soft-clipped dovetail pair in which heavy 5' soft-clipping collapses the
     * forward and reverse 5' ends onto the same reference position.  This is a
     * common pattern after adapter read-through trimming.  Regardless of which
     * end is inspected, getPairOrientation must return the same answer, and
     * a 5'-tie resolves to FR.
     */
    @Test
    public void testGetPairOrientationSymmetryForSoftClippedDovetail() {
        final SAMFileHeader header = new SAMFileHeader();
        header.addSequence(new SAMSequenceRecord("chr1", 100000000));

        // R1 forward:  alignStart = 100, CIGAR = 90S10M -> 5' = 100, alignEnd = 109
        // R2 reverse:  alignStart = 91,  CIGAR = 10M90S -> 5' (alignEnd) = 100
        final SAMRecord r1 = makeSamRecord2(header, 100, false, "90S10M", true);
        final SAMRecord r2 = makeSamRecord2(header, 91, true, "10M90S", false);
        SamPairUtil.setMateInfo(r1, r2, true);

        final SamPairUtil.PairOrientation fromR1 = SamPairUtil.getPairOrientation(r1);
        final SamPairUtil.PairOrientation fromR2 = SamPairUtil.getPairOrientation(r2);
        Assert.assertEquals(
                fromR1,
                fromR2,
                "getPairOrientation must be symmetric across a pair: " + "forward read returned " + fromR1
                        + " but reverse read returned " + fromR2);
        Assert.assertEquals(fromR1, SamPairUtil.PairOrientation.FR, "5'-tie should resolve to FR");
    }

    @Test(dataProvider = "testSetMateInfoMateCigar")
    public void testSetMateInfoMateCigar(
            final String testName,
            final int read1Start,
            final boolean read1Reverse,
            final String read1Cigar,
            final int read2Start,
            final boolean read2Reverse,
            final String read2Cigar) {
        final SAMFileHeader header = new SAMFileHeader();
        header.addSequence(new SAMSequenceRecord("chr1", 100000000));
        final SAMRecord rec1 = makeSamRecord2(header, read1Start, read1Reverse, read1Cigar, true);
        final SAMRecord rec2 = makeSamRecord2(header, read2Start, read2Reverse, read2Cigar, false);
        SamPairUtil.setMateInfo(rec1, rec2, true);
        Assert.assertEquals(SAMUtils.getMateCigarString(rec1), rec2.getCigarString(), testName + " first end");
        Assert.assertEquals(SAMUtils.getMateCigarString(rec2), rec1.getCigarString(), testName + " second end");
    }

    private void testSetMateInfoMateCigarOnSupplementalsAddRecord(
            final List<SAMRecord> records,
            final List<String> mateCigarList,
            final SAMRecord record,
            final String mateCigar) {
        records.add(record);
        mateCigarList.add(mateCigar);
    }

    @Test(dataProvider = "testSetMateInfoMateCigarOnSupplementals")
    public void testSetMateInfoMateCigarOnSupplementals(
            final String testName,
            final int read1Start,
            final boolean read1Reverse,
            final String read1Cigar,
            final int read1SupplementalStart,
            final boolean read1SupplementalReverse,
            final String read1SupplementalCigar,
            final int read2Start,
            final boolean read2Reverse,
            final String read2Cigar,
            final int read2SupplementalStart,
            final boolean read2SupplementalReverse,
            final String read2SupplementalCigar) {
        final SAMFileHeader header = new SAMFileHeader();
        header.addSequence(new SAMSequenceRecord("chr1", 100000000));

        final List<SAMRecord> records = new ArrayList<SAMRecord>();
        final List<String> mateCigarList = new ArrayList<String>();
        final SAMRecord rec;

        int numIterations = 10;
        boolean isPaired = (0 < read1Start && 0 < read2Start);
        for (int i = 0; i < numIterations; i++) {
            final String readName = "READ" + i;
            testSetMateInfoMateCigarOnSupplementalsAddRecord(
                    records,
                    mateCigarList,
                    makeSamRecord3(header, read1Start, read1Reverse, read1Cigar, true, readName, isPaired, false),
                    read2Cigar);
            if (0 < read1SupplementalStart) {
                testSetMateInfoMateCigarOnSupplementalsAddRecord(
                        records,
                        mateCigarList,
                        makeSamRecord3(
                                header,
                                read1SupplementalStart,
                                read1SupplementalReverse,
                                read1SupplementalCigar,
                                true,
                                readName,
                                isPaired,
                                true),
                        read2Cigar);
            }
            if (0 < read2Start) {
                testSetMateInfoMateCigarOnSupplementalsAddRecord(
                        records,
                        mateCigarList,
                        makeSamRecord3(header, read2Start, read2Reverse, read2Cigar, false, readName, isPaired, false),
                        read1Cigar);
            }
            if (0 < read2SupplementalStart) {
                testSetMateInfoMateCigarOnSupplementalsAddRecord(
                        records,
                        mateCigarList,
                        makeSamRecord3(
                                header,
                                read2SupplementalStart,
                                read2SupplementalReverse,
                                read2SupplementalCigar,
                                false,
                                readName,
                                isPaired,
                                true),
                        read1Cigar);
            }
        }

        // Count the number of mate cigars we expect to add
        int expectedNumberOfMateCigarsAdded = 0;
        for (final String mateCigar : mateCigarList) {
            if (null != mateCigar) expectedNumberOfMateCigarsAdded++;
        }

        int i = 0;
        SetMateInfoIterator iterator = new SetMateInfoIterator(records.iterator(), true);
        while (iterator.hasNext()) {
            final SAMRecord record = iterator.next();
            final Cigar mateCigar = SAMUtils.getMateCigar(record);
            final String mateCigarString = (null == mateCigar) ? null : mateCigar.toString();
            Assert.assertEquals(mateCigarString, mateCigarList.get(i), testName);
            i++;
        }

        Assert.assertEquals(expectedNumberOfMateCigarsAdded, iterator.getNumMateCigarsAdded(), testName);

        iterator.close();
    }

    @DataProvider
    public Object[][] supplementalInsertSizes() {
        return new Object[][] {
            {0, false, true, -3552},
            {0, false, false, -3552},
            {1, false, true, 0},
            {0, true, true, 0}
        };
    }

    @Test(dataProvider = "supplementalInsertSizes")
    public void supplementaryInsertSizeUsesItsOwnCoordinates(
            final int reference, final boolean mateUnmapped, final boolean setMateCigar, final int expected) {
        final SAMFileHeader header = new SAMFileHeader();
        header.addSequence(new SAMSequenceRecord("ref1", 10000));
        header.addSequence(new SAMSequenceRecord("ref2", 10000));
        final SAMRecord primary = makeSamRecord(header, 1000, 100, false, true);
        final SAMRecord mate = makeSamRecord(header, 1350, 100, true, false);
        final SAMRecord supplemental = makeSamRecord(header, 5000, 100, false, true);
        supplemental.setSupplementaryAlignmentFlag(true);
        supplemental.setReferenceIndex(reference);
        supplemental.setAttribute(SAMTag.MC, "50M");

        SamPairUtil.setMateInfo(primary, mate, true);
        // Leave a nonzero TLEN even when marking the mate unmapped, to check it is ignored.
        mate.setReadUnmappedFlag(mateUnmapped);
        SamPairUtil.setMateInformationOnSupplementalAlignment(supplemental, mate, setMateCigar);

        Assert.assertEquals(supplemental.getInferredInsertSize(), expected);
        Assert.assertEquals(supplemental.getMateReferenceIndex(), mate.getReferenceIndex());
        Assert.assertEquals(supplemental.getMateAlignmentStart(), mate.getAlignmentStart());
        Assert.assertEquals(supplemental.getMateUnmappedFlag(), mateUnmapped);
        Assert.assertEquals(SAMUtils.getMateCigarString(supplemental), setMateCigar && !mateUnmapped ? "100M" : null);
        Assert.assertEquals(primary.getInferredInsertSize(), 450);
        Assert.assertEquals(mate.getInferredInsertSize(), -450);
    }

    @Test
    public void mateIteratorSetsInsertSizeForUpstreamReverseSupplementary() {
        final SAMFileHeader header = new SAMFileHeader();
        header.addSequence(new SAMSequenceRecord("ref1", 10000));
        final SAMRecord primary = makeSamRecord3(header, 1000, false, "100M", true, "pair", true, false);
        final SAMRecord supplemental = makeSamRecord3(header, 800, true, "100M", true, "pair", true, true);
        final SAMRecord mate = makeSamRecord3(header, 1350, true, "100M", false, "pair", true, false);

        try (final SetMateInfoIterator iterator =
                new SetMateInfoIterator(List.of(primary, supplemental, mate).iterator())) {
            Assert.assertEquals(iterator.next().getInferredInsertSize(), 450);
            // The reverse-strand supplementary and mate have 5' positions at 899 and 1449.
            Assert.assertEquals(iterator.next().getInferredInsertSize(), 551);
            Assert.assertEquals(iterator.next().getInferredInsertSize(), -450);
        }
    }

    private SAMRecord makeSamRecord(
            final SAMFileHeader header,
            final int alignmentStart,
            final int readLength,
            final boolean reverse,
            final boolean firstOfPair) {
        final SAMRecord rec = new SAMRecord(header);
        rec.setReferenceIndex(0);
        final StringBuilder sb = new StringBuilder();
        final byte[] quals = new byte[readLength];
        for (int i = 0; i < readLength; ++i) {
            sb.append("A");
            quals[i] = 20;
        }
        rec.setReadString(sb.toString());
        rec.setBaseQualities(quals);
        rec.setAlignmentStart(alignmentStart);
        rec.setCigarString(readLength + "M");
        rec.setReadPairedFlag(true);
        rec.setReadNegativeStrandFlag(reverse);
        if (firstOfPair) rec.setFirstOfPairFlag(true);
        else rec.setSecondOfPairFlag(true);
        return rec;
    }

    private SAMRecord makeSamRecord2(
            final SAMFileHeader header,
            final int alignmentStart,
            boolean reverse,
            String cigarString,
            final boolean firstOfPair) {
        return makeSamRecord3(header, alignmentStart, reverse, cigarString, firstOfPair, null, true, false);
    }

    private SAMRecord makeSamRecord3(
            final SAMFileHeader header,
            final int alignmentStart,
            boolean reverse,
            String cigarString,
            final boolean firstOfPair,
            final String name,
            final boolean isPaired,
            final boolean isSupplemental) {
        final SAMRecord rec = new SAMRecord(header);
        final StringBuilder sb = new StringBuilder();
        final Cigar cigar = TextCigarCodec.decode(cigarString);
        final int readLength = cigar.getReadLength();
        rec.setReferenceIndex(0);
        final byte[] quals = new byte[readLength];
        for (int i = 0; i < readLength; ++i) {
            sb.append("A");
            quals[i] = 20;
        }
        rec.setReadString(sb.toString());
        rec.setBaseQualities(quals);
        rec.setAlignmentStart(alignmentStart);
        rec.setCigar(cigar);
        rec.setReadNegativeStrandFlag(reverse);
        if (isPaired) {
            rec.setReadPairedFlag(true);
            if (firstOfPair) rec.setFirstOfPairFlag(true);
            else rec.setSecondOfPairFlag(true);
        }
        if (null != name) rec.setReadName(name);
        rec.setSupplementaryAlignmentFlag(isSupplemental);
        return rec;
    }

    @DataProvider(name = "testGetPairOrientation")
    public Object[][] testGetPairOrientationDataProvider() {
        /**
         * @param testName
         * @param read1Start
         * @param read1Length
         * @param read1Reverse
         * @param read2Start
         * @param read2Length
         * @param read2Reverse
         * @param expectedOrientation
         */
        return new Object[][] {
            {"normal innie", 1, 100, false, 500, 100, true, SamPairUtil.PairOrientation.FR},
            {"overlapping innie", 1, 100, false, 50, 100, true, SamPairUtil.PairOrientation.FR},
            {"second end enclosed innie", 1, 100, false, 50, 50, true, SamPairUtil.PairOrientation.FR},
            {"first end enclosed innie", 1, 50, false, 1, 100, true, SamPairUtil.PairOrientation.FR},
            {"completely overlapping innie", 1, 100, false, 1, 100, true, SamPairUtil.PairOrientation.FR},
            {"normal outie", 1, 100, true, 500, 100, false, SamPairUtil.PairOrientation.RF},
            {"nojump outie", 1, 100, true, 101, 100, false, SamPairUtil.PairOrientation.RF},
            {"forward tandem", 1, 100, true, 500, 100, true, SamPairUtil.PairOrientation.TANDEM},
            {"reverse tandem", 1, 100, false, 500, 100, false, SamPairUtil.PairOrientation.TANDEM},
            {"overlapping forward tandem", 1, 100, true, 50, 100, true, SamPairUtil.PairOrientation.TANDEM},
            {"overlapping reverse tandem", 1, 100, false, 50, 100, false, SamPairUtil.PairOrientation.TANDEM},
            {"second end enclosed forward tandem", 1, 100, true, 50, 50, true, SamPairUtil.PairOrientation.TANDEM},
            {"second end enclosed reverse tandem", 1, 100, false, 50, 50, false, SamPairUtil.PairOrientation.TANDEM},
            {"first end enclosed forward tandem", 1, 50, true, 1, 100, true, SamPairUtil.PairOrientation.TANDEM},
            {"first end enclosed reverse tandem", 1, 50, false, 1, 100, false, SamPairUtil.PairOrientation.TANDEM},
            // Dovetail pair in which the forward read's 5' end coincides
            // exactly with the reverse read's 5' end.  getPairOrientation
            // must return the same answer regardless of which end is
            // inspected.  A 5'-tie is classified as FR so that the
            // boundary between FR and RF is continuous across overlap
            // widths (a 1 bp overlap resolves to FR just like a 2 bp
            // overlap does).
            {"dovetail 5' tie", 100, 100, false, 1, 100, true, SamPairUtil.PairOrientation.FR},
        };
    }

    @DataProvider(name = "testGetPairOrientationFail")
    public Iterator<Object[]> testGetPairOrientationFailDataProvider() {
        /**
         * @param testName
         * @param read1Start
         * @param read1Length
         * @param read1Reverse
         * @param read2Start
         * @param read2Length
         * @param read2Reverse
         */
        List<Object[]> tests = new ArrayList<>();
        final SAMFileHeader header = new SAMFileHeader();
        header.addSequence(new SAMSequenceRecord("chr1", 100000000));
        header.addSequence(new SAMSequenceRecord("chr2", 100000000));
        {
            final SAMRecord rec = makeSamRecord(header, 50, 50, false, true);
            rec.setReadName("Unpaired");
            rec.setReadPairedFlag(false);
            tests.add(new Object[] {rec});
        }
        {
            final SAMRecord rec = makeSamRecord(header, 50, 50, false, true);
            rec.setReadName("Unmapped");
            rec.setReadPairedFlag(true);
            rec.setReadUnmappedFlag(true);
            tests.add(new Object[] {rec});
        }
        {
            final SAMRecord rec = makeSamRecord(header, 50, 50, false, true);
            rec.setReadName("Unmapped mate");
            rec.setReadPairedFlag(true);
            rec.setReferenceIndex(0);
            rec.setMateUnmappedFlag(true);
            tests.add(new Object[] {rec});
        }
        {
            final SAMRecord rec = makeSamRecord(header, 50, 50, false, true);
            rec.setReadName("mate on difference reference");
            rec.setReadPairedFlag(true);
            rec.setReferenceIndex(0);
            rec.setMateReferenceIndex(1);
            tests.add(new Object[] {rec});
        }
        return tests.iterator();
    }

    @DataProvider(name = "testSetMateInfoMateCigar")
    public Object[][] testSetMateInfoMateCigarDataProvider() {
        /**
         * @param testName
         * @param read1Start
         * @param read1Reverse
         * @param read1Cigar
         * @param read2Start
         * @param read2Reverse
         * @param read2Cigar
         */
        return new Object[][] {
            {"50M/50M", 1, false, "50M", 500, true, "50M"},
            {"50M/25M5I20M", 1, false, "50M", 500, true, "25M5I20M"},
            {"25M5I20M/50M", 1, false, "25M5I20M", 500, true, "50M"},
            {"50M/25M5D20M", 1, false, "50M", 500, true, "25M5D20M"},
            {"25M5D20M/50M", 1, false, "25M5D20M", 500, true, "50M"},
        };
    }

    @DataProvider(name = "testSetMateInfoMateCigarOnSupplementals")
    public Object[][] testSetMateInfoMateCigarOnSupplementalsDataProvider() {
        /**
         * @param testName
         * @param read1Start
         * @param read1Reverse
         * @param read1Cigar
         * @param read1SupplementalStart
         * @param read1SupplementalReverse
         * @param read1SupplementalCigar
         * @param read2Start
         * @param read2Reverse
         * @param read2Cigar
         * @param read2SupplementalStart
         * @param read2SupplementalReverse
         * @param read2SupplementalCigar
         * */
        return new Object[][] {
            {"fragment", 1, false, "50M", -1, false, null, -1, false, null, -1, false, null},
            {"fragment with supplemental", 1, false, "50M", 10, false, "50M", -1, false, null, -1, false, null},
            {"pair", 1, false, "50M", -1, false, null, 1, false, "20M", -1, false, null},
            {"pair first supplemental", 1, false, "50M", 10, false, "50M", 1, false, "20M", -1, false, null},
            {"pair second supplemental", 1, false, "50M", -1, false, null, 1, false, "20M", 10, false, "50M"},
            {"pair both supplemental", 1, false, "50M", 10, false, "50M", 1, false, "20M", 10, false, "50M"}
        };
    }
}
