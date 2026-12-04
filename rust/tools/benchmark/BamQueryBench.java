import htsjdk.samtools.QueryInterval;
import htsjdk.samtools.SAMRecord;
import htsjdk.samtools.SamInputResource;
import htsjdk.samtools.SamReader;
import htsjdk.samtools.SamReaderFactory;
import htsjdk.samtools.ValidationStringency;
import htsjdk.samtools.SAMRecordIterator;
import htsjdk.samtools.seekablestream.SeekableFileStream;
import java.io.File;
import java.io.IOException;
import java.util.Locale;

/**
 * Indexed queries, htsjdk's side of `bam-query-bench`: the same intervals, the records answered
 * and the bytes read from the file.
 *
 * Usage: BamQueryBench path.bam path.bai reference queries width
 */
public class BamQueryBench {
  static long read = 0;

  static class Counting extends SeekableFileStream {
    Counting(File f) throws IOException { super(f); }
    @Override public int read(byte[] b, int off, int len) throws IOException {
      int n = super.read(b, off, len);
      if (n > 0) read += n;
      return n;
    }
    @Override public int read() throws IOException {
      int c = super.read();
      if (c >= 0) read++;
      return c;
    }
  }

  public static void main(String[] args) throws Exception {
    int queries = Integer.parseInt(args[3]);
    int width = Integer.parseInt(args[4]);
    double began = Usage.begin();
    long t0 = System.nanoTime();
    long n = 0, sum = 0;
    try (SamReader reader = SamReaderFactory.makeDefault()
        .validationStringency(ValidationStringency.SILENT)
        .open(SamInputResource.of(new Counting(new File(args[0]))).index(new File(args[1])))) {
      int ref = reader.getFileHeader().getSequenceIndex(args[2]);
      int length = reader.getFileHeader().getSequence(ref).getSequenceLength();
      long state = 12345;
      for (int q = 0; q < queries; q++) {
        state = state * 6364136223846793005L + 1442695040888963407L;
        int begin = 1 + (int) Long.remainderUnsigned(state >>> 33, length - width);
        try (SAMRecordIterator it = reader.query(new QueryInterval[] {
            new QueryInterval(ref, begin, begin + width - 1)}, false)) {
          while (it.hasNext()) {
            n++;
            sum += it.next().getAlignmentStart();
          }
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
