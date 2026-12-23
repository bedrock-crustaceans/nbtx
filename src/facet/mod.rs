//! Typed NBT for any `#[derive(Facet)]` type.
//!
//! Rust types are mapped to NBT and back through the binary encodings, the
//! [`Value`](crate::Value) tree and, with the `snbt` feature, SNBT text. Fields can also be
//! a [`Value`](crate::Value), [`Compound`](crate::Compound), [`List`](crate::List) or
//! [`Named`](crate::Named), so typed and dynamic data can be mixed.
//!
//! Requires [`facet`](https://crates.io/crates/facet) as a direct dependency, with the same
//! version `nbt` uses.
//!
//! This module is experimental and pinned to an exact facet pre-release, so facet updates
//! can ship in patch versions of `nbt`.
//!
//! ```
//! # #[cfg(feature = "little-endian")]
//! # {
//! use facet::Facet;
//! use nbt::Encoding;
//!
//! #[derive(Facet, Debug, PartialEq)]
//! struct Player {
//!     name: String,
//!     level: i32,
//!     health: f32,
//!     inventory: Vec<Item>,
//! }
//!
//! #[derive(Facet, Debug, PartialEq)]
//! struct Item {
//!     id: String,
//!     count: i8,
//! }
//!
//! let player = Player {
//!     name: "Steve".into(),
//!     level: 42,
//!     health: 19.5,
//!     inventory: vec![Item { id: "minecraft:apple".into(), count: 3 }],
//! };
//!
//! let bytes = nbt::facet::to_vec(&player, Encoding::LittleEndian)?;
//! let back: Player = nbt::facet::from_slice(&bytes, Encoding::LittleEndian)?;
//! assert_eq!(back, player);
//! # }
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! [`to_value`] and [`from_value`] convert between derived types and
//! [`Value`](crate::Value) directly, and `nbt::facet::snbt` reads and writes SNBT. Parts of
//! a struct without a fixed schema can be stored in a [`Value`](crate::Value) field.
//!
//! # Type mapping
//!
//! Decoding accepts exactly the tags that encoding writes, keeping every tag the same when
//! data is read and written back.
//!
//! | Rust | NBT tag |
//! | --- | --- |
//! | `bool` | `Byte` 0 or 1, with any non-zero byte decoding as `true` |
//! | `i8`, `i16`, `i32`, `i64` | `Byte`, `Short`, `Int`, `Long` |
//! | `u8`, `u16`, `u32`, `u64` | the signed tag of the same width, keeping the bit pattern (`200u8` is `Byte(-56)`) |
//! | `f32`, `f64` | `Float`, `Double` |
//! | `String`, `&str`, `Box<str>`, `Cow<str>`, `BString` | `String` |
//! | [`ByteArray`](crate::ByteArray), [`IntArray`](crate::IntArray), [`LongArray`](crate::LongArray) | `ByteArray`, `IntArray`, `LongArray` |
//! | `Vec<u8>`, `[u8; N]` and sets of `u8`, as the one exception to the next row | `ByteArray` |
//! | other `Vec<T>`, `[T; N]` and sets, including `Vec<i8>`, `Vec<i32>` and `Vec<i64>` | `List` of `T`'s tag |
//! | structs, `HashMap` and `BTreeMap` with `String` or `BString` keys (or newtypes of them), `Compound` | `Compound` |
//! | `Value`, `List` | themselves |
//! | `Option<T>` field or map value | left out when `None`, failing for a `None` inside a `Vec` |
//! | `Box<T>`, `Arc<T>`, `#[facet(transparent)]` newtypes | the inner value |
//! | unit enums | as chosen by `nbt::variant_as`, see below |
//!
//! Tuple structs become compounds with the keys `"0"`, `"1"` and so on. `Box<[T]>`,
//! `Arc<[T]>` and `Rc<[T]>` can only be decoded as struct fields, and need to be wrapped in
//! a `#[facet(transparent)]` newtype or replaced by `Vec<T>` anywhere else, such as inside
//! an `Option` or a `Vec`. `usize`, `isize`, `u128`, `i128` and `char` have no matching tag
//! and are rejected. Borrowed types (`&str`, `&T`, and any `Cow` other than `Cow<str>`) can
//! be encoded but fail to decode with
//! [`ErrorKind::Unsupported`](crate::ErrorKind::Unsupported).
//!
//! Each type only decodes from its own tag, failing with
//! [`ErrorKind::UnexpectedType`](crate::ErrorKind::UnexpectedType) when decoding a
//! `Vec<i32>` from an `IntArray`, a `Vec<u8>` from a `List` of `Byte`, or a `Vec<i8>` from
//! a `ByteArray`. The exception is an empty `List`, which decodes into any `Vec`, array or
//! set regardless of its element tag, since the game writes empty lists with the element
//! tag `End`. Array tags, such as a Java Edition UUID, need the array wrappers:
//!
//! ```
//! use facet::Facet;
//! use nbt::{IntArray, Value};
//!
//! #[derive(Facet, Debug, PartialEq)]
//! struct Entity {
//!     #[facet(rename = "UUID")]
//!     uuid: IntArray,
//!     pos: Vec<i32>,
//! }
//!
//! let entity = Entity { uuid: IntArray(vec![1, 2, 3, 4]), pos: vec![0, 64, 0] };
//! let value = nbt::facet::to_value(&entity)?;
//! assert_eq!(value.get("UUID"), Some(&Value::IntArray(vec![1, 2, 3, 4])));
//! assert_eq!(value.get("pos").map(Value::tag), Some(nbt::Tag::List));
//! assert_eq!(nbt::facet::from_value::<Entity>(value)?, entity);
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! # Attributes
//!
//! Enums need `#[facet(nbt::variant_as(...))]` to choose how they are written, with `str`
//! writing the variant name as a `String`, and `i8`, `u8`, `i16`, `u16`, `i32`, `u32`,
//! `i64` or `u64` writing the discriminant as the integer tag of that width. Only unit
//! variants are supported. `#[facet(nbt::lenient_width(...))]` lets a numeric field also
//! decode from the listed tags, as long as the value converts exactly. See [`Attr`].
//!
//! ```
//! use facet::Facet;
//!
//! #[derive(Facet, Debug, PartialEq)]
//! #[facet(nbt::variant_as(u8))]
//! #[repr(u8)]
//! enum Difficulty {
//!     Peaceful = 0,
//!     Hard = 3,
//! }
//!
//! #[derive(Facet, Debug, PartialEq)]
//! #[facet(rename_all = "PascalCase", deny_unknown_fields)]
//! struct Level {
//!     difficulty: Difficulty,
//!     #[facet(nbt::lenient_width(i8, i16))]
//!     spawn_y: i32,
//!     #[facet(default)]
//!     hardcore: bool,
//! }
//!
//! let value = nbt::compound! { "Difficulty" => 3i8, "SpawnY" => 64i16 }.into();
//! let level: Level = nbt::facet::from_value(value)?;
//! assert_eq!(level, Level { difficulty: Difficulty::Hard, spawn_y: 64, hardcore: false });
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! The supported facet attributes are `rename`, `rename_all`, `alias`, `default`, `skip`,
//! `skip_serializing`, `skip_deserializing`, `skip_serializing_if`, `flatten`,
//! `transparent` and `deny_unknown_fields`, while `proxy` fails with
//! [`ErrorKind::Unsupported`](crate::ErrorKind::Unsupported). Unknown keys are ignored
//! unless `deny_unknown_fields` is set, without checking their values for repeated keys. The
//! key of a `skip` or `skip_deserializing` field counts as unknown. A compound containing
//! both a field's name and its `alias` fails with
//! [`ErrorKind::DuplicateKey`](crate::ErrorKind::DuplicateKey), even with
//! [`DecodeOptions::with_allow_duplicate_keys`](crate::DecodeOptions::with_allow_duplicate_keys).
//!
//! A missing field fails with [`ErrorKind::MissingField`](crate::ErrorKind::MissingField)
//! unless it is an `Option` or is skipped, or the field or its struct has `default`.
//! Implementing `Default` without the attribute does not make fields optional.
//!
//! Unlike in serde, a struct's `default` only gives the struct's own `Default` when the
//! compound has none of its fields. If some are present, each missing one gets the default
//! of its type instead: with `Default` giving `Stats { hp: 20, xp: 5 }`, `{xp: 1}` decodes
//! to `Stats { hp: 0, xp: 1 }`. Use a field `default` such as `#[facet(default = 20)]` to
//! get another value, which is preferred in both cases.
//!
//! `skip_serializing_if` fails to encode with
//! [`ErrorKind::Unsupported`](crate::ErrorKind::Unsupported) on a flattened `Option` of a
//! pointer such as `Option<Box<T>>`, where a `None` is left out anyway, and in a struct that
//! also flattens a pointer to a map or `Option`.

#[cfg(binary)]
mod binary;
mod convert;
#[cfg(binary)]
mod de;
mod reflect;
#[cfg(binary)]
mod ser;
#[cfg(feature = "snbt")]
#[cfg_attr(docsrs, doc(cfg(feature = "snbt")))]
pub mod snbt;

#[cfg(binary)]
pub use self::binary::{
    append_to_vec, append_to_vec_with, from_reader, from_reader_with, from_slice, from_slice_with,
    take_from_slice, take_from_slice_with, to_vec, to_vec_with, to_writer, to_writer_with,
};
pub use self::convert::{from_value, from_value_with, to_value, to_value_with};

::facet::define_attr_grammar! {
    ns "nbt";
    crate_path ::nbt::facet;

    /// The `#[facet(nbt::...)]` attributes.
    pub enum Attr {
        /// `#[facet(nbt::variant_as(<mode>))]`, setting how an enum's variants are written.
        ///
        /// Every enum needs this attribute. `str` writes the variant name (after `rename`) as
        /// a `String`, while the integer modes `u8`, `i8`, `u16`, `i16`, `u32`, `i32`, `u64`
        /// and `i64` write the discriminant as a `Byte`, `Short`, `Int` or `Long`, keeping
        /// the bit pattern for unsigned modes. Only unit variants are supported.
        ///
        /// ```
        /// use facet::Facet;
        ///
        /// #[derive(Facet)]
        /// #[facet(nbt::variant_as(u8))]
        /// #[repr(u8)]
        /// enum Difficulty {
        ///     Peaceful = 0,
        ///     Hard = 3,
        /// }
        /// ```
        VariantAs(shape_type),

        /// `#[facet(nbt::lenient_width(<types>))]`, letting a numeric field or integer-mode
        /// enum decode from extra tags, listed as `i8`, `i16`, `i32`, `i64`, `f32` or `f64`.
        ///
        /// It also works on numbers inside an `Option`, `Vec`, array or
        /// `#[facet(transparent)]` newtype. A `Vec` or array then decodes from a
        /// `ByteArray`, `IntArray` or `LongArray` as well, if the tag of its elements is
        /// listed or their own. Values are only converted when exact, failing with
        /// [`ErrorKind::LenientWidthOutOfRange`](crate::ErrorKind::LenientWidthOutOfRange)
        /// otherwise, and encoding always uses the field's own tag. In SNBT, a literal's tag
        /// comes from its suffix, so a bare `3.0` is a `Double` and needs `f64`.
        ///
        /// ```
        /// use facet::Facet;
        ///
        /// #[derive(Facet, Debug, PartialEq)]
        /// struct Item {
        ///     #[facet(nbt::lenient_width(i8))]
        ///     rotation: f32,
        /// }
        ///
        /// let item: Item = nbt::facet::from_value(nbt::compound! { "rotation" => 2i8 }.into())?;
        /// assert_eq!(item, Item { rotation: 2.0 });
        /// # Ok::<(), nbt::Error>(())
        /// ```
        LenientWidth(list(shape_type)),
    }
}
