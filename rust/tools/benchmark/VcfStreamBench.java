import htsjdk.variant.variantcontext.VariantContext;
import htsjdk.variant.vcf.VCFFileReader;
import java.io.File;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * htsjdk's side of `vcf-stream-bench`: `VCFFileReader` over a VCF, `.vcf.gz` or BCF, its records
 * collected (`whole`) or only counted (`stream`), one process per measurement.
 *
 * Usage: VcfStreamBench whole|stream path
 */
public class VcfStreamBench {
  public static void main(String[] args) throws Exception {
    boolean whole = args[0].equals("whole");
    double began = Usage.begin();
    long t0 = System.nanoTime();
    long n = 0;
    long sum = 0;
    List<VariantContext> kept = new ArrayList<>();
    try (VCFFileReader reader = new VCFFileReader(new File(args[1]), false)) {
      for (VariantContext vc : reader) {
        n++;
        sum += vc.getStart();
        if (whole) kept.add(vc);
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
