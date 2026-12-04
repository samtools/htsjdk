/*
 * htsjdk 5.0.0's CRAM 3.1 read-name tokeniser on names past 0x7F.
 *
 * The encoder splits each name into UTF-16 chars: a one-char fragment is written as the char's
 * low byte, a longer one as US-ASCII (so '?' per code point past 0x7F). The decoder widens a
 * char byte with sign extension, re-encodes the name in the platform charset (UTF-8 in the
 * oracle image) and puts it into a buffer of the declared length, so a name that grows fails
 * with a BufferOverflowException and one that shrinks leaves zeros at the end.
 *
 * Output: <case>.in <TAB> <hex of the separator-ended names>
 *         <case>.enc <TAB> <hex of NameTokenisationEncode.compress>
 *         <case>.dec <TAB> <hex of NameTokenisationDecode.uncompress> | err <exception class>
 */

import htsjdk.samtools.cram.compression.nametokenisation.NameTokenisationDecode;
import htsjdk.samtools.cram.compression.nametokenisation.NameTokenisationEncode;
import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;

public class CramNameTokeniserDump {

    static String hex(final byte[] b, final int from, final int to) {
        final StringBuilder sb = new StringBuilder();
        for (int i = from; i < to; i++) sb.append(String.format("%02x", b[i] & 0xff));
        return sb.toString();
    }

    static void emit(final String name, final String... names) {
        final ByteArrayOutputStream in = new ByteArrayOutputStream();
        for (final String n : names) {
            final byte[] b = n.getBytes(StandardCharsets.UTF_8);
            in.write(b, 0, b.length);
            in.write(0);
        }
        final byte[] input = in.toByteArray();
        System.out.println(name + ".in\t" + hex(input, 0, input.length));
        final ByteBuffer enc = new NameTokenisationEncode().compress(ByteBuffer.wrap(input), false, (byte) 0);
        final byte[] packed = new byte[enc.remaining()];
        enc.get(packed);
        System.out.println(name + ".enc\t" + hex(packed, 0, packed.length));
        String dec;
        try {
            final byte[] out = new NameTokenisationDecode().uncompress(ByteBuffer.wrap(packed), (byte) 0);
            dec = hex(out, 0, out.length);
        } catch (final Exception e) {
            dec = "err " + e.getClass().getSimpleName();
        }
        System.out.println(name + ".dec\t" + dec);
    }

    public static void main(final String[] args) {
        emit("ascii", "r1", "r2", "r2", "s10");
        emit("latin1_char", "h\u00e9");
        emit("latin1_char_then_ascii", "h\u00e9x", "h\u00e9y");
        emit("low_byte_shrinks", "h\u0101");
        emit("low_byte_shrinks_then_more", "h\u0101", "abc");
        emit("low_byte_same_length", "h\u20ac");
        emit("run_of_two", "h\u00e9\u00e9");
        emit("ascii_then_high", "a_\u00e9");
        emit("supplementary", "a\ud83d\ude00b");
        emit("supplementary_in_run", "a_\ud83d\ude00b");
        emit("high_in_second_name", "r1", "r\u00e91");
    }
}
