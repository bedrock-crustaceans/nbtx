# Comparison

This is an optional comparison benchmark modeled after the tables in
[`simdnbt`'s README](https://github.com/azalea-rs/simdnbt#benchmarks). It uses
that project's `complex_player.dat` fixture (gzip-compressed on disk, 2,507
bytes in the upstream repository; decompressed before timing).

The benchmark reports **MiB/s or GiB/s throughput** for the same uncompressed
big-endian NBT input:

- `nbtx` — owned `nbtx::Value`
- `fastnbt` — owned `fastnbt::Value`
- `na_nbt::owned` — owned `na_nbt::Value`
- `na_nbt::borrow` — zero-copy borrowed `na_nbt::BorrowedDocument`
- `quartz_nbt` — owned `NbtCompound`
- `simdnbt::owned` — owned parser
- `simdnbt::borrow` — borrowed tape parser, retaining a reference to the input

Run it with nightly because `simdnbt` uses `portable_simd`:

```sh
rustup toolchain install nightly
rustup run nightly cargo bench --manifest-path benches/compare/Cargo.toml
```

The repository's `rust-toolchain.toml` remains stable; the explicit `rustup run
nightly` applies only to this optional standalone benchmark crate. To focus on one
table:

```sh
rustup run nightly cargo bench --manifest-path benches/compare/Cargo.toml -- 'decode/'
rustup run nightly cargo bench --manifest-path benches/compare/Cargo.toml -- 'encode/'
```

Criterion's output includes the throughput table directly. Record the exact
machine, toolchain, commit, dependency lockfile, and flags when publishing
numbers. This is not a universal ranking: `simdnbt::borrow` deliberately keeps
references into the input and uses a tape representation, while nbtx's measured
path materializes an owned `Value` that preserves all tags, raw string bytes,
compound ordering, and default decode limits.
