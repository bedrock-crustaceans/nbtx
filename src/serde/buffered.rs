//! A `#[serde(with)]` module for `bool` and unsigned integer fields inside content that
//! serde buffers.
//!
//! NBT has no booleans or unsigned integers, storing `true` as the `Byte` 1 and a `u8` of
//! 200 as the `Byte` -56. A plain field reads both back fine, but serde buffers the content
//! of `#[serde(flatten)]`, `#[serde(untagged)]` and internally tagged enums before it knows
//! the field types. It then only has the 1 or -56, which a `bool` or `u8` rejects. Fields
//! using this module accept either form.
//!
//! It is needed for every `bool`, and every unsigned integer that can have its top bit set,
//! anywhere inside such content, and makes no difference to other NBT fields.
//!
//! ```
//! # #[cfg(feature = "big-endian")]
//! # {
//! use nbt::Encoding;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize, Debug, PartialEq)]
//! struct Wool {
//!     #[serde(with = "nbt::serde::buffered")]
//!     dyed: bool,
//!     #[serde(with = "nbt::serde::buffered")]
//!     red: u8,
//!     #[serde(default, with = "nbt::serde::buffered")]
//!     blue: Option<u8>,
//! }
//!
//! #[derive(Serialize, Deserialize, Debug, PartialEq)]
//! struct Block {
//!     id: String,
//!     #[serde(flatten)]
//!     wool: Wool,
//! }
//!
//! let block = Block { id: "wool".into(), wool: Wool { dyed: true, red: 200, blue: None } };
//! let bytes = nbt::serde::to_vec(&block, Encoding::BigEndian)?;
//! assert_eq!(nbt::serde::from_slice::<Block>(&bytes, Encoding::BigEndian)?, block);
//! # }
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! An `Option` field also needs `#[serde(default)]`, since serde requires fields with a
//! `with` module to be present otherwise.

use std::fmt;
use std::marker::PhantomData;

use serde::de::{self, Visitor};
use serde::{Deserializer, Serialize, Serializer};

mod sealed {
    pub trait Sealed {}
}

/// The types this module supports: `bool`, `u8`, `u16`, `u32`, `u64` and an `Option` of
/// any of them.
pub trait Buffered: Serialize + Sized + sealed::Sealed {
    #[doc(hidden)]
    fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error>;
}

/// Writes `value` the same as a plain field.
///
/// # Errors
///
/// Fails if the serializer does.
pub fn serialize<T: Buffered, S: Serializer>(value: &T, s: S) -> Result<S::Ok, S::Error> {
    value.serialize(s)
}

/// Reads a value, also accepting the signed integer found in buffered content: any `i8` for
/// a `bool`, with zero being `false`, and one of the same width for an unsigned integer.
///
/// # Errors
///
/// Fails if the value is of another type or out of range.
pub fn deserialize<'de, T: Buffered, D: Deserializer<'de>>(d: D) -> Result<T, D::Error> {
    T::deserialize(d)
}

struct FieldVisitor<T>(PhantomData<T>);

impl sealed::Sealed for bool {}

impl Buffered for bool {
    fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(FieldVisitor::<bool>(PhantomData))
    }
}

impl Visitor<'_> for FieldVisitor<bool> {
    type Value = bool;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a bool or an i8")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<bool, E> {
        Ok(v)
    }

    fn visit_i8<E: de::Error>(self, v: i8) -> Result<bool, E> {
        Ok(v != 0)
    }
}

impl<T: Buffered> sealed::Sealed for Option<T> {}

impl<T: Buffered> Buffered for Option<T> {
    fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_option(FieldVisitor::<Option<T>>(PhantomData))
    }
}

impl<'de, T: Buffered> Visitor<'de> for FieldVisitor<Option<T>> {
    type Value = Option<T>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an optional value")
    }

    fn visit_none<E: de::Error>(self) -> Result<Option<T>, E> {
        Ok(None)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Option<T>, E> {
        Ok(None)
    }

    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Option<T>, D::Error> {
        T::deserialize(d).map(Some)
    }
}

macro_rules! unsigned {
    ($($u:ty, $i:ty, $method:ident;)*) => {$(
        impl sealed::Sealed for $u {}

        impl Buffered for $u {
            fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                d.$method(FieldVisitor::<$u>(PhantomData))
            }
        }

        impl Visitor<'_> for FieldVisitor<$u> {
            type Value = $u;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str(concat!("a ", stringify!($u), " or an ", stringify!($i)))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<$u, E> {
                <$u>::try_from(v).map_err(|_| E::invalid_value(de::Unexpected::Unsigned(v), &self))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<$u, E> {
                <$u>::try_from(v)
                    .or_else(|_| <$i>::try_from(v).map(<$i>::cast_unsigned))
                    .map_err(|_| E::invalid_value(de::Unexpected::Signed(v), &self))
            }
        }
    )*};
}

unsigned! {
    u8, i8, deserialize_u8;
    u16, i16, deserialize_u16;
    u32, i32, deserialize_u32;
    u64, i64, deserialize_u64;
}
