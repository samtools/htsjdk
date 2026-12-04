# 0052: `jmath::math` is fdlibm on every target

Status: accepted, 2026-11-30, by the project owner's decision.
Supersedes: [0006](0006-correct-rounding-is-the-target-for-log-and-log10.md) and [0045](0045-a-correctly-rounded-log-may-be-computed-any-way-that-is-certain.md) (`crates/jmath/src/log.rs` is deleted).

## Context

`java.lang.Math` is not one function. On aarch64 Java 17, HotSpot's `Math.log`, `log10`, `exp`,
`pow`, `log1p` and `expm1` equal `StrictMath`'s (fdlibm) bit for bit: 0 of 1,000,000 random
inputs per function differ, and none of the corpus's points (44,996 per function, 404,964 for
`pow`), measured on 17.0.21.1. On x86-64 four of them are intrinsics that are not fdlibm (`log` and
`log10` correctly rounded, `exp` and `pow` the `dexp`/`dpow` stubs), so GATK and Picard themselves
print different last digits depending on the machine. The corpus shows it: amd64 and arm64 `Math`
differ on 186 `log`, 1,084 `log10`, 610 `exp` and 5,946 `pow` points.

## Decision

`jmath::math::{log, log10, exp, pow, log1p, expm1}` are the FDLIBM 5.3 ports (`strict_log`,
`strict_log10`, new here from `e_log10.c`, `strict_exp`, `strict_pow`, `strict_log1p`,
`strict_expm1`), with no `cfg`, so the port's output is the same on every machine and equals arm64
Java's. It may differ from x86-64 Java's in the last digits. The correctly rounded `log` and
`log10` of decision 0006 are removed: nothing reaches them now.

`math::exp` and `math::pow` exist again. Decision 0014's licence objection was to transcribing the
x86 intrinsic; fdlibm's notice permits the port (decision 0025).

## Consequences

- The amd64 corpus (`jmath.csv.gz`) stays as frozen; `math` is asserted against its `StrictMath`
  column and against `jmath.aarch64.csv.gz` (every point where arm64 and amd64 `Math` differ), and
  its `Math` column is measured, not asserted.
- `tests/fdlibm_everywhere.rs` refuses architecture-dependent code in the crate and pins a digest
  of 1.4M outputs to the one arm64 Java prints, so x86-64 CI checks the two targets agree.
- Goldens downstream that were frozen from x86-64 Java can now differ where a value is printed to
  the last digit; those suites compare against an arm64 Java reference instead, kept beside the
  x86 golden, which is not rewritten.
