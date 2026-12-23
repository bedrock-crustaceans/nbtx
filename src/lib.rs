//! Named Binary Tag (NBT), the binary format of Minecraft: Java Edition and Bedrock Edition.
//!
//! - Every binary encoding, covering Java big-endian, Bedrock little-endian and both
//!   network formats.
//! - A dynamic [`Value`] tree that keeps every tag, encoding back to the same document it
//!   was decoded from.
//! - SNBT, the text format used in commands.
//! - Optional support for mapping `#[derive(Facet)]` or serde types to and from NBT.
//! - Decode limits on by default, returning an error on untrusted input instead of
//!   exhausting memory or stack.
//!
//! # Features
//!
//! | Feature | Default | Adds |
//! | --- | --- | --- |
//! | `snbt` | yes | `nbt::snbt`, and `Display` and `FromStr` for [`Value`], [`Compound`] and [`List`] |
//! | `java` | yes | `big-endian` and `network-big-endian` |
//! | `bedrock` | yes | `little-endian` and `network-little-endian` |
//! | `big-endian` | via `java` | `Encoding::BigEndian`, with modified UTF-8 strings |
//! | `little-endian` | via `bedrock` | `Encoding::LittleEndian` |
//! | `network-little-endian` | via `bedrock` | `Encoding::NetworkLittleEndian` |
//! | `network-big-endian` | via `java` | `Encoding::NetworkBigEndian` |
//! | `facet` | no | `nbt::facet` (experimental): the same functions for any `#[derive(Facet)]` type, plus `to_value` and `from_value` |
//! | `serde` | no | `nbt::serde`: the same functions for any `Serialize` or `Deserialize` type, borrowing from the input |
//! | `sip-hash` | no | Uses `SipHash` instead of foldhash for compound keys, for untrusted input with crafted keys |
//!
//! Without any features, the crate only depends on `bstr`, `indexmap`, `smallvec` and
//! `foldhash`. Each encoding is only compiled with its feature, and `Encoding` only has the
//! variants that are enabled. With no encoding enabled at all, the binary functions are
//! left out, along with `Encoding` and the binary parts of `nbt::facet` and `nbt::serde`,
//! while [`Value`], SNBT and the value conversions remain.
//!
//! # Dynamic values
//!
//! [`Value`] holds any NBT document without needing a schema. [`Compound`] maps [`Key`]s
//! to values in insertion order, and [`List`] holds elements that all have the same tag.
//!
//! ```
//! # #[cfg(feature = "big-endian")]
//! # {
//! use nbt::{Encoding, List, Value, compound};
//!
//! let mut item = compound! {
//!     "id" => "minecraft:diamond_sword",
//!     "Count" => 1i8,
//!     "tag" => compound! { "Damage" => 0i16 },
//! };
//! item.insert("Slots", List::from(vec![1i32, 2, 3]));
//!
//! let bytes = nbt::to_vec(&item, Encoding::BigEndian)?;
//! let value: Value = nbt::from_slice(&bytes, Encoding::BigEndian)?;
//! assert_eq!(value.get("Count").and_then(Value::as_byte), Some(1));
//! assert_eq!(value.get("id").and_then(Value::as_str), Some("minecraft:diamond_sword"));
//! # }
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! The functions at the crate root read and write a [`Value`], [`Compound`] or [`List`]
//! root, optionally wrapped in [`Named`] or `Option`, with `None` standing for the lone
//! `TAG_End` root that Bedrock sends for a missing document. [`from_slice`] fails if any
//! data remains after the document, while [`from_reader`] reads a single document from
//! any [`std::io::Read`], leaving the rest unread for the next call.
//!
//! # Sequences and arrays
//!
//! The same rule applies to `Value::from`, `List::from`, `PartialEq` on `Value`,
//! `nbt::facet` and `nbt::serde`:
//!
//! | Rust | NBT tag |
//! | --- | --- |
//! | `Vec<T>`, `&[T]`, `[T; N]` | `List` of `T`'s tag, including `Vec<i8>`, `Vec<i32>` and `Vec<i64>` |
//! | `Vec<u8>`, `&[u8]`, `[u8; N]`, `serde` bytes | `ByteArray`, the one exception |
//! | [`ByteArray`], [`IntArray`], [`LongArray`] | `ByteArray`, `IntArray`, `LongArray` |
//!
//! NBT's `Byte` is signed, so `Value::Byte`, `List::Byte` and `Vec<i8>` hold `i8`. Byte
//! arrays usually hold raw data and use `u8`. A `Value` is only equal to a `Vec` or slice if
//! it is a `List` with that element tag, and to an array wrapper if it is that kind of array.
//!
//! ```
//! use nbt::{IntArray, List, Value};
//!
//! assert_eq!(Value::from(vec![1i32, 2]), Value::List(List::Int(vec![1, 2])));
//! assert_eq!(Value::from(IntArray(vec![1, 2])), Value::IntArray(vec![1, 2]));
//! assert_eq!(Value::from(vec![1u8, 2]), Value::ByteArray(vec![1, 2]));
//! assert_eq!(Value::from(vec![1i32, 2]), vec![1i32, 2]);
//! assert_ne!(Value::from(IntArray(vec![1, 2])), vec![1i32, 2]);
//! ```
//!
//! # Encodings
//!
//! NBT data does not identify its own encoding, so the right [`Encoding`] must be chosen:
//!
//! | `Encoding` | Used by |
//! | --- | --- |
//! | `BigEndian` | Java Edition files (strings in modified UTF-8) |
//! | `LittleEndian` | Bedrock files such as `level.dat` (after its header) and world databases |
//! | `NetworkLittleEndian` | Bedrock network protocol: ints, longs and list and array lengths are zigzag varints, string lengths unsigned varints |
//! | `NetworkBigEndian` | Java Edition network protocol (1.20.2+): `BigEndian` with an unnamed root |
//!
//! These functions work on the bare NBT document, which files often wrap:
//!
//! - Java Edition `level.dat`, `playerdata/*.dat` and most other `.dat` files are
//!   gzip-compressed, and must be decompressed first, for example by passing a
//!   `flate2::read::GzDecoder` to [`from_reader`].
//! - Bedrock `level.dat` starts with an 8-byte header holding the storage version and the
//!   length of the NBT that follows, both as little-endian `u32`s. The header must be
//!   skipped before decoding and written again with the new length when saving, as shown
//!   in the `level_dat` example.
//!
//! Every binary document also has a root name, which the plain functions write as empty and
//! discard when reading. Wrapping the root in [`Named`] keeps it, such as the `Schematic`
//! root name of a classic `.schematic` file.
//!
//! # Repeated keys
//!
//! A compound with a repeated key fails with [`ErrorKind::DuplicateKey`], in both binary
//! and SNBT and whatever it is decoded into. The only exception is a value that typed
//! decoding skips, such as that of an unknown field.
//! [`DecodeOptions::with_allow_duplicate_keys`] keeps the last value instead, as Minecraft
//! does.
//!
//! # Limits
//!
//! Decoding never panics on malformed input, and [`DecodeOptions`] limits how much work a
//! malicious document can cause:
//!
//! | Limit | Default | Limits |
//! | --- | --- | --- |
//! | `max_bytes` | 64 MiB | the input read |
//! | `max_memory` | 128 MiB | the estimated memory of the decoded value |
//! | `max_depth` | 512 | the nesting of containers |
//!
//! The memory estimate leaves out the hash tables of compounds with more than 16 entries. A
//! document made up of those can take up to about three times `max_memory`. With
//! `nbt::serde`, elements and map values are counted by their size, but not what they
//! allocate themselves without reading it from the input, such as the inside of a `Box`.
//! Values inside `flatten`, `untagged` and internally tagged types are counted by their size
//! in the input, since serde builds them itself, and serde can reserve up to 1 MiB ahead
//! for each list that is still open.
//!
//! ```
//! # #[cfg(feature = "little-endian")]
//! # {
//! use nbt::{DecodeOptions, Encoding, ErrorKind, Value};
//!
//! let bytes = nbt::to_vec(&Value::ByteArray(vec![0; 4096]), Encoding::LittleEndian)?;
//! let options = DecodeOptions::new().with_max_bytes(1024);
//! let err = nbt::from_slice_with::<Value>(&bytes, Encoding::LittleEndian, &options).unwrap_err();
//! assert!(matches!(err.kind(), ErrorKind::MaxBytesExceeded { max: 1024, .. }));
//! # }
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! Encoding also has a depth limit of 512 by default, set through [`EncodeOptions`].
//!
//! Decoding and encoding, in binary, SNBT and through `nbt::facet`, work at any depth
//! without recursion, as does cloning a [`Value`]. Dropping, comparing, hashing and `Debug`
//! formatting do recurse, staying within a 1 MiB stack at the default limit, and values
//! decoded with a higher limit should be dropped with [`Value::drop_iterative`] (see
//! [Deep values](Value#deep-values)). Since serde itself recurses, the `nbt::serde`
//! functions use a lower default limit of 128.

#![forbid(unsafe_code)]
#![warn(clippy::pedantic)]
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_possible_truncation,
    clippy::must_use_candidate
)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(not(binary), allow(rustdoc::broken_intra_doc_links))]

#[cfg(feature = "facet")]
extern crate self as nbt;

#[cfg(all(
    doctest,
    feature = "snbt",
    feature = "facet",
    feature = "serde",
    feature = "big-endian",
    feature = "little-endian"
))]
#[doc = include_str!("../MIGRATING.md")]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

mod array;
#[cfg(binary)]
mod binary;
mod clone;
pub mod compound;
mod document;
mod error;
#[cfg(feature = "facet")]
#[cfg_attr(docsrs, doc(cfg(feature = "facet")))]
pub mod facet;
mod key;
pub mod list;
mod named;
mod options;
#[cfg(feature = "serde")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
pub mod serde;
#[cfg(feature = "snbt")]
#[cfg_attr(docsrs, doc(cfg(feature = "snbt")))]
pub mod snbt;
mod split;
mod tag;
mod value;

pub use bstr::{BStr, BString};

pub use crate::array::{ByteArray, IntArray, LongArray};
#[cfg(binary)]
pub use crate::binary::{
    Encoding, append_to_vec, append_to_vec_with, from_reader, from_reader_with, from_slice,
    from_slice_with, take_from_slice, take_from_slice_with, to_vec, to_vec_with, to_writer,
    to_writer_with,
};
pub use crate::compound::Compound;
pub use crate::document::{Document, Node};
pub use crate::error::{Error, ErrorKind, Result};
pub use crate::key::Key;
pub use crate::list::List;
pub use crate::named::Named;
pub use crate::options::{DecodeOptions, EncodeOptions};
pub use crate::tag::Tag;
pub use crate::value::Value;
