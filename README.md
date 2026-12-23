<br />
<div align="center">

# nbt

Named Binary Tag (NBT) for Minecraft, written in Rust.

[![rust][rust_badge_url]][rust_url]
[![crates.io][crates_badge_url]][crates_url]
[![docs.rs][docs_badge_url]][docs_url]
[![license][license_badge_url]][license_url]

</div>

<!-- BADGES -->
[rust_badge_url]: https://img.shields.io/badge/rust-2024-%23D34516?style=flat-square&logo=rust&logoColor=%23D34516&labelColor=white
[rust_url]: https://rust-lang.org/

[crates_badge_url]: https://img.shields.io/crates/v/nbt?style=flat-square
[crates_url]: https://crates.io/crates/nbt

[docs_badge_url]: https://img.shields.io/docsrs/nbt?style=flat-square
[docs_url]: https://docs.rs/nbt

[license_badge_url]: https://img.shields.io/github/license/bedrock-crustaceans/nbt?style=flat-square
[license_url]: https://github.com/bedrock-crustaceans/nbt/blob/main/LICENSE
<!-- BADGES -->

Reads and writes NBT in every encoding: Java big-endian, Bedrock little-endian and both network formats. Documents decode into a dynamic `Value` tree keeping every tag, or into your own types through [facet](https://crates.io/crates/facet) or [serde](https://serde.rs). SNBT, the text format used in commands, is supported too. Decoding has limits on by default, returning an error on untrusted input instead of exhausting memory or stack.

This crate was previously published as `nbtx`. See [MIGRATING.md](https://github.com/bedrock-crustaceans/nbt/blob/main/MIGRATING.md) for what changed.

### Installation

```toml
[dependencies]
nbt = { version = "0.1", features = ["facet"] }
facet = "=0.50.0-rc.7"
```

For a Bedrock server that only needs the little-endian encodings:

```toml
nbt = { version = "0.1", default-features = false, features = ["bedrock", "serde"] }
```

| Feature | Default | Adds |
| --- | --- | --- |
| `snbt` | yes | `nbt::snbt`, and `Display`/`FromStr` for `Value`, `Compound` and `List` |
| `java` | yes | `big-endian` and `network-big-endian` |
| `bedrock` | yes | `little-endian` and `network-little-endian` |
| `big-endian` | via `java` | `Encoding::BigEndian`, with modified UTF-8 strings |
| `little-endian` | via `bedrock` | `Encoding::LittleEndian` |
| `network-little-endian` | via `bedrock` | `Encoding::NetworkLittleEndian` |
| `network-big-endian` | via `java` | `Encoding::NetworkBigEndian` |
| `facet` | no | `nbt::facet`, for `#[derive(Facet)]` types (experimental, see below) |
| `serde` | no | `nbt::serde`, for `Serialize`/`Deserialize` types, borrowing from the input |
| `sip-hash` | no | Uses SipHash instead of foldhash for compound keys, for untrusted input with crafted keys |

The `facet` feature is experimental and pinned to an exact facet pre-release, so facet updates can ship in patch versions of `nbt`. Decoding is about three times slower than with `serde`. Requires `facet` as a direct dependency, with the same version `nbt` uses.

### Usage

Dynamic values, using a `Compound` that keeps keys in insertion order:

```rust
use nbt::{Encoding, Value, compound};

let item = compound! {
    "id" => "minecraft:diamond_sword",
    "Count" => 1i8,
    "tag" => compound! { "Damage" => 0i16 },
};

let bytes = nbt::to_vec(&item, Encoding::LittleEndian)?;
let value: Value = nbt::from_slice(&bytes, Encoding::LittleEndian)?;
assert_eq!(value.get("Count").and_then(Value::as_byte), Some(1));
# Ok::<(), nbt::Error>(())
```

Typed structs with facet. `nbt::serde` has the same functions:

```rust
use facet::Facet;
use nbt::Encoding;

#[derive(Facet, Debug, PartialEq)]
struct Player {
    name: String,
    level: i32,
    inventory: Vec<Item>,
}

#[derive(Facet, Debug, PartialEq)]
struct Item {
    id: String,
    count: i8,
}

let player = Player {
    name: "Steve".into(),
    level: 42,
    inventory: vec![Item { id: "minecraft:apple".into(), count: 3 }],
};

let bytes = nbt::facet::to_vec(&player, Encoding::BigEndian)?;
let back: Player = nbt::facet::from_slice(&bytes, Encoding::BigEndian)?;
assert_eq!(back, player);
# Ok::<(), nbt::Error>(())
```

Sequences and arrays:

The same rule applies to `Value::from`, `List::from`, `PartialEq` on `Value`, `nbt::facet`
and `nbt::serde`:

| Rust | NBT tag |
| --- | --- |
| `Vec<T>`, `&[T]`, `[T; N]` | `List` of `T`'s tag, including `Vec<i8>`, `Vec<i32>` and `Vec<i64>` |
| `Vec<u8>`, `&[u8]`, `[u8; N]`, `serde` bytes | `ByteArray`, the one exception |
| `ByteArray`, `IntArray`, `LongArray` | `ByteArray`, `IntArray`, `LongArray` |

NBT's `Byte` is signed, so `Value::Byte`, `List::Byte` and `Vec<i8>` hold `i8`. Byte arrays
usually hold raw data and use `u8`. A `Value` is only equal to a `Vec` or slice if it is a
`List` with that element tag, and to an array wrapper if it is that kind of array.

SNBT:

```rust
use nbt::Value;

let value: Value = nbt::snbt::from_str("{name: 'Steve', pos: [I; 1, 64, -3]}")?;
assert_eq!(value.to_string(), "{name:Steve,pos:[I;1,64,-3]}");
# Ok::<(), nbt::Error>(())
```

See the [documentation](https://docs.rs/nbt) for the type mapping, attributes, limits and file headers, and [`examples/`](https://github.com/bedrock-crustaceans/nbt/tree/main/examples) for runnable programs.

### Development

```sh
cargo test --all-features
cargo test --no-default-features
cargo clippy --all-targets --all-features -- -D warnings
```

Fuzzing requires nightly Rust and [`cargo-fuzz`](https://github.com/rust-fuzz/cargo-fuzz), and works best on Linux:

```sh
cargo +nightly fuzz run binary   # every encoding: decode, re-encode, compare
cargo +nightly fuzz run snbt     # parse, print, parse again
cargo +nightly fuzz run serde    # serde decoding with borrowed fields, against Value
```

### Benchmarks

The `benches/` crate compares `nbt` with [fastnbt](https://crates.io/crates/fastnbt), [valence_nbt](https://crates.io/crates/valence_nbt), [hematite-nbt](https://crates.io/crates/hematite-nbt), [quartz_nbt](https://crates.io/crates/quartz_nbt), [crab_nbt](https://crates.io/crates/crab_nbt) and [graphite_binary](https://crates.io/crates/graphite_binary) on the Java test files from [simdnbt](https://github.com/azalea-rs/simdnbt). It also covers typed serde decoding and the Bedrock encodings for `nbt` alone. Columns marked `*` need nightly Rust: `cargo +nightly bench --manifest-path benches/Cargo.toml --features nightly`.

```sh
cargo bench --manifest-path benches/Cargo.toml
cargo bench --manifest-path benches/Cargo.toml --bench java -- java_decode/level.dat
```

Median time in microseconds, lower is better, each crate's owned dynamic value (`simdnbt_borrow*` borrows from the input). AMD Ryzen 7 7800X3D, Windows 11, rustc 1.100.0 stable and 1.102.0-nightly (for the `*` columns), default criterion settings, run on an idle machine, so differences under about 10% are noise. Gzip inputs are decompressed once before timing.

Decode:

| file | nbt | fastnbt | valence_nbt | hematite_nbt | quartz_nbt | crab_nbt | graphite_binary | simdnbt_owned* | simdnbt_borrow* | azalea_nbt* |
|---|---|---|---|---|---|---|---|---|---|---|
| `bigtest.nbt` | 1.8 | 2.9 | 2.0 | 4.1 | 3.1 | 2.9 | 1.9 | 1.2 | **0.1** | 1.5 |
| `complex_player.dat` | 16.1 | 30.7 | 22.3 | 36.9 | 34.9 | 30.6 | 19.4 | 14.2 | **0.8** | 12.9 |
| `level.dat` | 19.6 | 37.5 | 27.8 | 46.1 | 43.6 | 36.6 | 23.6 | 17.5 | **1.0** | 16.0 |
| `hypixel.nbt` | 52.7 | 81.6 | 60.4 | 101.9 | 96.6 | 88.8 | 53.6 | 37.7 | **2.8** | 37.6 |

Encode:

| file | nbt | fastnbt | valence_nbt | hematite_nbt | quartz_nbt | crab_nbt | graphite_binary | simdnbt_owned* | azalea_nbt* |
|---|---|---|---|---|---|---|---|---|---|
| `bigtest.nbt` | **0.4** | 1.8 | 0.6 | 1.2 | 0.7 | 6.4 | 0.4 | 0.6 | 0.5 |
| `complex_player.dat` | 3.1 | 15.3 | 3.7 | 4.1 | 3.9 | 61.1 | 2.2 | **1.8** | 1.9 |
| `level.dat` | 3.7 | 18.8 | 4.6 | 5.1 | 4.8 | 72.4 | 2.6 | **2.2** | 2.5 |
| `hypixel.nbt` | 8.4 | 37.9 | 14.3 | 14.5 | 13.9 | 192.4 | 6.0 | **4.7** | 5.2 |

simdnbt_borrow is left out because its borrowed writer (simdnbt 0.11.0) writes an extra `TAG_End` after the root compound.
