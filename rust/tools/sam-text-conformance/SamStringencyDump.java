/*
 * What htsjdk 5.0.0's SAMLineParser does at each stringency with a line it reports an error on:
 * an empty field, a name not in the dictionary, an invalid read base, a tag it cannot decode.
 *
 * 5.0.0 reports each through the stringency, so only STRICT refuses on that alone; at LENIENT
 * and SILENT the line goes on through the rest of the parser, where an empty number is still
 * fatal, a name, CIGAR or base is kept as written, and an undecodable tag is dropped.
 *
 * Output: <case>.in <TAB> <the line, tabs written as \t>
 *     and: <case>.<STRINGENCY> <TAB> ok <TAB> <getSAMString, newline stripped>
 *     or: <case>.<STRINGENCY> <TAB> err <TAB> <exception class>
 */

import htsjdk.samtools.*;

public class SamStringencyDump {

    static final String[] BASE = {
        "r1", "99", "chr1", "100", "60", "4M", "=", "300", "250", "ACGT", "?@AB", "NM:i:0", "XA:Z:x"
    };

    static String line(final int empty) {
        final String[] f = BASE.clone();
        if (empty >= 0) f[empty] = "";
        return String.join("\t", f);
    }

    public static void main(final String[] args) {
        final SAMFileHeader header = new SAMFileHeader();
        header.getSequenceDictionary().addSequence(new SAMSequenceRecord("chr1", 1000));
        final String[] names = {
            "qname", "flag", "rname", "pos", "mapq", "cigar", "rnext", "pnext", "tlen", "seq", "qual", "tag"
        };
        final java.util.List<String[]> cases = new java.util.ArrayList<>();
        cases.add(new String[] {"none", line(-1)});
        for (int i = 0; i < names.length; i++) cases.add(new String[] {names[i], line(i)});
        cases.add(new String[] {"trailing_tab", line(-1) + "\t"});
        cases.add(new String[] {"trailing_tabs", line(-1) + "\t\t"});
        cases.add(new String[] {"unmapped_qname", "\t4\t*\t0\t0\t*\t*\t0\t0\tACGT\t?@AB"});
        final String plain = "r1\t99\tchr1\t100\t60\t4M\t=\t300\t250\tACGT\t?@AB";
        cases.add(new String[] {"rname_unknown", plain.replace("\tchr1\t", "\tchrX\t")});
        cases.add(new String[] {"rnext_unknown", plain.replace("\t=\t", "\tchrY\t")});
        cases.add(new String[] {"rnext_named", plain.replace("\t=\t", "\tchr1\t")});
        cases.add(new String[] {"rname_empty_rnext_named", plain.replace("\tchr1\t100\t60\t4M\t=\t", "\t\t100\t60\t4M\tchr1\t")});
        cases.add(new String[] {"invalid_base", plain.replace("ACGT", "ACXT")});
        final String[][] tags = {
            {"tag_int_text", "XY:i:abc"}, {"tag_int_range", "XY:i:4294967296"}, {"tag_int_unsigned", "XY:i:4294967295"},
            {"tag_char_long", "XY:A:ab"}, {"tag_float_text", "XY:f:x"}, {"tag_hex_odd", "XY:H:abc"},
            {"tag_hex_bad", "XY:H:zz"}, {"tag_type_unknown", "XY:Q:1"}, {"tag_one_field", "XY"},
            {"tag_two_fields", "XY:Z"}, {"tag_name_long", "XYZ:i:1"}, {"tag_name_long_bad_value", "XYZ:i:x"},
            {"tag_name_short", "X:i:1"}, {"tag_array_byte_range", "XY:B:c,128"},
            {"tag_array_ubyte_range", "XY:B:C,256"}, {"tag_array_ubyte_max", "XY:B:C,255"},
            {"tag_array_ubyte_negative", "XY:B:C,-1"}, {"tag_array_short_range", "XY:B:s,32768"},
            {"tag_array_int_range", "XY:B:i,2147483648"}, {"tag_array_uint_max", "XY:B:I,4294967295"},
            {"tag_array_trailing_comma", "XY:B:c,1,2,"}, {"tag_array_comma_only", "XY:B:c,"},
            {"tag_array_empty", "XY:B:c"}, {"tag_array_bad_type", "XY:B:x,1"}, {"tag_array_long_type", "XY:B:cc,1"},
            {"tag_array_bad_item", "XY:B:i,1,a"}, {"tag_array_float_bad", "XY:B:f,1.5,q"},
            {"tag_array_inner_empty", "XY:B:c,1,,2"}, {"tag_bad_then_good", "XY:i:x\tXZ:i:5"}
        };
        for (final String[] t : tags) cases.add(new String[] {t[0], plain + "\t" + t[1]});
        // Parsed against a header with no @SQ, where 5.0.0 checks no name against the dictionary.
        cases.add(new String[] {"nodict_mapped", plain});
        cases.add(new String[] {"nodict_rnext_named", plain.replace("\t=\t", "\tchr2\t")});
        for (final String[] c : cases) {
            System.out.println(c[0] + ".in\t" + c[1].replace("\t", "\\t"));
            for (final ValidationStringency s : new ValidationStringency[] {
                ValidationStringency.STRICT, ValidationStringency.LENIENT, ValidationStringency.SILENT
            }) {
                final SAMLineParser p = new SAMLineParser(
                        new DefaultSAMRecordFactory(), s, c[0].startsWith("nodict_") ? new SAMFileHeader() : header, null, null);
                String out;
                try {
                    out = "ok\t" + p.parseLine(c[1]).getSAMString().replace("\n", "");
                } catch (final Exception e) {
                    out = "err\t" + e.getClass().getSimpleName();
                }
                System.out.println(c[0] + "." + s + "\t" + out);
            }
        }
    }
}
