# Codec benchmarks

This suite addresses [#3](https://github.com/bedrock-crustaceans/nbtx/issues/3):
measure nbtx encoding and decoding, and compare equivalent operations with other
NBT libraries. It runs on the repository's **stable** Rust toolchain.

## Run

From the repository root:

```sh
# Optimized measurements, with the default Cargo features.
cargo bench --bench codecs

# Compile and exercise every case, without collecting timing samples.
cargo bench --bench codecs -- --test

# Measure just the big-endian decoders (Criterion accepts a regex filter).
cargo bench --bench codecs -- 'decode/be/'

# Save a named baseline, then compare after making a change.
cargo bench --bench codecs -- --save-baseline before
# ... make the change ...
cargo bench --bench codecs -- --baseline before

# Measure nbtx without insertion-order preservation.
cargo bench --bench codecs --no-default-features --features nbt
```

Criterion prints time per document and byte throughput. Results are stored under
`target/criterion/`, which is ignored by Git. The defaults are 30 samples, a
one-second warm-up, and a three-second measurement per case (42 cases total).
Criterion can extend the measurement time for slow cases. Use its CLI flags to
change these settings.

The `codecs` target requires `nbt`; Cargo skips it when that feature is disabled.
All benchmark dependencies are development-only.

## Workloads

[`support/mod.rs`](support/mod.rs) creates three deterministic synthetic compound
roots, with **1**, **64**, and **1,024** records (`small`, `medium`, and `large`).
Every record contains scalar fields, ASCII strings, a double list, and a nested
compound. Each document also has byte, int, and long arrays whose lengths scale
with the record count. The fixtures use all twelve payload tag types, finite
floating-point values, and an empty root name.

There are no downloads, random seeds, compressed inputs, filesystem reads, or
fixture generation inside the timed loops. These are synthetic workloads, **not
claims about representative Minecraft worlds**. Add real-world, redistributable
fixtures before drawing conclusions about a particular application.

## What is compared

| Wire format | nbtx | fastnbt | na_nbt | quartz_nbt |
| --- | --- | --- | --- | --- |
| Big-endian, uncompressed | encode + decode | encode + decode | encode + decode | encode + decode |
| Little-endian, uncompressed | encode + decode | — | encode + decode | — |
| Varint little-endian | encode + decode | — | — | — |

The stable comparison dependencies are `fastnbt` 2.6, `na_nbt` 0.3, and
`quartz_nbt` 0.2; inspect `Cargo.lock` or `cargo tree` for the exact resolved
versions. `simdnbt` 0.11 requires nightly's `portable_simd`, so it is
intentionally isolated in [the comparison benchmark](compare.README.md) rather
than this stable-toolchain suite. No `RUSTC_BOOTSTRAP` or nightly override is
needed for `codecs`.

All decoders receive the **same bytes** for a given fixture and materialize a
full, owned, dynamically typed tree: `nbtx::Value`, `fastnbt::Value`,
`na_nbt::Value`, or `quartz_nbt::NbtCompound`. This does not compare an owned
tree with a borrowed/lazy parser or with schema-specific deserialization. Encoding
starts with each library's prebuilt tree and allocates a **fresh `Vec<u8>`** on
each iteration. Inputs and outputs are black-boxed; allocation and output drop
costs are included for both encode and decode. No compression or reusable output
buffer is measured.

Setup validates every nbtx variant's round-trip and each competitor's output
through nbtx before timing. Compound key order can differ, so validation compares
trees and encoded sizes rather than requiring byte-identical output. The same
interoperability checks also run in the normal test suite:

```sh
cargo test --test benchmark_fixtures
```

The libraries still differ in their internal representations, map ordering,
validation, and resource-limit policies. nbtx uses its default decode limits;
this suite does not disable safety checks to improve a score. Throughput uses the
encoded size for that specific wire variant; comparing bytes/second between
variants can be misleading because varints change the document size.

## Reproducibility and reporting

For a useful comparison, run on an idle machine with the same power settings,
compiler flags, Cargo features, and resolved dependencies. Keep the generated
lockfile for repeated local runs (this library does not track `Cargo.lock`).
Record at least:

```sh
rustc -Vv
cargo -V
git rev-parse HEAD
cargo tree --depth 1
```

Also record CPU/OS, the benchmark command, and any `RUSTFLAGS` or `CARGO_*`
configuration. If testing `RUSTFLAGS="-C target-cpu=native"`, apply it to every
library and use a separate baseline. Do not compare a debug build to a bench
build, mix machines, or publish a single quick smoke run as a performance claim.
Regular CI compiles/lints the target and tests fixture compatibility; it does
not gate changes on noisy shared-runner timing thresholds.

## Latest Result

Measured with [the `compare` benchmark](compare.README.md) on `complex_player.dat`:
- **Machine**: Intel Pentium G3260 @ 3.30 GHz
- **Toolchain**: Rust nightly 1.103.0-nightly
- 100 samples, 5-second measurement per benchmark.

### Decode

| Library | Throughput |
| --- | --- |
| na_nbt::borrow | 2.568 GiB/s |
| simdnbt::borrow | 1.663 GiB/s |
| na_nbt::owned | 596.66 MiB/s |
| simdnbt::owned | 171.10 MiB/s |
| **nbtx** | **59.91 MiB/s** |
| fastnbt | 56.89 MiB/s |
| quartz_nbt | 49.99 MiB/s |

### Encode

| Library | Throughput |
| --- | --- |
| na_nbt::borrow | 30.817 GiB/s |
| na_nbt::owned | 2.017 GiB/s |
| simdnbt::owned | 1.244 GiB/s |
| simdnbt::borrow | 956.06 MiB/s |
| **nbtx** | **883.23 MiB/s** |
| quartz_nbt | 436.45 MiB/s |
| fastnbt | 156.69 MiB/s |
