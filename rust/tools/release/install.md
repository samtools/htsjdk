
## Use

htsjdk-rs is a set of Rust crates, not a program. Depend on the crates you need at this tag:

```toml
[dependencies]
htsjdk-bam = { git = "https://github.com/IPNP-BIPN/htsjdk-rs", tag = "@TAG@" }
htsjdk-vcf = { git = "https://github.com/IPNP-BIPN/htsjdk-rs", tag = "@TAG@" }
```

Build with Rust 1.98.0 (`rust-toolchain.toml`); 1.99 and 1.100 miscompile release builds. The
source archive attached here is `git archive` of the tag; its `.sha256` is beside it.
