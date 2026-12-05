package htsjdk.samtools.util;

import htsjdk.HtsjdkTest;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.file.Path;
import org.testng.Assert;
import org.testng.annotations.Test;

public class BlockCompressedInputStreamExtraFieldsTest extends HtsjdkTest {
    @Test
    public void readsBgzfBlocksWithAnExtraSubfield() throws IOException {
        final byte[] payload = {42, 11, 38, 74};
        final var bytes = new ByteArrayOutputStream();
        final var writer = new BlockCompressedOutputStream(bytes, (Path) null);
        writer.write(payload);
        writer.close(false);
        final byte[] canonical = bytes.toByteArray();

        for (final int offset : new int[] {12, 18}) {
            final byte[] extra = {'X', 'Y', 1, 0, 42};
            final byte[] block = new byte[canonical.length + extra.length];
            System.arraycopy(canonical, 0, block, 0, offset);
            System.arraycopy(extra, 0, block, offset, extra.length);
            System.arraycopy(canonical, offset, block, offset + extra.length, canonical.length - offset);
            block[10] += (byte) extra.length;
            final int lengthOffset = offset == 12 ? 16 + extra.length : 16;
            block[lengthOffset] = (byte) (block.length - 1);
            block[lengthOffset + 1] = (byte) ((block.length - 1) >>> 8);

            final var input = new ByteArrayInputStream(block);
            Assert.assertTrue(BlockCompressedInputStream.isValidFile(input));
            Assert.assertEquals(input.available(), block.length);
            try (final var reader = new BlockCompressedInputStream(input)) {
                Assert.assertEquals(reader.readAllBytes(), payload);
            }
        }
    }
}
