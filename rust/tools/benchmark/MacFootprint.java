import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodType;
import jdk.incubator.foreign.CLinker;
import jdk.incubator.foreign.FunctionDescriptor;
import jdk.incubator.foreign.MemoryAccess;
import jdk.incubator.foreign.MemoryAddress;
import jdk.incubator.foreign.MemorySegment;
import jdk.incubator.foreign.ResourceScope;

/**
 * macOS's per-interval peak physical footprint, the twin of Linux's VmHWM after clear_refs:
 * proc_reset_footprint_interval, then rusage_info_v4.ri_interval_max_phys_footprint.
 */
public final class MacFootprint {
  static final MethodHandle RUSAGE;
  static final MethodHandle RESET;
  static final int PID = (int) ProcessHandle.current().pid();
  static final MemorySegment BUF = MemorySegment.allocateNative(512, ResourceScope.globalScope());

  static {
    CLinker c = CLinker.getInstance();
    RUSAGE = c.downcallHandle(CLinker.systemLookup().lookup("proc_pid_rusage").get(),
        MethodType.methodType(int.class, int.class, int.class, MemoryAddress.class),
        FunctionDescriptor.of(CLinker.C_INT, CLinker.C_INT, CLinker.C_INT, CLinker.C_POINTER));
    RESET = c.downcallHandle(CLinker.systemLookup().lookup("proc_reset_footprint_interval").get(),
        MethodType.methodType(int.class, int.class),
        FunctionDescriptor.of(CLinker.C_INT, CLinker.C_INT));
  }

  public static long reset() throws Throwable {
    return (int) RESET.invokeExact(PID);
  }

  /** ri_interval_max_phys_footprint, in kB. */
  public static long peakKb() throws Throwable {
    int unused = (int) RUSAGE.invokeExact(PID, 4, BUF.address());
    return MemoryAccess.getLongAtOffset(BUF, 280) / 1024;
  }

}
