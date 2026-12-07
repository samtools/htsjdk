package htsjdk.samtools.util;

import htsjdk.HtsjdkTest;
import org.testng.Assert;
import org.testng.annotations.Test;

public class QualityUtilTest extends HtsjdkTest {

    @Test
    public void testPhredScoreFromErrorProbability() {
        Assert.assertEquals(QualityUtil.getPhredScoreFromErrorProbability(1.0), 0);
        Assert.assertEquals(QualityUtil.getPhredScoreFromErrorProbability(0.1), 10);
        Assert.assertEquals(QualityUtil.getPhredScoreFromErrorProbability(0.001), 30);
        Assert.assertEquals(QualityUtil.getPhredScoreFromErrorProbability(1e-12), 120);
    }

    @Test
    public void testPhredScoreFromZeroErrorProbability() {
        // no errors is the highest possible quality, not a negative one
        Assert.assertEquals(QualityUtil.getPhredScoreFromErrorProbability(0.0), Integer.MAX_VALUE);
        Assert.assertEquals(QualityUtil.getPhredScoreFromObsAndErrors(100, 0), Integer.MAX_VALUE);
    }
}
