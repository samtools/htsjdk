#!/usr/bin/env python3
"""Every host transcendental in `crates/` is classified, line by line.

`exp`, `ln`, `log10`, `powf`, `powi` and the rest are the platform libm, not the JVM's. A Java
`Math.*` is fdlibm on every target here (`jmath::math`, decision 0052), a `StrictMath.*` is
`jmath::strict_math` and a commons-math `FastMath.*` is `jmath::fast_math`. A host call that
stays is recorded in `arithmetic.json` with a reason that starts with its class:

* `exact:` the result is exact in every libm, such as a power of two;
* `parse:` it stands for `Double.parseDouble`'s scaling, not for `Math`;
* `not-java:` the reference is not the JVM;
* `unported:` a Java `Math` function jmath has no port of (the trigonometric ones);
* `test:` a test's own tolerance or input, never an expected value compared bit for bit.

An unrecorded line fails, so does a recorded line whose reason has no class, and so does a
recorded line that is gone. Comment lines are not calls and are not counted; `sqrt` is correctly
rounded by IEEE 754 and is not counted. The same rule, by the same name, runs in gatk-rs and
picard-rs.

Usage:
    arithmetic.py              check the tree (exit 1 on any violation)
    arithmetic.py --record     rewrite the record from the tree, keeping every reason already
                               written; a new line gets an empty reason, which fails the check
    arithmetic.py --self-test  plant an unrecorded call and check it is caught, both ways
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
RECORD = pathlib.Path(__file__).resolve().parent / "arithmetic.json"
CLASSES = ("exact:", "parse:", "not-java:", "unported:", "test:")
TRANSCENDENTAL = re.compile(
    r"\.(exp|exp2|exp_m1|ln|ln_1p|log|log2|log10|powf|powi|cbrt|sin|cos|tan|asin|acos|atan|atan2"
    r"|sinh|cosh|tanh|asinh|acosh|atanh|hypot)\("
    # The path form, `f64::ln(x)` or `.map(f64::exp)`, is the same call.
    r"|\bf(32|64)::(exp|exp2|exp_m1|ln|ln_1p|log|log2|log10|powf|powi|cbrt|sin|cos|tan|asin|acos"
    r"|atan|atan2|sinh|cosh|tanh|asinh|acosh|atanh|hypot)\b"
)


def sites(root: pathlib.Path) -> dict[str, list[str]]:
    """Every non-comment line calling a host transcendental, stripped, by file."""
    found = {}
    for path in sorted((root / "crates").rglob("*.rs")):
        if "target" in path.parts:
            continue
        lines = [
            line.strip()
            for line in path.read_text(encoding="utf-8", errors="replace").splitlines()
            if TRANSCENDENTAL.search(line) and not line.strip().startswith("//")
        ]
        if lines:
            found[str(path.relative_to(root))] = lines
    return found


def check(root: pathlib.Path, record: dict) -> list[str]:
    recorded = record.get("sites", {})
    found = sites(root)
    violations = []
    for path, lines in sorted(found.items()):
        for line in sorted(set(lines)):
            if not recorded.get(path, {}).get(line, "").startswith(CLASSES):
                violations.append(
                    f"{path}: {line}\n    -> a host transcendental with no classified reason: use "
                    f"jmath, or record it with --record and a reason starting {CLASSES}"
                )
    for path, entries in sorted(recorded.items()):
        for line in sorted(entries):
            if line not in found.get(path, []):
                violations.append(f"{path}: {line}\n    -> recorded but gone; rerun --record")
    return violations


def self_test() -> int:
    failures = []
    if check(ROOT, json.loads(RECORD.read_text())):
        failures.append("the tree is not clean")
    with tempfile.TemporaryDirectory(prefix="arithmetic-self-test-") as tmp:
        root = pathlib.Path(tmp)
        planted = root / "crates" / "planted" / "src" / "lib.rs"
        planted.parent.mkdir(parents=True)
        planted.write_text("// x.exp() in a comment is not a call\npub fn f(x: f64) -> f64 { x.exp() }\n")
        line = "pub fn f(x: f64) -> f64 { x.exp() }"
        if not check(root, {"sites": {}}):
            failures.append("an unrecorded host call was not caught")
        if not check(root, {"sites": {"crates/planted/src/lib.rs": {line: ""}}}):
            failures.append("a recorded line with no reason was not caught")
        if check(root, {"sites": {"crates/planted/src/lib.rs": {line: "test: planted"}}}):
            failures.append("a classified line was refused, or the comment was counted")
        planted.write_text("pub fn g(x: &[f64]) -> Vec<f64> { x.iter().copied().map(f64::ln).collect() }\n")
        if not check(root, {"sites": {}}):
            failures.append("the path form f64::ln was not caught")
        planted.write_text("pub fn f(x: f64) -> f64 { x }\n")
        if not check(root, {"sites": {"crates/planted/src/lib.rs": {line: "test: planted"}}}):
            failures.append("a recorded line that is gone was not caught")
    for failure in failures:
        print(failure)
    print(f"self-test: 5 plants, {len(failures)} problem(s)")
    return 1 if failures else 0


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--record", action="store_true")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args(argv)
    if args.self_test:
        return self_test()
    if args.record:
        old = json.loads(RECORD.read_text()) if RECORD.exists() else {}
        kept = old.get("sites", {})
        found = {
            path: {line: kept.get(path, {}).get(line, "") for line in sorted(set(lines))}
            for path, lines in sites(ROOT).items()
        }
        RECORD.write_text(
            json.dumps({"$comment": old.get("$comment", ""), "sites": found}, indent=1, sort_keys=True)
            + "\n"
        )
        blank = sum(1 for entries in found.values() for reason in entries.values() if not reason)
        print(f"recorded {sum(map(len, found.values()))} line(s), {blank} without a reason")
        return 0
    violations = check(ROOT, json.loads(RECORD.read_text()))
    for violation in violations:
        print(violation)
    if violations:
        print(f"\n{len(violations)} unclassified host transcendental(s).")
        return 1
    print("every host transcendental is classified")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
