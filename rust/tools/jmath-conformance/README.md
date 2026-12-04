# Java math conformance

Generates the corpus that `crates/jmath` is validated against.

## Run

```sh
docker run --rm --platform linux/amd64 \
  -v "$PWD":/harness:ro -v <jars>:/j:ro -v <out>:/out -w /work htsjdk-rs-oracle:5.0.0 \
  'cp /harness/JMathDump.java . && javac -cp /j/commons-math3-3.6.1.jar -d . JMathDump.java \
   && java -cp .:/j/commons-math3-3.6.1.jar JMathDump /out/jmath.csv'
gzip -9 jmath.csv
```

Requires `commons-math3-3.6.1.jar` (sha256
`1e56d7b058d28b65abd256b8458e3885b674c1d588fa43cd7d1cbb9c7ef2b308`) for `FastMath`.

## Format

`function,input_bits,math_bits,strictmath_bits,fastmath_bits`, all hex raw bit patterns.

Bits and not decimal, deliberately: decimal rendering discards exactly the last-place
difference the corpus exists to measure.

## Why three columns of output

`java.lang.Math`, `java.lang.StrictMath` and commons-math3 `FastMath` are three different
functions that disagree pairwise. GATK calls all three depending on the call site. See
`../../docs/decisions/0005-java-math-has-three-implementations.md`.

## Sampling

Stratified rather than uniform, because the failures live at the edges: special values, the
`(0,1]` probability range that `log10` sees in every genotype likelihood, phred-scale
magnitudes for `exp`, a dense sweep around 1.0, subnormals, and 40,000 pseudo-random bit
patterns. 44,996 inputs, 809,930 rows.

## The aarch64 witness (decision 0052)

`crates/jmath/tests/data/jmath.aarch64.csv.gz` is `JMathDump` run on arm64 Java 17.0.21.1
(Homebrew `openjdk@17`, macOS; FastMath from commons-math3 3.5, whose column is not used), cut to
`log`, `log10`, `exp`, `pow`, `log1p` and `expm1`, keeping the `Math` column, and only the rows
where it differs from the amd64 corpus's (7,826) plus every special and subnormal input (1,288).
On every other point arm64 `Math` equals the amd64 corpus's `StrictMath` column, which
`math_is_strictmath_on_every_point` asserts. The amd64 corpus is unchanged.

```sh
javac -cp commons-math3.jar -d . JMathDump.java
java -cp .:commons-math3.jar JMathDump jmath.aarch64.full.csv   # then filter as above
```

`FdlibmDigest.java` prints the hash `tests/fdlibm_everywhere.rs` pins: the same 200,000 inputs
through `Math` (and `StrictMath`, same answer) on arm64 Java 17.
