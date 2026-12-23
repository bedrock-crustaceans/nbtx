//! NBT for any type implementing serde's `Serialize` or `Deserialize`.
//!
//! Requires the `serde` feature. This module and `nbt::facet` map most Rust types to the
//! same tags, so data written by one can be read by the other, with the differences listed
//! under [Type mapping](self#type-mapping).
//!
//! ```toml
//! [dependencies]
//! nbt = { version = "0.1", features = ["serde"] }
//! serde = { version = "1", features = ["derive"] }
//! ```
//!
//! The functions here mirror the ones in `nbt::facet`, covering the binary encodings, the
//! [`Value`] tree and, with the `snbt` feature, SNBT text in `nbt::serde::snbt`. They take
//! the same [`Encoding`], [`DecodeOptions`] and [`EncodeOptions`], and return the same
//! [`Error`]. [`Value`], [`Compound`](crate::Compound), [`List`](crate::List),
//! [`Named`](crate::Named), [`ByteArray`](crate::ByteArray), [`IntArray`](crate::IntArray)
//! and [`LongArray`](crate::LongArray) all implement `Serialize` and `Deserialize`, so
//! typed and dynamic data can be mixed freely.
//!
//! ```
//! # #[cfg(feature = "big-endian")]
//! # {
//! use nbt::{Encoding, IntArray};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize, Debug, PartialEq)]
//! struct Entity {
//!     #[serde(rename = "UUID")]
//!     uuid: IntArray,
//!     pos: Vec<i32>,
//!     name: Option<String>,
//! }
//!
//! let entity = Entity { uuid: IntArray(vec![1, 2, 3, 4]), pos: vec![0, 64, 0], name: None };
//! let bytes = nbt::serde::to_vec(&entity, Encoding::BigEndian)?;
//! assert_eq!(nbt::serde::from_slice::<Entity>(&bytes, Encoding::BigEndian)?, entity);
//!
//! let value = nbt::serde::to_value(&entity)?;
//! assert_eq!(value.get("UUID"), Some(&nbt::Value::IntArray(vec![1, 2, 3, 4])));
//! assert_eq!(value.get("pos").map(nbt::Value::tag), Some(nbt::Tag::List));
//! assert_eq!(value.get("name"), None);
//! # }
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! # Serializer and deserializer
//!
//! The functions are thin wrappers around [`Serializer`] and [`Deserializer`], which are
//! public for code that drives serde directly, such as a `DeserializeSeed`,
//! `serde_path_to_error`, `serde_transcode`, or reading and writing several documents on a
//! single stream. Each value passed through `&mut Serializer` or `&mut Deserializer` is a
//! whole document, including the root name.
//!
//! [`Value`] is also a deserializer, so a `deserialize_with` helper can read a [`Value`]
//! and then a typed value from it. `&Value`, `&Compound` and `&List` are
//! deserializers as well, borrowing from the tree instead of consuming it.
//!
//! ```
//! # #[cfg(feature = "network-little-endian")]
//! # {
//! use nbt::Encoding;
//! use nbt::serde::{Deserializer, Serializer};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize, Debug, PartialEq)]
//! struct Chunk {
//!     x: i32,
//!     z: i32,
//! }
//!
//! let mut ser = Serializer::new(Vec::new(), Encoding::NetworkLittleEndian);
//! for x in 0..3 {
//!     Chunk { x, z: -x }.serialize(&mut ser)?;
//! }
//! let stream = ser.into_inner();
//!
//! let mut de = Deserializer::from_slice(&stream, Encoding::NetworkLittleEndian);
//! let mut chunks = Vec::new();
//! while de.byte_offset() < stream.len() as u64 {
//!     chunks.push(Chunk::deserialize(&mut de)?);
//! }
//! assert_eq!(chunks[2], Chunk { x: 2, z: -2 });
//! # }
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! # Type mapping
//!
//! | Rust | NBT tag |
//! | --- | --- |
//! | `bool` | `Byte` 0 or 1, with any non-zero byte decoding as `true` |
//! | `i8`, `i16`, `i32`, `i64` | `Byte`, `Short`, `Int`, `Long` |
//! | `u8`, `u16`, `u32`, `u64` | the signed tag of the same width, keeping the bit pattern |
//! | `f32`, `f64` | `Float`, `Double` |
//! | `String`, `&str`, `Cow<str>` | `String` |
//! | [`ByteArray`](crate::ByteArray), [`IntArray`](crate::IntArray), [`LongArray`](crate::LongArray) | `ByteArray`, `IntArray`, `LongArray` |
//! | sequences of `u8` (`Vec<u8>`, `[u8; N]`) and `serialize_bytes`, as the one exception to the next row | `ByteArray` |
//! | other sequences, tuples and arrays, including `Vec<i8>`, `Vec<i32>` and `Vec<i64>` | `List` |
//! | structs, maps with string keys, [`Compound`](crate::Compound) | `Compound` |
//! | tuple structs | `Compound` with the keys `"0"`, `"1"`, ... in order, as in `nbt::facet` |
//! | [`Value`], [`List`](crate::List) | themselves |
//! | [`Named<T>`](crate::Named) | the root name and root of a binary document, failing with [`ErrorKind::Unsupported`] anywhere else, including [`to_value`] and SNBT |
//! | `Option<T>` | left out when `None` in a struct, tuple struct or map, failing for a `None` in a sequence or as the data of an enum variant |
//! | newtype structs, `Box<T>` | the inner value |
//! | unit structs | an empty `Compound` |
//! | unit enum variants | the variant name as a `String` |
//! | other enum variants | a `Compound` with one entry, the variant name |
//!
//! `char`, `i128`, `u128`, `()` and non-string map keys fail with
//! [`ErrorKind::Unsupported`]. Decoding is as strict as in `nbt::facet`, with a `Vec<i32>`
//! only decoding from a `List` of `Int` and each array wrapper only from its own array tag,
//! while an empty `List` of any element tag decodes into any sequence. Tuples and tuple
//! structs decode from either a `List` or a `Compound` with the keys `"0"`, `"1"`, ...,
//! letting a Minecraft `Pos` list fill a `struct Pos(f64, f64, f64)`. A missing key decodes
//! as `None` if that element is an `Option`.
//!
//! Some things cannot be expressed through serde, so this module differs from `nbt::facet`
//! in a few places:
//!
//! - An empty sequence is written as a `List` with the element tag `End`, since serde does
//!   not say what it would hold. `nbt::facet` writes the element type's tag instead, and
//!   an empty `Vec<u8>` as an empty `ByteArray`, with both decoding either form.
//! - A `bstr::BString` serializes as bytes, so it is written as a `ByteArray`, though it
//!   still decodes from a `String`. `nbt::facet` writes a `BString` as a `String`.
//! - Newtype structs are transparent, while `nbt::facet` writes any tuple struct without
//!   `#[facet(transparent)]` as a compound, including newtypes.
//! - Tuples are written as `List`s, since serde treats tuples and arrays such as `[u8; 16]`
//!   the same way. Their elements must therefore have the same tag, and a tuple like
//!   `(String, i32)` cannot be written. `nbt::facet` writes tuples as compounds, which can
//!   still be read here.
//! - A sequence of `u8` or `i8` decodes from both a `List` of `Byte` and a `ByteArray`,
//!   while `nbt::facet` only decodes a `Vec<u8>` from a `ByteArray` and a `Vec<i8>` from a
//!   `List`.
//! - An empty `ByteArray` decodes into any sequence, the same as an empty `List`, since a
//!   sequence does not say what it holds before its first element. `nbt::facet` only
//!   decodes an empty `ByteArray` into a byte sequence.
//! - The format is not human-readable to serde (`is_human_readable` returns `false`),
//!   making types with a compact form use it. A `uuid::Uuid` becomes a 16-byte
//!   `ByteArray` rather than the `IntArray` of four that Minecraft writes, and an
//!   `Ipv4Addr` becomes its bytes. Map keys are the exception, using the text form of such types.
//! - There are no `nbt::variant_as` or `nbt::lenient_width` attributes. Unit variants are
//!   written as their names, which `#[serde(rename)]` can change, and integer
//!   discriminants can be written with [`serde_repr`](https://crates.io/crates/serde_repr)
//!   at the `#[repr]` width.
//!
//! # Borrowing
//!
//! [`from_slice`] can borrow from the input, with a `&str` or `&[u8]` field, or a
//! `#[serde(borrow)] Cow<str>`, pointing directly into it when the string does not need
//! converting. Big-endian strings are in modified UTF-8, and one containing a NUL or a
//! character above `U+FFFF` has to be converted, so a `Cow` is the only borrowing type
//! that can hold it. A `&[u8]` borrows the payload of a `ByteArray`, or of a `String`
//! that does not need converting, while one that does can be read into a
//! `#[serde(borrow)] Cow<[u8]>` or a `serde_bytes::ByteBuf`. [`from_reader`] and
//! [`from_value`] never borrow.
//!
//! ```
//! # #[cfg(feature = "big-endian")]
//! # {
//! use std::borrow::Cow;
//!
//! use nbt::Encoding;
//! use serde::Deserialize;
//!
//! #[derive(Deserialize)]
//! struct Item<'a> {
//!     id: &'a str,
//!     #[serde(borrow)]
//!     name: Cow<'a, str>,
//! }
//!
//! let bytes = nbt::to_vec(
//!     &nbt::compound! { "id" => "minecraft:stone", "name" => "a\0b" },
//!     Encoding::BigEndian,
//! )?;
//! let item: Item = nbt::serde::from_slice(&bytes, Encoding::BigEndian)?;
//! assert!(bytes.as_ptr_range().contains(&item.id.as_ptr()));
//! assert!(matches!(item.name, Cow::Owned(_)));
//! # }
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! [`from_value_ref`] borrows from an existing [`Value`], with a `&str` field pointing
//! into a `String` of the tree, and a `&[u8]` into a `ByteArray` or `String`. A [`Value`]
//! stores strings as they are, so nothing needs converting, but a `String` that is not
//! valid UTF-8 still fails to decode into a `&str`, the same as into a `String`.
//!
//! ```
//! use nbt::Value;
//! use serde::Deserialize;
//!
//! #[derive(Deserialize)]
//! struct Sign<'a> {
//!     text: &'a str,
//!     color: &'a [u8],
//! }
//!
//! let value = Value::from(nbt::compound! { "text" => "hello", "color" => vec![255u8, 0, 0] });
//! let sign: Sign = nbt::serde::from_value_ref(&value)?;
//! assert_eq!(sign.text, "hello");
//! assert_eq!(sign.color, [255, 0, 0]);
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! # Repeated keys
//!
//! A compound with a repeated key fails with [`ErrorKind::DuplicateKey`], as in the rest
//! of the crate, and so does a compound containing both a field's name and its
//! `#[serde(alias)]`. Only compounds that are actually decoded are checked, so ones skipped
//! as an unknown field or through `IgnoredAny` are not.
//!
//! With [`DecodeOptions::with_allow_duplicate_keys`] set, the last value wins at the
//! position of the first. [`Value`] and [`Compound`](crate::Compound) handle this directly,
//! while any other compound, whether decoded into a struct, map, enum, tuple or tuple
//! struct, is first read into a [`Compound`](crate::Compound). Its contents then own their
//! data instead of borrowing, and errors inside it point at the start of the compound
//! instead of the entry.
//!
//! # Self-describing input
//!
//! `deserialize_any` is supported, so `#[serde(untagged)]`, `#[serde(flatten)]` and
//! visitors such as `serde_json::Value` work. They see `Byte` to `Double` as `i8` to `f64`,
//! a `String` as a string (or bytes if it is not valid UTF-8), a `ByteArray` as a sequence
//! of `u8`, an `IntArray`, `LongArray` or `List` as a sequence, and a `Compound` as a map.
//!
//! The serde data model cannot tell a `List` of `Int` apart from an `IntArray`, or hold
//! the element tag of an empty `List`. The deserializers here therefore pass [`Value`],
//! [`Compound`](crate::Compound) and [`List`](crate::List) over whole, decoded the same way
//! as with [`nbt::from_slice`](crate::from_slice), keeping their exact tags. Other
//! deserializers, and content buffered by serde, build them from what the data model can
//! hold.
//!
//! serde buffers content for `untagged`, `flatten` and internally tagged enums, losing
//! anything the data model cannot hold:
//!
//! - A `bool`, stored as a `Byte`, cannot be read back into a plain `bool` field, and
//!   neither can an unsigned integer written with its top bit set, such as a `u8` of 200
//!   stored as the `Byte` -56. Such fields need [`buffered`] or a signed type.
//! - A `ByteArray` becomes a sequence, decoding into a `Vec<u8>` or a
//!   `serde_bytes::ByteBuf` but not a borrowed `&[u8]`.
//! - When read back into a [`Value`], an `IntArray` or `LongArray` becomes a `List`, and an
//!   empty `List` or `ByteArray` becomes an empty `List` with the element tag `End`.
//! - When read back into a [`Value`], a `String` that is not valid UTF-8 becomes a
//!   `ByteArray`.
//! - A tuple struct, stored as a `Compound`, cannot be read back. A tuple, stored as a
//!   `List`, can.
//!
//! The same applies when writing or reading a [`Value`] with another format such as JSON,
//! where numbers also lose their width. A [`Value`] built from such data takes each
//! number's tag from the type it arrives as, keeping the bit pattern of unsigned numbers. A
//! non-empty sequence where every element arrives as a `u8` becomes a `ByteArray`, and any
//! other sequence becomes a `List`, widening numbers of different tags to the widest one,
//! from `Byte` up to `Long`, or to `Double` when integers and floats are mixed.
//!
//! # Depth
//!
//! serde recurses once for each level of nesting, so the functions here stop at a depth of
//! [`RECURSION_LIMIT`] (128), which fits in a 1 MiB stack. A `_with` function can set a
//! different [`max_depth`](DecodeOptions::with_max_depth), though deeply nested types then
//! need a larger stack, while leaving it unset keeps the same limit. [`Value`],
//! [`Compound`](crate::Compound) and [`List`](crate::List) are always decoded without
//! recursion.

pub mod buffered;
mod capture;
#[cfg(binary)]
mod deserializer;
mod handoff;
mod impls;
mod read;
#[cfg(binary)]
mod serializer;
#[cfg(feature = "snbt")]
#[cfg_attr(docsrs, doc(cfg(feature = "snbt")))]
pub mod snbt;
mod tree;
mod tuple;
mod value_ser;
#[cfg(binary)]
mod write;

#[cfg(binary)]
pub use crate::binary::io::{ReadInput as IoRead, SliceInput as SliceRead};
#[cfg(binary)]
pub use deserializer::Deserializer;
#[cfg(binary)]
pub use serializer::{SerializeRoot, Serializer};

use std::cell::Cell;
#[cfg(binary)]
use std::io::{Read, Write};

use ::serde::de::{self, DeserializeOwned, Visitor};
use ::serde::{Deserialize, Serialize};

use handoff::hand_off;
use tree::{Borrowed, Owned, TreeDe};

#[cfg(binary)]
use crate::Encoding;
#[cfg(binary)]
use crate::binary::dispatch;
use crate::options::{Budget, Depth};
use crate::{DecodeOptions, EncodeOptions, Error, ErrorKind, Result, Tag, Value};

pub(crate) const VALUE: &str = "$nbt::private::Value";
pub(crate) const COMPOUND: &str = "$nbt::private::Compound";
pub(crate) const LIST: &str = "$nbt::private::List";
pub(crate) const BYTE_ARRAY: &str = "$nbt::private::ByteArray";
pub(crate) const INT_ARRAY: &str = "$nbt::private::IntArray";
pub(crate) const LONG_ARRAY: &str = "$nbt::private::LongArray";
pub(crate) const STRING: &str = "$nbt::private::String";
pub(crate) const NAMED: &str = "$nbt::private::Named";

/// The default nesting limit of the functions in this module, used unless
/// [`max_depth`](DecodeOptions::with_max_depth) is set.
///
/// It is lower than the crate-wide [`DecodeOptions::DEFAULT_MAX_DEPTH`] of 512 because
/// serde recurses through the `Serialize` and `Deserialize` impls for every level of
/// nesting. At 128, decoding fits in a 1 MiB stack (the main thread's size on Windows) even
/// in unoptimized builds, while at 512 malicious input could overflow it and abort the
/// process.
///
/// Deeper data can be decoded by setting a higher limit with a `_with` function, and
/// running it on a thread with a larger stack:
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{DecodeOptions, Encoding, List, Value};
///
/// let mut deep = List::Int(vec![0]);
/// for _ in 0..200 {
///     deep = List::List(vec![deep]);
/// }
/// let bytes = nbt::to_vec(&Value::List(deep), Encoding::BigEndian)?;
/// assert!(nbt::serde::from_slice::<serde_json::Value>(&bytes, Encoding::BigEndian).is_err());
///
/// let options = DecodeOptions::new().with_max_depth(512);
/// let json = std::thread::Builder::new()
///     .stack_size(16 << 20)
///     .spawn(move || {
///         nbt::serde::from_slice_with::<serde_json::Value>(&bytes, Encoding::BigEndian, &options)
///     })
///     .unwrap()
///     .join()
///     .unwrap()?;
/// assert!(json.is_array());
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
///
/// [`Value`], [`Compound`](crate::Compound) and [`List`](crate::List) are still decoded
/// without recursion, needing no extra stack at a higher limit.
pub const RECURSION_LIMIT: usize = 128;

pub(crate) const fn decode_depth(options: &DecodeOptions) -> usize {
    options.max_depth_or(RECURSION_LIMIT)
}

pub(crate) const fn encode_depth(options: &EncodeOptions) -> usize {
    options.max_depth_or(RECURSION_LIMIT)
}

pub(crate) const LIST_OF: [&str; 13] = [
    "$nbt::private::List::End",
    "$nbt::private::List::Byte",
    "$nbt::private::List::Short",
    "$nbt::private::List::Int",
    "$nbt::private::List::Long",
    "$nbt::private::List::Float",
    "$nbt::private::List::Double",
    "$nbt::private::List::ByteArray",
    "$nbt::private::List::String",
    "$nbt::private::List::List",
    "$nbt::private::List::Compound",
    "$nbt::private::List::IntArray",
    "$nbt::private::List::LongArray",
];

pub(crate) fn list_of(name: &str) -> Option<Tag> {
    if !name.starts_with(LIST) {
        return None;
    }
    let id = LIST_OF.iter().position(|n| *n == name)?;
    Tag::try_from(id as u8).ok()
}

pub(crate) fn unsupported(type_name: &'static str, reason: &'static str) -> Error {
    Error::new(ErrorKind::Unsupported { type_name, reason })
}

pub(crate) fn no_tag(type_name: &'static str) -> Error {
    unsupported(type_name, "NBT has no tag for this scalar")
}

pub(crate) fn named_off_root() -> Error {
    unsupported(
        "Named",
        "a root name exists only at the root of a binary document",
    )
}

pub(crate) fn none_here() -> Error {
    unsupported("Option", "a `None` here has no NBT representation")
}

pub(crate) fn not_a_key(type_name: &'static str) -> Error {
    unsupported(type_name, "map keys must be strings")
}

pub(crate) fn single_entry() -> Error {
    Error::new(ErrorKind::Custom(
        "an enum variant with data must be a compound with one entry".into(),
    ))
}

pub(crate) fn invalid_utf8(e: std::str::Utf8Error) -> Error {
    Error::new(ErrorKind::InvalidUtf8(e))
}

macro_rules! deserialize_methods {
    ($callback:ident $($head:tt)*) => {
        $callback! {
            $($head)*
            deserialize_any();
            deserialize_bool();
            deserialize_i8();
            deserialize_i16();
            deserialize_i32();
            deserialize_i64();
            deserialize_i128();
            deserialize_u8();
            deserialize_u16();
            deserialize_u32();
            deserialize_u64();
            deserialize_u128();
            deserialize_f32();
            deserialize_f64();
            deserialize_char();
            deserialize_str();
            deserialize_string();
            deserialize_bytes();
            deserialize_byte_buf();
            deserialize_unit();
            deserialize_unit_struct(name: &'static str);
            deserialize_seq();
            deserialize_tuple(len: usize);
            deserialize_tuple_struct(name: &'static str, len: usize);
            deserialize_map();
            deserialize_enum(name: &'static str, variants: &'static [&'static str]);
            deserialize_identifier();
            deserialize_ignored_any();
        }
    };
}

use deserialize_methods;

/// A single element of a `ByteArray`, which only decodes as a byte.
pub(crate) struct ByteDe(pub(crate) i8);

macro_rules! not_bytes {
    ($($method:ident($($arg:ident: $t:ty),*);)*) => {$(
        fn $method<V: Visitor<'de>>(self, $(_: $t,)* _: V) -> Result<V::Value> {
            Err(not_a_byte_seq())
        }
    )*};
}

impl<'de> de::Deserializer<'de> for ByteDe {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_u8(self.0.cast_unsigned())
    }

    fn deserialize_i8<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_i8(self.0)
    }

    fn deserialize_u8<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_u8(self.0.cast_unsigned())
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_unit()
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        match name {
            VALUE => hand_off(Value::Byte(self.0), visitor),
            COMPOUND | LIST | BYTE_ARRAY | INT_ARRAY | LONG_ARRAY => Err(not_a_byte_seq()),
            _ => visitor.visit_newtype_struct(self),
        }
    }

    not_bytes! {
        deserialize_bool();
        deserialize_i16();
        deserialize_i32();
        deserialize_i64();
        deserialize_i128();
        deserialize_u16();
        deserialize_u32();
        deserialize_u64();
        deserialize_u128();
        deserialize_f32();
        deserialize_f64();
        deserialize_char();
        deserialize_str();
        deserialize_string();
        deserialize_bytes();
        deserialize_byte_buf();
        deserialize_unit();
        deserialize_unit_struct(name: &'static str);
        deserialize_seq();
        deserialize_tuple(len: usize);
        deserialize_tuple_struct(name: &'static str, len: usize);
        deserialize_map();
        deserialize_struct(name: &'static str, fields: &'static [&'static str]);
        deserialize_enum(name: &'static str, variants: &'static [&'static str]);
        deserialize_identifier();
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

/// Returns the error for decoding a `ByteArray` into a sequence of anything but bytes.
fn not_a_byte_seq() -> Error {
    crate::error::unexpected_type(Tag::List, Tag::ByteArray)
}

/// Decodes a single document from `bytes` into `T`, failing if any data remains after it.
///
/// `T` can borrow from `bytes`, as described under [Borrowing](self#borrowing). The root
/// name is discarded unless decoding into [`Named<T>`](crate::Named). A lone `TAG_End`
/// root, as Bedrock sends for a missing document, decodes as `None` into an `Option<T>` or
/// `Option<Named<T>>`, and fails for anything else, including a `Named<Option<T>>`.
///
/// # Errors
///
/// Fails on:
///
/// - malformed input
/// - input that does not match `T`
/// - exceeding a [`DecodeOptions`] limit or [`RECURSION_LIMIT`]
/// - a compound with a repeated key, or with both a field's name and its alias
///   ([`ErrorKind::DuplicateKey`])
/// - leftover data ([`ErrorKind::TrailingData`])
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "little-endian")]
/// # {
/// use nbt::{Encoding, Value};
///
/// let bytes = nbt::serde::to_vec(&nbt::compound! { "a" => 1 }, Encoding::LittleEndian)?;
/// let value: Value = nbt::serde::from_slice(&bytes, Encoding::LittleEndian)?;
/// assert_eq!(value.get("a"), Some(&Value::Int(1)));
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
#[cfg(binary)]
pub fn from_slice<'de, T: Deserialize<'de>>(bytes: &'de [u8], encoding: Encoding) -> Result<T> {
    from_slice_with(bytes, encoding, &DecodeOptions::new())
}

/// Similar to [`from_slice`], but with custom limits.
///
/// # Errors
///
/// Similar to [`from_slice`].
#[cfg(binary)]
pub fn from_slice_with<'de, T: Deserialize<'de>>(
    bytes: &'de [u8],
    encoding: Encoding,
    options: &DecodeOptions,
) -> Result<T> {
    let mut de = Deserializer::from_slice_with(bytes, encoding, options);
    let value = T::deserialize(&mut de)?;
    de.end()?;
    Ok(value)
}

/// Decodes a single document from the start of `bytes`, advancing `bytes` past it.
///
/// Documents written back to back, or followed by other data, can be read with repeated
/// calls. This is faster than using the slice as a reader for [`from_reader`]. If decoding
/// fails, `bytes` is left unchanged. The root is handled the same way as in
/// [`from_slice`].
///
/// # Errors
///
/// Similar to [`from_slice`], but leftover data is not an error.
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{Encoding, Value};
///
/// let mut stream = nbt::serde::to_vec(&Value::Int(1), Encoding::BigEndian)?;
/// stream.extend(nbt::serde::to_vec(&Value::Int(2), Encoding::BigEndian)?);
///
/// let mut input = stream.as_slice();
/// let first: i32 = nbt::serde::take_from_slice(&mut input, Encoding::BigEndian)?;
/// let second: i32 = nbt::serde::take_from_slice(&mut input, Encoding::BigEndian)?;
/// assert_eq!((first, second), (1, 2));
/// assert!(input.is_empty());
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
#[cfg(binary)]
pub fn take_from_slice<'de, T: Deserialize<'de>>(
    bytes: &mut &'de [u8],
    encoding: Encoding,
) -> Result<T> {
    take_from_slice_with(bytes, encoding, &DecodeOptions::new())
}

/// Similar to [`take_from_slice`], but with custom limits.
///
/// # Errors
///
/// Similar to [`take_from_slice`].
#[cfg(binary)]
pub fn take_from_slice_with<'de, T: Deserialize<'de>>(
    bytes: &mut &'de [u8],
    encoding: Encoding,
    options: &DecodeOptions,
) -> Result<T> {
    let mut de = Deserializer::from_slice_with(bytes, encoding, options);
    let value = T::deserialize(&mut de)?;
    *bytes = de.rest();
    Ok(value)
}

/// Decodes a single document from `reader` into `T`, leaving it positioned at the end of
/// the document.
///
/// Documents written back to back can be read with repeated calls, though nothing can be
/// borrowed. The reader is read in small pieces, so unbuffered sources like files should
/// be wrapped in a [`BufReader`](std::io::BufReader). The root is handled the same way as
/// in [`from_slice`].
///
/// # Errors
///
/// Similar to [`from_slice`], but leftover data is not an error. Also fails on:
///
/// - a failing reader ([`ErrorKind::Io`])
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{Encoding, Value};
///
/// let mut stream = nbt::serde::to_vec(&Value::Int(1), Encoding::BigEndian)?;
/// stream.extend(nbt::serde::to_vec(&Value::Int(2), Encoding::BigEndian)?);
///
/// let mut input = stream.as_slice();
/// let first: i32 = nbt::serde::from_reader(&mut input, Encoding::BigEndian)?;
/// let second: i32 = nbt::serde::from_reader(&mut input, Encoding::BigEndian)?;
/// assert_eq!((first, second), (1, 2));
/// assert!(input.is_empty());
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
#[cfg(binary)]
pub fn from_reader<T: DeserializeOwned>(reader: impl Read, encoding: Encoding) -> Result<T> {
    from_reader_with(reader, encoding, &DecodeOptions::new())
}

/// Similar to [`from_reader`], but with custom limits.
///
/// # Errors
///
/// Similar to [`from_reader`].
#[cfg(binary)]
pub fn from_reader_with<T: DeserializeOwned>(
    reader: impl Read,
    encoding: Encoding,
    options: &DecodeOptions,
) -> Result<T> {
    T::deserialize(&mut Deserializer::from_reader_with(
        reader, encoding, options,
    ))
}

/// Encodes `value` as a single document.
///
/// The root name is empty unless `value` is a [`Named<T>`](crate::Named), and a `None`
/// root is written as a lone `TAG_End`. A `Named<Option<T>>` holding `None` fails with
/// [`ErrorKind::Unsupported`], so it must be written as `Option<Named<T>>` instead.
///
/// # Errors
///
/// Fails on:
///
/// - a type with no NBT equivalent
/// - a string too long for the encoding
/// - a list whose elements have different tags
/// - nesting deeper than [`RECURSION_LIMIT`]
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::Encoding;
///
/// let bytes = nbt::serde::to_vec(&7i8, Encoding::BigEndian)?;
/// assert_eq!(bytes, [1, 0, 0, 7]);
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
#[cfg(binary)]
pub fn to_vec<T: Serialize + ?Sized>(value: &T, encoding: Encoding) -> Result<Vec<u8>> {
    to_vec_with(value, encoding, &EncodeOptions::new())
}

/// Similar to [`to_vec`], but with custom limits.
///
/// # Errors
///
/// Similar to [`to_vec`].
#[cfg(binary)]
pub fn to_vec_with<T: Serialize + ?Sized>(
    value: &T,
    encoding: Encoding,
    options: &EncodeOptions,
) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(crate::binary::ENCODE_PREALLOC);
    append_to_vec_with(&mut out, value, encoding, options)?;
    Ok(out)
}

/// Encodes `value` as a single document onto the end of `out`, leaving `out` unchanged if
/// encoding fails.
///
/// This is faster than [`to_writer`] when writing many documents into one buffer. Otherwise
/// it behaves like [`to_vec`].
///
/// # Errors
///
/// Similar to [`to_vec`].
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{Encoding, Value};
///
/// let mut out = vec![0xFF];
/// nbt::serde::append_to_vec(&mut out, &Value::Byte(7), Encoding::BigEndian)?;
/// assert_eq!(out, [0xFF, 1, 0, 0, 7]);
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
#[cfg(binary)]
pub fn append_to_vec<T: Serialize + ?Sized>(
    out: &mut Vec<u8>,
    value: &T,
    encoding: Encoding,
) -> Result<()> {
    append_to_vec_with(out, value, encoding, &EncodeOptions::new())
}

/// Similar to [`append_to_vec`], but with custom limits.
///
/// # Errors
///
/// Similar to [`append_to_vec`].
#[cfg(binary)]
pub fn append_to_vec_with<T: Serialize + ?Sized>(
    out: &mut Vec<u8>,
    value: &T,
    encoding: Encoding,
    options: &EncodeOptions,
) -> Result<()> {
    let start = out.len();
    let written =
        dispatch!(encoding, E => write::write_document::<E, T>(out, value, encode_depth(options)));
    if written.is_err() {
        out.truncate(start);
    }
    written
}

/// Encodes `value` as a single document into `writer`, writing nothing if encoding fails.
///
/// The document is built in memory and written with a single call. Otherwise it behaves
/// like [`to_vec`].
///
/// # Errors
///
/// Similar to [`to_vec`], but also fails on a failing writer ([`ErrorKind::Io`]).
#[cfg(binary)]
pub fn to_writer<T: Serialize + ?Sized>(
    writer: impl Write,
    value: &T,
    encoding: Encoding,
) -> Result<()> {
    to_writer_with(writer, value, encoding, &EncodeOptions::new())
}

/// Similar to [`to_writer`], but with custom limits.
///
/// # Errors
///
/// Similar to [`to_writer`].
#[cfg(binary)]
pub fn to_writer_with<T: Serialize + ?Sized>(
    writer: impl Write,
    value: &T,
    encoding: Encoding,
    options: &EncodeOptions,
) -> Result<()> {
    value.serialize(&mut Serializer::new_with(writer, encoding, options))
}

/// Converts `value` into a [`Value`], mapping types to tags the same way as [`to_vec`].
///
/// # Errors
///
/// Similar to [`to_vec`], but also fails on:
///
/// - a `None` root
/// - a [`Named<T>`](crate::Named), as a [`Value`] has no root name
///
/// # Examples
///
/// ```
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// struct Player {
///     name: String,
///     health: f32,
/// }
///
/// let value = nbt::serde::to_value(&Player { name: "Steve".into(), health: 20.0 })?;
/// assert_eq!(value.get("name").and_then(nbt::Value::as_str), Some("Steve"));
/// assert_eq!(value.get("health").and_then(nbt::Value::as_float), Some(20.0));
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn to_value<T: Serialize + ?Sized>(value: &T) -> Result<Value> {
    to_value_with(value, &EncodeOptions::new())
}

/// Similar to [`to_value`], but with custom limits.
///
/// # Errors
///
/// Similar to [`to_value`].
pub fn to_value_with<T: Serialize + ?Sized>(value: &T, options: &EncodeOptions) -> Result<Value> {
    value_ser::to_value(value, encode_depth(options))
}

/// Converts a [`Value`] into `T`, following the same rules as [`from_slice`].
///
/// `T` has to own its data, since the value is consumed. [`from_value_ref`] can borrow
/// from a value instead.
///
/// # Errors
///
/// Fails on:
///
/// - a value whose tag does not fit its target
/// - a string that is not valid UTF-8, decoded into a `String`
/// - a missing required field
/// - an unknown key in a struct with `#[serde(deny_unknown_fields)]`
/// - a [`Named<T>`](crate::Named)
/// - nesting deeper than [`RECURSION_LIMIT`]
///
/// # Examples
///
/// ```
/// use serde::Deserialize;
///
/// #[derive(Deserialize, Debug, PartialEq)]
/// struct Player {
///     name: String,
///     health: f32,
/// }
///
/// let value = nbt::Value::from(nbt::compound! { "name" => "Steve", "health" => 20.0f32 });
/// let player: Player = nbt::serde::from_value(value)?;
/// assert_eq!(player, Player { name: "Steve".into(), health: 20.0 });
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn from_value<T: DeserializeOwned>(value: Value) -> Result<T> {
    from_value_with(value, &DecodeOptions::new())
}

/// Similar to [`from_value`], but with a custom depth limit.
///
/// Only [`max_depth`](DecodeOptions::max_depth) is used, since the value is already in
/// memory.
///
/// # Errors
///
/// Similar to [`from_value`].
pub fn from_value_with<T: DeserializeOwned>(value: Value, options: &DecodeOptions) -> Result<T> {
    from_tree(value, options, Budget::unlimited())
}

fn from_tree<T: DeserializeOwned>(
    value: Value,
    options: &DecodeOptions,
    budget: Budget,
) -> Result<T> {
    T::deserialize(TreeDe::<Owned>::new(
        value,
        Depth::new(decode_depth(options)),
        &Cell::new(budget),
    ))
}

/// Converts a borrowed [`Value`] into `T`, following the same rules as [`from_value`].
///
/// `T` can borrow from `value`, with a `&str` field pointing into a `String`, and a
/// `&[u8]` into a `ByteArray` or `String`. A `String` that is not valid UTF-8 fails to
/// decode into a `&str`, the same as into a `String`. Any [`Value`],
/// [`Compound`](crate::Compound) or [`List`](crate::List) inside `T` is cloned.
///
/// # Errors
///
/// Similar to [`from_value`].
///
/// # Examples
///
/// ```
/// use serde::Deserialize;
///
/// #[derive(Deserialize, Debug, PartialEq)]
/// struct Item<'a> {
///     id: &'a str,
///     count: i8,
/// }
///
/// let value = nbt::Value::from(nbt::compound! { "id" => "minecraft:stone", "count" => 3i8 });
/// let item: Item = nbt::serde::from_value_ref(&value)?;
/// assert_eq!(item, Item { id: "minecraft:stone", count: 3 });
/// assert_eq!(value.get("id").and_then(nbt::Value::as_str), Some(item.id));
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn from_value_ref<'de, T: Deserialize<'de>>(value: &'de Value) -> Result<T> {
    from_value_ref_with(value, &DecodeOptions::new())
}

/// Similar to [`from_value_ref`], but with a custom depth limit.
///
/// Only [`max_depth`](DecodeOptions::max_depth) is used, since the value is already in
/// memory.
///
/// # Errors
///
/// Similar to [`from_value_ref`].
pub fn from_value_ref_with<'de, T: Deserialize<'de>>(
    value: &'de Value,
    options: &DecodeOptions,
) -> Result<T> {
    T::deserialize(TreeDe::<Borrowed>::new(
        value,
        Depth::new(decode_depth(options)),
        &Cell::new(Budget::unlimited()),
    ))
}
