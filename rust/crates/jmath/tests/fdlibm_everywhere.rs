//! `jmath::math` is one code path on every target, so an x86-64 build and an aarch64 build give
//! the same bits (decision 0052).
//!
//! Two checks, because either alone can be fooled. The source check refuses any
//! architecture-dependent construct in the crate. The digest check runs the six functions over
//! 200,000 deterministic inputs and compares a hash of every output bit with the same hash computed
//! by arm64 Java 17 (`tools/jmath-conformance/FdlibmDigest.java`); CI runs it on x86-64, so a build
//! whose answers moved with the machine fails there.

const ARCH_DEPENDENT: [&str; 5] = [
    "target_arch",
    "target_feature",
    "is_x86_feature_detected",
    "is_aarch64_feature_detected",
    "std::arch",
];

#[test]
fn the_crate_has_no_architecture_dependent_code() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for word in ARCH_DEPENDENT {
            if text.contains(word) {
                found.push(format!("{}: {word}", path.display()));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// xorshift64, as `JMathDump.java` samples its random bit patterns.
fn inputs() -> impl Iterator<Item = f64> {
    let mut s: u64 = 88_172_645_463_325_252;
    std::iter::repeat_with(move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    })
    .map(f64::from_bits)
    .take(200_000)
}

/// FNV-1a over the output bits; NaNs are folded to one pattern, since their payload is not part
/// of any Java result a port prints.
fn digest() -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: f64| {
        let b = if v.is_nan() {
            0x7ff8_0000_0000_0000
        } else {
            v.to_bits()
        };
        for byte in b.to_le_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for x in inputs() {
        // Reduced copies keep exp, expm1 and pow out of the overflow region most of the time.
        let small = x % 800.0;
        let unit = (x.to_bits() >> 12) as f64 / (1u64 << 52) as f64;
        eat(jmath::math::log(x.abs()));
        eat(jmath::math::log10(x.abs()));
        eat(jmath::math::log1p(x));
        eat(jmath::math::exp(small));
        eat(jmath::math::expm1(small));
        eat(jmath::math::pow(unit * 20.0, small / 16.0));
        eat(jmath::math::pow(10.0, small / 10.0));
    }
    h
}

#[test]
fn every_target_computes_the_same_bits() {
    // `tools/jmath-conformance/FdlibmDigest.java` on arm64 Java 17.0.21.1, `Math` and `StrictMath`
    // alike, interpreted, C2 and `-Xcomp`.
    assert_eq!(
        digest(),
        6_591_175_633_838_381_106,
        "not aarch64 Java's Math: on x86-64 this means the targets disagree"
    );
}
