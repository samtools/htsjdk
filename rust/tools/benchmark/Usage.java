import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Locale;

/**
 * CPU and peak RSS, the twin of `htsjdk_bgzf::bench_usage`: process CPU (user + sys, every JVM
 * thread, the collector and the JIT included) from /proc/self/stat, and the resident high-water mark
 * from /proc/self/status after resetting it through /proc/self/clear_refs. On macOS, the process CPU
 * time and MacFootprint's per-interval peak physical footprint, reached by reflection so that only a
 * macOS run compiles that class (with --add-modules jdk.incubator.foreign).
 */
final class Usage {
  double cpuSecs;
  long peakRssKb;
  static final boolean MAC = System.getProperty("os.name").startsWith("Mac");

  static long mac(String method) {
    try {
      return ((Number) Class.forName("MacFootprint").getMethod(method).invoke(null)).longValue();
    } catch (Exception e) {
      throw new IllegalStateException("MacFootprint." + method, e);
    }
  }

  static double cpuSecs() {
    if (MAC) {
      return ((com.sun.management.OperatingSystemMXBean)
          java.lang.management.ManagementFactory.getOperatingSystemMXBean()).getProcessCpuTime() / 1e9;
    }
    try {
      String stat = Files.readString(Path.of("/proc/self/stat"));
      String[] f = stat.substring(stat.lastIndexOf(')') + 2).split(" ");
      return (Long.parseLong(f[11]) + Long.parseLong(f[12])) / 100.0;
    } catch (Exception e) {
      return 0;
    }
  }

  static long hwmKb() {
    if (MAC) return mac("peakKb");
    try {
      for (String l : Files.readAllLines(Path.of("/proc/self/status"))) {
        if (l.startsWith("VmHWM:")) return Long.parseLong(l.substring(6).replace("kB", "").trim());
      }
    } catch (Exception e) {
      // off Linux: zero
    }
    return 0;
  }

  static double begin() {
    if (MAC) {
      mac("reset");
      return cpuSecs();
    }
    try {
      Files.writeString(Path.of("/proc/self/clear_refs"), "5");
    } catch (Exception e) {
      // off Linux: no reset
    }
    return cpuSecs();
  }

  void end(double began) {
    cpuSecs += cpuSecs() - began;
    peakRssKb = Math.max(peakRssKb, hwmKb());
  }

  void print(String name, int reps) {
    System.out.printf(Locale.ROOT, "java_%s_usage cpu_secs=%.3f peak_rss_kb=%d%n",
        name, cpuSecs / Math.max(reps, 1), peakRssKb);
  }
}
