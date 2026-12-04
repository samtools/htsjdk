import htsjdk.samtools.seekablestream.SeekableMemoryStream;
import htsjdk.samtools.util.BlockCompressedFilePointerUtil;
import htsjdk.samtools.util.BlockCompressedInputStream;
import htsjdk.samtools.util.BlockCompressedOutputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/**
 * `BlockCompressedInputStream.seek` on small files of short blocks: where a virtual pointer may
 * stand, what is read from there, and what `getFilePointer` says before and after.
 *
 * Rows: `file <case> <hex>` (the file, so the port reads the same bytes whatever its deflater
 * writes) and `seek <case> <answers>`, one answer per operation joined by a literal `\n`. An
 * operation is `block offset length`: the virtual pointer of `offset` in the `block`th block (a
 * block past the last is the file's length, -1 the address 5, which is no block), then reads until
 * `length` bytes are read or a read answers -1. How many calls that takes is not recorded: a
 * Java `read` crosses blocks, a Rust one stops at the end of one.
 */
public class SeekDump {
  static final String SOURCE = "seek-dump";

  static byte[] payload(int n, int seed) {
    byte[] b = new byte[n];
    for (int i = 0; i < n; i++) b[i] = (byte) ('a' + (i * 7 + seed) % 26);
    return b;
  }

  static byte[] three() throws Exception {
    ByteArrayOutputStream bytes = new ByteArrayOutputStream();
    BlockCompressedOutputStream out = new BlockCompressedOutputStream(bytes, (File) null);
    out.write(payload(100, 1));
    out.flush();
    out.write(payload(200, 2));
    out.flush();
    out.write(payload(300, 3));
    out.close();
    return bytes.toByteArray();
  }

  static List<Long> addresses(byte[] file) {
    List<Long> at = new ArrayList<>();
    int i = 0;
    while (i + 18 <= file.length) {
      at.add((long) i);
      i += ((file[i + 16] & 0xff) | (file[i + 17] & 0xff) << 8) + 1;
    }
    return at;
  }

  static String run(byte[] file, int[][] ops) {
    List<Long> blocks = addresses(file);
    StringBuilder answers = new StringBuilder();
    BlockCompressedInputStream in;
    try {
      in = new BlockCompressedInputStream(new SeekableMemoryStream(file, SOURCE));
    } catch (Exception e) {
      return "open " + describe(e);
    }
    for (int[] op : ops) {
      long address = op[0] < 0 ? 5 : op[0] < blocks.size() ? blocks.get(op[0]) : file.length;
      long pointer = BlockCompressedFilePointerUtil.makeFilePointer(address, op[1]);
      if (answers.length() > 0) answers.append("\\n");
      answers.append(pointer).append(" len=").append(op[2]).append(" ");
      try {
        in.seek(pointer);
        answers.append("fp=").append(in.getFilePointer());
        byte[] buffer = new byte[op[2]];
        int got = 0;
        while (got < op[2]) {
          int n = in.read(buffer, got, op[2] - got);
          if (n < 0) break;
          got += n;
        }
        answers.append(" read=")
            .append(new String(Arrays.copyOf(buffer, got), "ISO-8859-1"))
            .append(" fp=").append(in.getFilePointer());
      } catch (Exception e) {
        answers.append(describe(e));
      }
    }
    return answers.toString();
  }

  static String describe(Exception e) {
    String message = String.valueOf(e.getMessage()).replace(" for " + SOURCE, "").replace(SOURCE, "");
    return e.getClass().getSimpleName() + ": " + message;
  }

  static String hex(byte[] b) {
    StringBuilder s = new StringBuilder();
    for (byte x : b) s.append(String.format("%02x", x));
    return s.toString();
  }

  public static void main(String[] args) throws Exception {
    byte[] three = three();
    byte[] noterm = Arrays.copyOf(three, three.length - 28);
    byte[] concat = new byte[2 * three.length];
    System.arraycopy(three, 0, concat, 0, three.length);
    System.arraycopy(three, 0, concat, three.length, three.length);
    long second = addresses(three).get(1);
    byte[] cut = Arrays.copyOf(three, (int) second + 20);
    byte[] headless = Arrays.copyOf(three, (int) second + 10);
    int[][] walk = {
      {0, 0, 50}, {0, 50, 100}, {0, 100, 10}, {1, 0, 250}, {1, 199, 1}, {1, 200, 5},
      {2, 300, 5}, {2, 299, 5}, {3, 0, 5}, {4, 0, 5}, {0, 101, 1}, {1, 7, 700}, {-1, 0, 1},
      {2, 0, 1}, {2, 1, 1}, {0, 3, 2}, {2, 301, 1},
    };
    Object[][] cases = {
      {"three", three, walk},
      {"noterm", noterm, walk},
      {"concat", concat, new int[][] {
        {2, 290, 30}, {3, 0, 5}, {3, 0, 0}, {2, 300, 20}, {4, 100, 1}, {7, 0, 1}, {8, 0, 1},
        {6, 300, 1}, {6, 299, 9}, {0, 0, 1300}}},
      {"cut", cut, new int[][] {{0, 0, 100}, {0, 100, 1}, {1, 0, 1}, {0, 50, 200}, {2, 0, 1}}},
      {"headless", headless, new int[][] {{1, 0, 1}, {0, 99, 5}, {0, 100, 1}}},
      {"empty", new byte[0], new int[][] {{0, 0, 1}, {0, 1, 1}}},
      {"terminator", Arrays.copyOfRange(three, three.length - 28, three.length),
        new int[][] {{0, 0, 1}, {1, 0, 1}, {0, 1, 1}}},
    };
    for (Object[] c : cases) {
      System.out.println("file\t" + c[0] + "\t" + hex((byte[]) c[1]));
      System.out.println("seek\t" + c[0] + "\t" + run((byte[]) c[1], (int[][]) c[2]));
    }
  }
}
