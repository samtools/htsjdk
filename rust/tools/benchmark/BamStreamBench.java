import htsjdk.samtools.SAMRecord;
import htsjdk.samtools.SamReader;
import htsjdk.samtools.SamReaderFactory;
import htsjdk.samtools.ValidationStringency;
import java.io.File;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * htsjdk's side of `bam-stream-bench`: a `SamReader` over a BAM, its records collected (`whole`)
 * or only counted (`stream`), one process per measurement.
 *
 * Usage: BamStreamBench whole|stream path
 */
public class BamStreamBench {
  public static void main(String[] args) throws Exception {
    boolean whole = args[0].equals("whole");
    double began = Usage.begin();
    long t0 = System.nanoTime();
    long n = 0;
    long sum = 0;
    List<SAMRecord> kept = new ArrayList<>();
    try (SamReader reader = SamReaderFactory.makeDefault()
        .validationStringency(ValidationStringency.SILENT).open(new File(args[1]))) {
      for (SAMRecord r : reader) {
        n++;
        sum += r.getAlignmentStart();
        if (whole) kept.add(r);
      }
    }
    long t1 = System.nanoTime();
    Usage usage = new Usage();
    usage.end(began);
    System.out.printf(Locale.ROOT, "records=%d start_sum=%d wall_secs=%.3f kept=%d%n",
        n, sum, (t1 - t0) / 1e9, kept.size());
    usage.print(args[0], 1);
  }
}
