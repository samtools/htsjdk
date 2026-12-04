/*
 * Tabix queries of htsjdk 5.0.0, at the two levels a caller meets them: TabixReader's lines
 * (query by tid and 0-based half-open bounds, and by region string), and TabixFeatureReader's VCF
 * records (AbstractFeatureReader.getFeatureReader(path, VCFCodec, true).query).
 *
 * The files are written here: a VCF and a BED, BGZF by BlockCompressedOutputStream, each indexed
 * by IndexFactory.createTabixIndex. Things worth measuring rather than reading:
 *
 *   - A LINE'S END IS THE PRESET'S: VCF takes REF's length or an INFO END=, which is only found
 *     at the start of INFO or after a ';', and BED's end column;
 *     (probe rows query one base 1, 5 and 200 bases past the first records of each kind);
 *   - THE ITERATOR STOPS AT THE FIRST LINE AT OR PAST THE END, or on another contig, rather than
 *     skipping it, so lines out of order end a query early;
 *   - CHUNKS BELOW THE LINEAR INDEX'S MINIMUM ARE DROPPED, and a start past the linear index takes
 *     its last entry;
 *   - A REGION STRING IS chr, chr:beg or chr:beg-end, 1-based in and 0-based out; an unknown
 *     contig answers nothing and a non-number is NumberFormatException;
 *   - THE FEATURE READER FILTERS AGAIN by the decoded record, stopping past the end.
 *
 * Output:
 *
 *     file\t<name>\t<hex>          the data file, then its .tbi as file\t<name>.tbi
 *     lines\t<label>\t<count>\t<first column:second column of each line, space-separated, or ->
 *     vcf\t<label>\t<count>\t<contig:start-end:id of each record, or ->
 *     err\t<label>\t<class>\t<message>
 *
 * Usage: TabixQueryDump
 */
import htsjdk.samtools.util.BlockCompressedOutputStream;
import htsjdk.tribble.AbstractFeatureReader;
import htsjdk.tribble.FeatureReader;
import htsjdk.tribble.bed.BEDCodec;
import htsjdk.tribble.index.IndexFactory;
import htsjdk.tribble.index.tabix.TabixFormat;
import htsjdk.tribble.index.tabix.TabixIndex;
import htsjdk.tribble.readers.TabixReader;
import htsjdk.variant.variantcontext.VariantContext;
import htsjdk.variant.vcf.VCFCodec;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;

public class TabixQueryDump {

    static String hex(final byte[] bytes) {
        final StringBuilder sb = new StringBuilder();
        for (final byte b : bytes) sb.append(String.format("%02x", b));
        return sb.toString();
    }

    static long state = 4242;

    static int next(final int bound) {
        state = state * 6364136223846793005L + 1442695040888963407L;
        return (int) ((state >>> 33) % bound);
    }

    static File write(final String name, final String text) throws Exception {
        final File f = File.createTempFile("tabix-query-dump-", name);
        f.deleteOnExit();
        try (BlockCompressedOutputStream out = new BlockCompressedOutputStream(f)) {
            out.write(text.getBytes(StandardCharsets.ISO_8859_1));
        }
        return f;
    }

    static void emitFile(final String name, final File data, final TabixIndex index) throws Exception {
        final File tbi = new File(data.getPath() + ".tbi");
        tbi.deleteOnExit();
        index.write(tbi.toPath());
        System.out.println("file\t" + name + "\t" + hex(Files.readAllBytes(data.toPath())));
        System.out.println("file\t" + name + ".tbi\t" + hex(Files.readAllBytes(tbi.toPath())));
    }

    static void lines(final String label, final TabixReader reader, final QuerySupplier q) {
        try {
            final TabixReader.Iterator it = q.get(reader);
            final List<String> keys = new ArrayList<>();
            String line;
            while ((line = it.next()) != null) {
                final String[] cols = line.split("\t", 3);
                keys.add(cols[0] + ":" + (cols.length > 1 ? cols[1] : ""));
            }
            System.out.println("lines\t" + label + "\t" + keys.size() + "\t"
                    + (keys.isEmpty() ? "-" : String.join(" ", keys)));
        } catch (final Exception e) {
            System.out.println("err\t" + label + "\t" + e.getClass().getSimpleName() + "\t" + e.getMessage());
        }
    }

    interface QuerySupplier {
        TabixReader.Iterator get(TabixReader r) throws Exception;
    }

    static void vcf(final String label, final FeatureReader<VariantContext> reader, final String chr,
                    final int start, final int end) {
        try {
            final List<String> keys = new ArrayList<>();
            for (final VariantContext vc : reader.query(chr, start, end)) {
                keys.add(vc.getContig() + ":" + vc.getStart() + "-" + vc.getEnd() + ":" + vc.getID());
            }
            System.out.println("vcf\t" + label + "\t" + keys.size() + "\t"
                    + (keys.isEmpty() ? "-" : String.join(" ", keys)));
        } catch (final Exception e) {
            System.out.println("err\t" + label + "\t" + e.getClass().getSimpleName() + "\t" + e.getMessage());
        }
    }

    public static void main(final String[] args) throws Exception {
        // The VCF: chr1 dense, with deletions and END= records, chr2 sparse, chr3 declared and empty.
        final StringBuilder v = new StringBuilder();
        v.append("##fileformat=VCFv4.2\n");
        v.append("##INFO=<ID=END,Number=1,Type=Integer,Description=\"End\">\n");
        v.append("##INFO=<ID=XEND,Number=1,Type=Integer,Description=\"Not an end\">\n");
        v.append("##contig=<ID=chr1,length=300000>\n##contig=<ID=chr2,length=100000>\n");
        v.append("##contig=<ID=chr3,length=1000>\n");
        v.append("#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\n");
        int pos = 0;
        // The first records of each kind, probed one base past their start below.
        final List<int[]> probes = new ArrayList<>();
        final int[] probed = new int[8];
        for (int i = 0; i < 4000; i++) {
            pos += 1 + next(150);
            final String ref;
            final String alt;
            String info = ".";
            final int kind = next(8);
            if (kind < 5 && probed[kind]++ < 4) probes.add(new int[] {pos, kind});
            switch (kind) {
                case 0: ref = "ACGTACGTAC"; alt = "A"; break;
                case 1: ref = "A"; alt = "<DEL>"; info = "END=" + (pos + 2000 + next(30000)); break;
                case 2: ref = "C"; alt = "<DUP>"; info = "XEND=" + (pos + 50000) + ";END=" + (pos + 300); break;
                case 3: ref = "G"; alt = "<INV>"; info = "XEND=" + (pos + 90000); break;
                default: ref = "T"; alt = "C";
            }
            v.append("chr1\t").append(pos).append("\tv").append(i).append('\t').append(ref).append('\t')
                    .append(alt).append("\t50\tPASS\t").append(info).append('\n');
        }
        for (int i = 0; i < 200; i++) {
            v.append("chr2\t").append(10000 + 300 * i).append("\tw").append(i).append("\tA\tG\t50\tPASS\t.\n");
        }
        final File vcfFile = write(".vcf.gz", v.toString());
        emitFile("calls.vcf.gz", vcfFile,
                IndexFactory.createTabixIndex(vcfFile, new VCFCodec(), TabixFormat.VCF, null));

        // The BED: 0-based, with a comment line inside and features of every length.
        final StringBuilder b = new StringBuilder();
        b.append("track name=t\n");
        int start = 0;
        for (int i = 0; i < 3000; i++) {
            start += next(200);
            b.append("chrA\t").append(start).append('\t').append(start + 1 + next(i % 50 == 0 ? 40000 : 300))
                    .append("\tb").append(i).append('\n');
        }
        for (int i = 0; i < 50; i++) {
            b.append("chrB\t").append(100 * i).append('\t').append(100 * i + 50).append("\tc").append(i).append('\n');
        }
        final File bedFile = write(".bed.gz", b.toString());
        emitFile("regions.bed.gz", bedFile,
                IndexFactory.createTabixIndex(bedFile, new BEDCodec(), TabixFormat.BED, null));

        try (TabixReader r = new TabixReader(vcfFile.getPath())) {
            lines("vcf 0:1000-2000", r, x -> x.query(0, 1000, 2000));
            lines("vcf 0:0-1", r, x -> x.query(0, 0, 1));
            lines("vcf 0:150000-150001", r, x -> x.query(0, 150000, 150001));
            lines("vcf 0:250000-300000", r, x -> x.query(0, 250000, 300000));
            lines("vcf 0:299990-2147483647", r, x -> x.query(0, 299990, Integer.MAX_VALUE));
            lines("vcf 0:600000-700000", r, x -> x.query(0, 600000, 700000));
            lines("vcf 1:0-2147483647", r, x -> x.query(1, 0, Integer.MAX_VALUE));
            lines("vcf 1:20000-20001", r, x -> x.query(1, 20000, 20001));
            lines("vcf 2 empty", r, x -> x.query(2, 0, 1000));
            lines("vcf tid 9", r, x -> x.query(9, 0, 1000));
            lines("vcf tid -1", r, x -> x.query(-1, 0, 1000));
            lines("vcf beg < 0", r, x -> x.query(0, -5, 1000));
            lines("vcf end 0", r, x -> x.query(0, 0, 0));
            lines("vcf beg >= end", r, x -> x.query(0, 2000, 1000));
            lines("vcf reg chr1:5000-6000", r, x -> x.query("chr1:5000-6000"));
            lines("vcf reg chr1:5000", r, x -> x.query("chr1:5000"));
            lines("vcf reg chr2", r, x -> x.query("chr2"));
            lines("vcf reg chrX", r, x -> x.query("chrX:1-100"));
            lines("vcf reg chr1:abc", r, x -> x.query("chr1:abc-100"));
            lines("vcf reg chr1:10-", r, x -> x.query("chr1:10-"));
            lines("vcf name chr1 100000 101000", r, x -> x.query("chr1", 100000, 101000));
            // One base inside each probed record's REF, or its END, or past where an XEND would end
            // it: the label carries the 0-based bounds.
            for (final int[] p : probes) {
                for (final int past : new int[] {1, 5, 200}) {
                    final int beg = p[0] - 1 + past;
                    lines("probe 0:" + beg + "-" + (beg + 1), r, x -> x.query(0, beg, beg + 1));
                }
            }
        }
        try (TabixReader r = new TabixReader(bedFile.getPath())) {
            lines("bed 0:1000-2000", r, x -> x.query(0, 1000, 2000));
            lines("bed 0:0-1", r, x -> x.query(0, 0, 1));
            lines("bed 0:100000-100500", r, x -> x.query(0, 100000, 100500));
            lines("bed 0:299000-2147483647", r, x -> x.query(0, 299000, Integer.MAX_VALUE));
            lines("bed 1:0-2147483647", r, x -> x.query(1, 0, Integer.MAX_VALUE));
            lines("bed 1:120-180", r, x -> x.query(1, 120, 180));
            lines("bed reg chrB:101-150", r, x -> x.query("chrB:101-150"));
        }
        try (FeatureReader<VariantContext> fr =
                     AbstractFeatureReader.getFeatureReader(vcfFile.getPath(), new VCFCodec(), true)) {
            vcf("feature chr1:1000-2000", fr, "chr1", 1000, 2000);
            vcf("feature chr1:1-1", fr, "chr1", 1, 1);
            vcf("feature chr1:150000-150010", fr, "chr1", 150000, 150010);
            vcf("feature chr1:280000-300000", fr, "chr1", 280000, 300000);
            vcf("feature chr2:1-100000", fr, "chr2", 1, 100000);
            vcf("feature chr2:10301-10301", fr, "chr2", 10301, 10301);
            vcf("feature chr3", fr, "chr3", 1, 1000);
            vcf("feature chrX", fr, "chrX", 1, 1000);
        }
    }
}
