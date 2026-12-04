import htsjdk.samtools.seekablestream.SeekableFileStream;
import htsjdk.tribble.AbstractFeatureReader;
import htsjdk.tribble.FeatureReader;
import htsjdk.variant.variantcontext.VariantContext;
import htsjdk.variant.vcf.VCFCodec;
import java.io.File;
import java.io.IOException;
import java.nio.channels.SeekableByteChannel;
import java.nio.ByteBuffer;
import java.util.Locale;
import java.util.function.Function;

/**
 * Tabix queries, htsjdk's side of `vcf-query-bench`: the same intervals through
 * AbstractFeatureReader.getFeatureReader(path, VCFCodec, true), the records answered and the bytes
 * read from the data file (counted by a channel wrapper on the data file only).
 *
 * Usage: VcfQueryBench path.vcf.gz path.vcf.gz.tbi contig length queries width
 */
public class VcfQueryBench {
  static long read = 0;

  static class Counting implements SeekableByteChannel {
    final SeekableByteChannel in;
    Counting(SeekableByteChannel in) { this.in = in; }
    public int read(ByteBuffer dst) throws IOException { int n = in.read(dst); if (n > 0) read += n; return n; }
    public int write(ByteBuffer src) throws IOException { return in.write(src); }
    public long position() throws IOException { return in.position(); }
    public SeekableByteChannel position(long p) throws IOException { in.position(p); return this; }
    public long size() throws IOException { return in.size(); }
    public SeekableByteChannel truncate(long s) throws IOException { in.truncate(s); return this; }
    public boolean isOpen() { return in.isOpen(); }
    public void close() throws IOException { in.close(); }
  }

  public static void main(String[] args) throws Exception {
    long length = Long.parseLong(args[3]);
    int queries = Integer.parseInt(args[4]);
    int width = Integer.parseInt(args[5]);
    double began = Usage.begin();
    long t0 = System.nanoTime();
    long n = 0, sum = 0;
    Function<SeekableByteChannel, SeekableByteChannel> wrap = Counting::new;
    try (FeatureReader<VariantContext> reader = AbstractFeatureReader.getFeatureReader(
        new File(args[0]).toURI().toString(), new File(args[1]).toURI().toString(), new VCFCodec(), true, wrap, null)) {
      long state = 12345;
      for (int q = 0; q < queries; q++) {
        state = state * 6364136223846793005L + 1442695040888963407L;
        int begin = 1 + (int) Long.remainderUnsigned(state >>> 33, length - width);
        for (VariantContext v : reader.query(args[2], begin, begin + width - 1)) {
          n++;
          sum += v.getStart();
        }
      }
    }
    long t1 = System.nanoTime();
    Usage usage = new Usage();
    usage.end(began);
    System.out.printf(Locale.ROOT, "records=%d start_sum=%d bytes_read=%d wall_secs=%.3f%n",
        n, sum, read, (t1 - t0) / 1e9);
    usage.print("query", 1);
  }
}
