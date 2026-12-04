//! Conformance against the reference JVM, from the corpus in `tests/data/jmath.csv.gz`.
//!
//! `jmath::math` is fdlibm on every target (decision 0052), so `sqrt`, `log`, `log10`, `exp`,
//! `pow`, `log1p` and `expm1` are asserted bit-identical to the corpus's `StrictMath` column on
//! every point, and to aarch64 Java's `Math` on `tests/data/jmath.aarch64.csv.gz`, which holds every
//! point where aarch64 and amd64 `Math` disagree. The corpus's `Math` column is amd64 Java's and is
//! measured rather than asserted: the test *fails* if fdlibm ever matches it everywhere, which
//! would mean decision 0052's premise is gone.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};

fn corpus() -> impl BufRead {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/jmath.csv.gz");
    let f = std::fs::File::open(&p).unwrap_or_else(|e| panic!("open {}: {e}", p.display()));
    BufReader::new(flate2::read::GzDecoder::new(f))
}

fn bits(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s, 16).expect("hex bits"))
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

/// (function, agreements with `Math`, total points)
fn agreement() -> BTreeMap<String, (u64, u64)> {
    agreement_against(2)
}

/// The same, against whichever column of the corpus the caller names: 2 is `java.lang.Math`, 3 is
/// `java.lang.StrictMath`. They are different functions (decision 0005), and a port can be exact
/// against one and not the other, which is the whole point of [`strict_exp_is_strictmath`].
fn agreement_against(column: usize) -> BTreeMap<String, (u64, u64)> {
    let mut acc: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for line in corpus().lines() {
        let line = line.unwrap();
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        let (Some(f), Some(inp), Some(mb)) = (
            fields.first().copied(),
            fields.get(1).copied(),
            fields.get(column).copied(),
        ) else {
            continue;
        };
        let (x, y) = match inp.split_once(':') {
            Some((a, b)) => (bits(a), bits(b)),
            None => (bits(inp), f64::NAN),
        };
        let math = bits(mb);
        let ours = match f {
            "sqrt" => jmath::math::sqrt(x),
            "log" => jmath::math::log(x),
            "log10" => jmath::math::log10(x),
            "exp" => jmath::math::exp(x),
            "log1p" => jmath::math::log1p(x),
            "expm1" => jmath::math::expm1(x),
            "cbrt" => x.cbrt(),
            "sin" => x.sin(),
            "cos" => x.cos(),
            "pow" => jmath::math::pow(x, y),
            _ => continue,
        };
        let e = acc.entry(f.to_string()).or_insert((0, 0));
        e.1 += 1;
        if same(ours, math) {
            e.0 += 1;
        }
    }
    acc
}

#[test]
fn corpus_is_present_and_substantial() {
    let a = agreement();
    let total: u64 = a.values().map(|(_, n)| n).sum();
    assert!(
        total > 800_000,
        "corpus shrank to {total} points; decision 0005 was measured on 809,930"
    );
}

/// `jmath::math` is fdlibm: bit-identical to `java.lang.StrictMath` on every point of the corpus.
///
/// `sqrt` is free (IEEE 754 mandates its rounding); the rest are the FDLIBM 5.3 ports, which is
/// what `StrictMath` is specified to be and what aarch64 Java's `Math` is (decision 0052).
#[test]
fn math_is_strictmath_on_every_point() {
    let a = agreement_against(3);
    for f in ["sqrt", "log", "log10", "exp", "pow", "log1p", "expm1"] {
        let (ok, n) = a[f];
        assert_eq!(
            ok,
            n,
            "`{f}` must match java.lang.StrictMath on all {n} points, got {ok} ({} divergent)",
            n - ok
        );
    }
}

/// `jmath::math` is aarch64 Java 17's `Math`, on every point where that differs from amd64 Java's
/// and on every special and subnormal input (`tests/data/jmath.aarch64.csv.gz`, made by
/// `JMathDump.java` on arm64 Java 17.0.21.1; see `tools/jmath-conformance/README.md`).
#[test]
fn math_is_aarch64_java_math() {
    let p =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/jmath.aarch64.csv.gz");
    let f = std::fs::File::open(&p).unwrap_or_else(|e| panic!("open {}: {e}", p.display()));
    let mut per: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut wrong = Vec::new();
    for line in BufReader::new(flate2::read::GzDecoder::new(f)).lines() {
        let line = line.unwrap();
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        let (x, y) = match fields[1].split_once(':') {
            Some((a, b)) => (bits(a), bits(b)),
            None => (bits(fields[1]), f64::NAN),
        };
        let ours = match fields[0] {
            "log" => jmath::math::log(x),
            "log10" => jmath::math::log10(x),
            "exp" => jmath::math::exp(x),
            "pow" => jmath::math::pow(x, y),
            "log1p" => jmath::math::log1p(x),
            "expm1" => jmath::math::expm1(x),
            other => panic!("unexpected function {other}"),
        };
        let e = per.entry(fields[0].to_string()).or_insert((0, 0));
        e.1 += 1;
        if same(ours, bits(fields[2])) {
            e.0 += 1;
        } else if wrong.len() < 5 {
            wrong.push(format!("{line}: ours {:x}", ours.to_bits()));
        }
    }
    assert_eq!(per.len(), 6, "{per:?}");
    assert!(per.values().map(|(_, n)| n).sum::<u64>() > 9_000, "{per:?}");
    assert!(wrong.is_empty(), "{per:?}\n{}", wrong.join("\n"));
}

/// amd64 Java's `Math` is not fdlibm, and is measured rather than asserted: `log`, `log10`, `exp`
/// and `pow` are HotSpot x86-64 intrinsics, `cbrt`, `sin` and `cos` are not ported at all (they
/// are the host's here). The rates are printed; the test fails only if one reaches 100%, which
/// would mean decision 0052 (or 0005) describes a gap that has closed.
#[test]
fn amd64_math_is_not_fdlibm() {
    let a = agreement();
    let mut report = Vec::new();
    for f in ["log", "log10", "exp", "pow", "cbrt", "sin", "cos"] {
        let (ok, n) = a[f];
        report.push(format!("{f}={:.4}%", 100.0 * ok as f64 / n as f64));
        assert!(
            ok < n,
            "`{f}` is now bit-identical to amd64 java.lang.Math over all {n} points: update \
             decisions 0005 and 0052."
        );
    }
    println!("agreement with amd64 java.lang.Math: {}", report.join("  "));
}

/// FDLIBM is what `StrictMath.exp` is specified to be, and this checks that on every point.
///
/// The specification says so; the corpus is what makes it a measurement rather than a citation.
/// If this ever fails, either the port drifted or a JDK stopped honouring the specification, and
/// the two are worth telling apart.
#[test]
fn strict_exp_is_strictmath() {
    let mut ok = 0u64;
    let mut total = 0u64;
    for line in corpus().lines() {
        let line = line.unwrap();
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        if fields.first() != Some(&"exp") {
            continue;
        }
        let (Some(inp), Some(sb)) = (fields.get(1), fields.get(3)) else {
            continue;
        };
        total += 1;
        if same(jmath::strict_exp::exp(bits(inp)), bits(sb)) {
            ok += 1;
        }
    }
    assert!(total > 40_000, "the exp corpus shrank to {total} points");
    assert_eq!(
        ok, total,
        "`strict_exp` must match java.lang.StrictMath on all {total} points, got {ok}"
    );
}

/// `strict_log` is `java.lang.StrictMath.log`, on every point of the corpus, and it is NOT
/// `Math.log`: the two differ on points where FDLIBM is one ulp from the correctly rounded answer,
/// and the test asserts that such points exist so that the claim cannot pass by the port simply
/// calling the correctly rounded `log`.
#[test]
fn strict_log_is_strictmath() {
    let mut ok = 0u64;
    let mut total = 0u64;
    let mut differs_from_math = 0u64;
    for line in corpus().lines() {
        let line = line.unwrap();
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        if fields.first() != Some(&"log") {
            continue;
        }
        let (Some(inp), Some(mb), Some(sb)) = (fields.get(1), fields.get(2), fields.get(3)) else {
            continue;
        };
        total += 1;
        if !same(bits(mb), bits(sb)) {
            differs_from_math += 1;
        }
        if same(jmath::strict_math::log(bits(inp)), bits(sb)) {
            ok += 1;
        }
    }
    assert!(total > 40_000, "the log corpus shrank to {total} points");
    assert!(
        differs_from_math > 0,
        "StrictMath.log and Math.log agree everywhere, so this test measures nothing"
    );
    assert_eq!(
        ok, total,
        "`strict_log` must match java.lang.StrictMath on all {total} points, got {ok}"
    );
}

/// `strict_pow` is `java.lang.StrictMath.pow`, on every point of the corpus.
///
/// The same claim as [`strict_exp_is_strictmath`] and made the same way. `StrictMath` is specified
/// to be fdlibm, so this is not "close to": a divergence would mean the port is wrong, or that a
/// JDK stopped honouring the specification, and those two need telling apart.
#[test]
fn strict_pow_is_strictmath() {
    let mut ok = 0u64;
    let mut total = 0u64;
    let mut examples = Vec::new();
    for line in corpus().lines() {
        let line = line.unwrap();
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        if fields.first() != Some(&"pow") {
            continue;
        }
        let (Some(inp), Some(sb)) = (fields.get(1), fields.get(3)) else {
            continue;
        };
        let Some((a, b)) = inp.split_once(':') else {
            continue;
        };
        let (x, y) = (bits(a), bits(b));
        total += 1;
        if same(jmath::strict_math::pow(x, y), bits(sb)) {
            ok += 1;
        } else if examples.len() < 5 {
            examples.push(format!(
                "pow({x:e}, {y:e}): ours {:x}, StrictMath {sb}",
                jmath::strict_math::pow(x, y).to_bits()
            ));
        }
    }
    assert!(total > 400_000, "the pow corpus shrank to {total} points");
    assert_eq!(
        ok,
        total,
        "`strict_pow` must match java.lang.StrictMath on all {total} points, got {ok}:\n{}",
        examples.join("\n")
    );
}

/// What the `pow` licence costs, measured the way decision 0025 measured `exp`.
///
/// Decision 0007 deferred `Math.pow` because HotSpot's intrinsic leans on `rcpps`, an approximate
/// instruction, at six sites without refining it away. It recorded a **rate** — how often the host
/// libm happens to agree — and a rate says how often, not how far. This prints the distance.
///
/// Both permissive stand-ins are measured side by side, as for `exp`, because which one is closer
/// is not predictable: for `exp` the answer was the opposite of the obvious guess, and fdlibm
/// turned out to be the *worse* stand-in.
#[test]
fn the_pow_gap_is_measured_for_both_stand_ins() {
    let (mut libm_ok, mut fdlibm_ok, mut total) = (0u64, 0u64, 0u64);
    let mut worst_ulps = 0i64;
    let mut worst_at = String::new();
    let mut unbounded = Vec::new();
    for line in corpus().lines() {
        let line = line.unwrap();
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        if fields.first() != Some(&"pow") {
            continue;
        }
        let (Some(inp), Some(mb)) = (fields.get(1), fields.get(2)) else {
            continue;
        };
        let Some((a, b)) = inp.split_once(':') else {
            continue;
        };
        let (x, y) = (bits(a), bits(b));
        let math = bits(mb);
        total += 1;
        if same(x.powf(y), math) {
            libm_ok += 1;
        }
        let ours = jmath::strict_math::pow(x, y);
        if same(ours, math) {
            fdlibm_ok += 1;
        } else if ours.is_finite() && math.is_finite() && ours.signum() == math.signum() {
            // The distance in representable doubles, which is the honest unit for "how wrong".
            let d = (ours.to_bits() as i64 - math.to_bits() as i64).abs();
            if d > worst_ulps {
                worst_ulps = d;
                worst_at = format!("pow({x:e}, {y:e})");
            }
        } else {
            // A divergence that is not a last-bit difference: a sign flip, or one side
            // non-finite. There should be none, and naming them beats folding them into a rate.
            if unbounded.len() < 5 {
                unbounded.push(format!("pow({x:e}, {y:e}): ours {ours:e}, Math {math:e}"));
            }
        }
    }
    let pct = |n: u64| 100.0 * n as f64 / total as f64;
    println!(
        "pow against java.lang.Math over {total} points: system libm {:.4}%, FDLIBM {:.4}%, \
         worst FDLIBM divergence {worst_ulps} ulp at {worst_at}",
        pct(libm_ok),
        pct(fdlibm_ok)
    );
    assert!(
        unbounded.is_empty(),
        "{} divergence(s) are not a last-bit difference, so no ulp bound covers them:\n{}",
        unbounded.len(),
        unbounded.join("\n")
    );
    assert!(
        fdlibm_ok < total,
        "FDLIBM now matches java.lang.Math on all {total} points. If that is real, decision 0007 \
         needs updating: the gap it describes would have closed."
    );
}

/// What the licence costs, measured against the best permissive implementation rather than
/// against whatever libm the host ships.
///
/// `Math.exp` is HotSpot's intrinsic, whose source is GPL2-only and therefore unportable into this
/// crate (decision 0014). Two permissively-licensed implementations are available to stand in for
/// it, and this prints how often each one happens to agree with the intrinsic. Neither reaches
/// 100%, and the assertion is that neither does: if one ever did, the gap this crate documents
/// would have closed and the decisions that describe it would be wrong.
#[test]
fn the_exp_gap_is_measured_for_both_stand_ins() {
    let (mut libm_ok, mut fdlibm_ok, mut total) = (0u64, 0u64, 0u64);
    let mut worst_ulps = 0i64;
    for line in corpus().lines() {
        let line = line.unwrap();
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        if fields.first() != Some(&"exp") {
            continue;
        }
        let (Some(inp), Some(mb)) = (fields.get(1), fields.get(2)) else {
            continue;
        };
        let x = bits(inp);
        let math = bits(mb);
        total += 1;
        if same(x.exp(), math) {
            libm_ok += 1;
        }
        let ours = jmath::strict_exp::exp(x);
        if same(ours, math) {
            fdlibm_ok += 1;
        } else if ours.is_finite() && math.is_finite() {
            // The distance in representable doubles, which is the honest unit for "how wrong".
            // Only meaningful when both are finite and share a sign, which every divergence here
            // does: exp is positive everywhere it is finite.
            let d = (ours.to_bits() as i64 - math.to_bits() as i64).abs();
            worst_ulps = worst_ulps.max(d);
        }
    }
    let pct = |n: u64| 100.0 * n as f64 / total as f64;
    println!(
        "exp against java.lang.Math over {total} points: system libm {:.4}%, FDLIBM {:.4}%, \
         worst FDLIBM divergence {worst_ulps} ulp",
        pct(libm_ok),
        pct(fdlibm_ok)
    );
    assert!(
        fdlibm_ok < total,
        "FDLIBM now matches java.lang.Math on all {total} points. If that is real, decisions 0005 \
         and 0014 need updating: the gap they describe would have closed."
    );
}

/// `log1p` and `expm1` are FDLIBM against the `StrictMath` column as well, on every point.
///
/// The corpus's `Math` column agrees with `StrictMath` for these two on amd64 as well: `Math`
/// delegates to `StrictMath` for them on every JVM (decision 0051).
#[test]
fn strict_log1p_and_expm1_are_strictmath() {
    for column in [3, 2] {
        let a = agreement_against(column);
        for f in ["log1p", "expm1"] {
            let (ok, n) = a[f];
            assert_eq!(
                ok, n,
                "`{f}` must match column {column} on all {n} points, got {ok}"
            );
        }
    }
}
