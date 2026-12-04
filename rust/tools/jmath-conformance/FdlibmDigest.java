public final class FdlibmDigest {
    static long h;
    static void eat(double v) {
        long b = Double.isNaN(v) ? 0x7ff8000000000000L : Double.doubleToRawLongBits(v);
        for (int i = 0; i < 8; i++) { h ^= (b >>> (8 * i)) & 0xff; h *= 0x100000001b3L; }
    }
    public static void main(String[] a) {
        boolean strict = a.length > 0 && a[0].equals("strict");
        h = 0xcbf29ce484222325L;
        long s = 88172645463325252L;
        for (int i = 0; i < 200000; i++) {
            s ^= s << 13; s ^= s >>> 7; s ^= s << 17;
            double x = Double.longBitsToDouble(s);
            double small = x % 800.0;
            double unit = (double) (s >>> 12) / (double) (1L << 52);
            if (strict) {
                eat(StrictMath.log(Math.abs(x))); eat(StrictMath.log10(Math.abs(x))); eat(StrictMath.log1p(x));
                eat(StrictMath.exp(small)); eat(StrictMath.expm1(small));
                eat(StrictMath.pow(unit * 20.0, small / 16.0)); eat(StrictMath.pow(10.0, small / 10.0));
            } else {
                eat(Math.log(Math.abs(x))); eat(Math.log10(Math.abs(x))); eat(Math.log1p(x));
                eat(Math.exp(small)); eat(Math.expm1(small));
                eat(Math.pow(unit * 20.0, small / 16.0)); eat(Math.pow(10.0, small / 10.0));
            }
        }
        System.out.println(Long.toUnsignedString(h) + " " + System.getProperty("java.version") + " " + System.getProperty("os.arch") + (strict ? " StrictMath" : " Math"));
    }
}
