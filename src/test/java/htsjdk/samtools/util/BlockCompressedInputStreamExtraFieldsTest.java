package htsjdk.samtools.util;

import htsjdk.HtsjdkTest;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.file.Files;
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

        final Path file = Files.createTempFile("bgzf-extra", ".bgz");
        try {
            verifyBlockWithExtraField(canonical, payload, file, 12, 1);
            verifyBlockWithExtraField(canonical, payload, file, 18, 258);
        } finally {
            Files.deleteIfExists(file);
        }
    }

    private static void verifyBlockWithExtraField(
            final byte[] canonical, final byte[] payload, final Path file, final int offset, final int fieldLength)
            throws IOException {
        final byte[] extra = new byte[4 + fieldLength];
        extra[0] = 'X';
        extra[1] = 'Y';
        extra[2] = (byte) fieldLength;
        extra[3] = (byte) (fieldLength >>> 8);
        final byte[] block = new byte[canonical.length + extra.length];
        System.arraycopy(canonical, 0, block, 0, offset);
        System.arraycopy(extra, 0, block, offset, extra.length);
        System.arraycopy(canonical, offset, block, offset + extra.length, canonical.length - offset);
        final int extraLength = BlockCompressedStreamConstants.GZIP_XLEN + extra.length;
        block[10] = (byte) extraLength;
        block[11] = (byte) (extraLength >>> 8);
        final int lengthOffset = offset == 12 ? 16 + extra.length : 16;
        block[lengthOffset] = (byte) (block.length - 1);
        block[lengthOffset + 1] = (byte) ((block.length - 1) >>> 8);

        final var input = new ByteArrayInputStream(block);
        Assert.assertTrue(BlockCompressedInputStream.isValidFile(input));
        Assert.assertEquals(input.available(), block.length);
        try (final var reader = new BlockCompressedInputStream(input)) {
            Assert.assertEquals(reader.readAllBytes(), payload);
        }
        Files.write(file, block);
        Assert.assertEquals(
                BlockCompressedInputStream.checkTermination(file),
                BlockCompressedInputStream.FileTermination.HAS_HEALTHY_LAST_BLOCK);
    }
}
