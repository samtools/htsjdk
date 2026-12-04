/*
 * A .vcf.gz and its .tbi written in one pass by VariantContextWriterBuilder of htsjdk 5.0.0:
 * VCFWriter over a BlockCompressedOutputStream, with a TabixIndexCreator(dict, TabixFormat.VCF)
 * fed each record's virtual pointer before its line, and finalized at close.
 *
 * Things worth measuring rather than reading:
 *
 *   - THE FINAL POSITION IS TAKEN AFTER close() HAS FLUSHED THE LAST BLOCK AND WRITTEN THE
 *     TERMINATOR, which getFilePointer does not count, so the last chunk ends at the terminator;
 *   - THE INDEX FOLLOWS THE DEFLATER, since virtual pointers carry block addresses; run with
 *     -Dsamjdk.use_libdeflate=true, 5.0.0's default, so the bytes do not depend on the JDK's zlib;
 *   - A DICTIONARY ONLY SIZES THE BUILDER, so the .tbi is the same with or without one, but a
 *     contig the dictionary does not name is a NullPointerException;
 *   - THE END IS THE RECORD'S, so an INFO END= or a long REF widens its bins.
 *
 * Input: a VCF generated here (two samples, deletions and END= records, three contigs of which
 * one is empty, several BGZF blocks of text), read by VCFFileReader, whose genotypes are lazy.
 *
 * Output:
 *
 *     input\t-\t<hex of the plain VCF>
 *     gz\t<label>\t<hex of the .vcf.gz>
 *     tbi\t<label>\t<hex of the .tbi>
 *     err\t<label>\t<class>\t<message>
 *
 * Usage: VcfGzOnTheFlyDump
 */
import htsjdk.samtools.SAMSequenceDictionary;
import htsjdk.samtools.SAMSequenceRecord;
import htsjdk.variant.variantcontext.VariantContext;
import htsjdk.variant.variantcontext.writer.VariantContextWriter;
import htsjdk.variant.variantcontext.writer.VariantContextWriterBuilder;
import htsjdk.variant.vcf.VCFFileReader;
import htsjdk.variant.vcf.VCFHeader;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

public class VcfGzOnTheFlyDump {

    static long state = 9001;

    static int next(final int bound) {
        state = state * 6364136223846793005L + 1442695040888963407L;
        return (int) ((state >>> 33) % bound);
    }

    static String hex(final byte[] bytes) {
        final StringBuilder sb = new StringBuilder();
        for (final byte b : bytes) sb.append(String.format("%02x", b));
        return sb.toString();
    }

    static SAMSequenceDictionary dictionary(final boolean withChr2) {
        final SAMSequenceDictionary dict = new SAMSequenceDictionary();
        dict.addSequence(new SAMSequenceRecord("chr1", 400000));
        if (withChr2) dict.addSequence(new SAMSequenceRecord("chr2", 200000));
        dict.addSequence(new SAMSequenceRecord("chr3", 1000));
        return dict;
    }

    static void write(final String label, final VCFHeader header, final List<VariantContext> records,
                      final SAMSequenceDictionary dict, final Path dir) {
        final Path gz = dir.resolve(label + ".vcf.gz");
        final Path tbi = dir.resolve(label + ".vcf.gz.tbi");
        try {
            final VariantContextWriterBuilder builder = new VariantContextWriterBuilder().setOutputPath(gz);
            if (dict != null) builder.setReferenceDictionary(dict);
            try (VariantContextWriter writer = builder.build()) {
                writer.writeHeader(header);
                for (final VariantContext vc : records) writer.add(vc);
            }
            System.out.println("gz\t" + label + "\t" + hex(Files.readAllBytes(gz)));
            System.out.println("tbi\t" + label + "\t" + hex(Files.readAllBytes(tbi)));
        } catch (final Exception e) {
            System.out.println("err\t" + label + "\t" + e.getClass().getSimpleName() + "\t" + e.getMessage());
        }
    }

    public static void main(final String[] args) throws Exception {
        final StringBuilder v = new StringBuilder();
        v.append("##fileformat=VCFv4.2\n");
        v.append("##INFO=<ID=END,Number=1,Type=Integer,Description=\"End\">\n");
        v.append("##INFO=<ID=DP,Number=1,Type=Integer,Description=\"Depth\">\n");
        v.append("##FORMAT=<ID=GT,Number=1,Type=String,Description=\"Genotype\">\n");
        v.append("##FORMAT=<ID=DP,Number=1,Type=Integer,Description=\"Depth\">\n");
        v.append("##contig=<ID=chr1,length=400000>\n##contig=<ID=chr2,length=200000>\n");
        v.append("##contig=<ID=chr3,length=1000>\n");
        v.append("#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\tS1\tS2\n");
        final String[] gts = {"0/0", "0/1", "1/1", "./.", "0|1"};
        int pos = 0;
        for (int i = 0; i < 5000; i++) {
            pos += 1 + next(120);
            final int kind = next(10);
            final String ref = kind == 0 ? "ACGTACGTACGTAC" : kind == 1 ? "A" : "C";
            final String alt = kind == 0 ? "A" : kind == 1 ? "<DEL>" : "T";
            final String info = (kind == 1 ? "END=" + (pos + 500 + next(20000)) + ";" : "") + "DP=" + next(90);
            v.append("chr1\t").append(pos).append("\tv").append(i).append('\t').append(ref).append('\t')
                    .append(alt).append("\t").append(next(99)).append("\tPASS\t").append(info)
                    .append("\tGT:DP\t").append(gts[next(5)]).append(':').append(next(60)).append('\t')
                    .append(gts[next(5)]).append(':').append(next(60)).append('\n');
        }
        for (int i = 0; i < 300; i++) {
            v.append("chr2\t").append(1000 + 400 * i).append("\tw").append(i)
                    .append("\tA\tG\t50\tPASS\tDP=7\tGT:DP\t0/1:3\t1/1:4\n");
        }
        final byte[] text = v.toString().getBytes(StandardCharsets.UTF_8);
        System.out.println("input\t-\t" + hex(text));

        final Path dir = Files.createTempDirectory("vcf-gz-on-the-fly-");
        final File plain = dir.resolve("input.vcf").toFile();
        Files.write(plain.toPath(), text);
        final VCFHeader header;
        final List<VariantContext> records = new ArrayList<>();
        try (VCFFileReader reader = new VCFFileReader(plain, false)) {
            header = reader.getFileHeader();
            for (final VariantContext vc : reader) records.add(vc);
        }

        write("dict", header, records, dictionary(true), dir);
        write("no-dict", header, records, null, dir);
        write("chr1-only", header, records.subList(0, 3000), dictionary(true), dir);
        write("header-only", header, List.of(), dictionary(true), dir);
        write("contig-not-in-dict", header, records, dictionary(false), dir);
    }
}
