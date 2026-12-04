/*
 * SortingCollection of htsjdk 5.0.0: the order records come back in, whatever maxRecordsInRam
 * makes of the spills.
 *
 * Things worth measuring rather than reading:
 *
 *   - EQUAL RECORDS COME BACK IN THE ORDER THEY WERE ADDED: each batch goes through
 *     Arrays.parallelSort, which is stable for objects, and the MergingIterator's TreeSet breaks a
 *     tie between runs by the run's serial number, earliest first;
 *   - A BATCH SPILLS ON THE NEXT add, so exactly maxRecordsInRam records never touch the disk, and
 *     the rest spills at doneAdding only if something already has;
 *   - maxRecordsInRam OF ZERO IS REFUSED by the constructor.
 *
 * Records are (key, id) pairs, keys 0..19 so ties are everywhere, ids in the order added, sorted on
 * the key alone. The number of runs is the number of temporary files after doneAdding.
 *
 * Output:
 *
 *     input\t-\t<keys, in the order added>
 *     order\t<max>\t<ids, in the order read back>
 *     runs\t<max>\t<temporary files written>
 *     err\tmax=<max>\t<class>\t<message>
 *
 * Usage: SortingCollectionDump
 */
import htsjdk.samtools.util.CloseableIterator;
import htsjdk.samtools.util.SortingCollection;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class SortingCollectionDump {

    static final class Rec {
        final int key;
        final int id;

        Rec(final int key, final int id) {
            this.key = key;
            this.id = id;
        }
    }

    static final class RecCodec implements SortingCollection.Codec<Rec> {
        DataOutputStream out;
        DataInputStream in;

        public void setOutputStream(final OutputStream os) { out = new DataOutputStream(os); }

        public void setInputStream(final InputStream is) { in = new DataInputStream(is); }

        public void encode(final Rec r) {
            try {
                out.writeInt(r.key);
                out.writeInt(r.id);
            } catch (final IOException e) {
                throw new UncheckedIOException(e);
            }
        }

        public Rec decode() {
            try {
                final int key;
                try {
                    key = in.readInt();
                } catch (final EOFException e) {
                    return null;
                }
                return new Rec(key, in.readInt());
            } catch (final IOException e) {
                throw new UncheckedIOException(e);
            }
        }

        public RecCodec clone() { return new RecCodec(); }
    }

    static long state = 4242;

    static int next(final int bound) {
        state = state * 6364136223846793005L + 1442695040888963407L;
        return (int) ((state >>> 33) % bound);
    }

    public static void main(final String[] args) throws Exception {
        final int n = 500;
        final int[] keys = new int[n];
        for (int i = 0; i < n; i++) keys[i] = next(20);
        final StringBuilder in = new StringBuilder();
        for (int i = 0; i < n; i++) in.append(i == 0 ? "" : " ").append(keys[i]);
        System.out.println("input\t-\t" + in);

        for (final int max : new int[] {0, 1, 3, 64, 499, 500, 501, 10000}) {
            final Path dir = Files.createTempDirectory("sorting-collection-");
            try {
                final SortingCollection<Rec> sc = SortingCollection.newInstance(
                        Rec.class, new RecCodec(), Comparator.comparingInt((Rec r) -> r.key), max, dir);
                for (int i = 0; i < n; i++) sc.add(new Rec(keys[i], i));
                sc.doneAdding();
                final long runs;
                try (Stream<Path> files = Files.list(dir)) {
                    runs = files.count();
                }
                final List<String> ids = new ArrayList<>();
                try (CloseableIterator<Rec> it = sc.iterator()) {
                    while (it.hasNext()) ids.add(Integer.toString(it.next().id));
                }
                sc.cleanup();
                System.out.println("order\t" + max + "\t" + String.join(" ", ids));
                System.out.println("runs\t" + max + "\t" + runs);
            } catch (final Exception e) {
                System.out.println("err\tmax=" + max + "\t" + e.getClass().getSimpleName() + "\t" + e.getMessage());
            }
        }
    }
}
