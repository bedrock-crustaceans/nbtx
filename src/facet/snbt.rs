//! SNBT for any `#[derive(Facet)]` type.
//!
//! Text is parsed into a [`Value`] and converted into `T` with
//! [`from_value`](super::from_value), and written by converting `T` with
//! [`to_value`](super::to_value) first. [`Value`], [`Compound`] and [`List`] skip the
//! conversion. The grammar and output format are described in [`crate::snbt`].
//!
//! ```
//! use facet::Facet;
//!
//! #[derive(Facet, Debug, PartialEq)]
//! struct Item {
//!     id: String,
//!     count: i8,
//! }
//!
//! let item: Item = nbt::facet::snbt::from_str("{id: 'minecraft:stone', count: 64b}")?;
//! assert_eq!(item, Item { id: "minecraft:stone".into(), count: 64 });
//! assert_eq!(nbt::facet::snbt::to_string(&item)?, r#"{id:"minecraft:stone",count:64b}"#);
//! # Ok::<(), nbt::Error>(())
//! ```

use facet::Facet;
use facet_reflect::{Partial, Peek};

use super::reflect::reflect_err;
use crate::document::sealed::{Node as _, NodeRef};
use crate::snbt::{read, render};
use crate::{Compound, DecodeOptions, List, Result, Value};

/// Parses a single SNBT value into `T`, failing if anything other than whitespace follows
/// it.
///
/// The parsed [`Value`] is converted into `T` with [`from_value`](super::from_value).
///
/// # Errors
///
/// Similar to [`crate::snbt::from_str`], but also fails if the value does not match `T`.
pub fn from_str<T: Facet<'static>>(input: &str) -> Result<T> {
    from_str_with(input, &DecodeOptions::new())
}

/// Similar to [`from_str`], but with custom limits.
///
/// # Errors
///
/// Similar to [`from_str`].
pub fn from_str_with<T: Facet<'static>>(input: &str, options: &DecodeOptions) -> Result<T> {
    let value = read::parse(input, options)?;
    let id = T::SHAPE.id;
    if id == <Value as Facet>::SHAPE.id {
        return materialize(value);
    }
    if id == <Compound as Facet>::SHAPE.id {
        return materialize(Compound::from_value(value)?);
    }
    if id == <List as Facet>::SHAPE.id {
        return materialize(List::from_value(value)?);
    }
    super::from_value_with(value, options)
}

fn materialize<T: Facet<'static>, U: Facet<'static>>(value: U) -> Result<T> {
    Partial::alloc::<T>()
        .map_err(reflect_err)?
        .set(value)
        .map_err(reflect_err)?
        .build()
        .map_err(reflect_err)?
        .materialize::<T>()
        .map_err(reflect_err)
}

/// Writes a value as compact SNBT that vanilla Minecraft can read back.
///
/// [`Value`], [`Compound`] and [`List`] are written directly at any depth, while other
/// types are converted with [`to_value`](super::to_value) first, applying its depth
/// limit.
///
/// # Errors
///
/// Similar to [`crate::snbt::to_string`], but also fails if converting to a [`Value`] does.
pub fn to_string<'f, T: Facet<'f> + ?Sized>(value: &T) -> Result<String> {
    to_snbt(value, false)
}

/// Writes a value as SNBT indented with four spaces, putting each compound entry on its
/// own line.
///
/// # Errors
///
/// Similar to [`to_string`].
pub fn to_string_pretty<'f, T: Facet<'f> + ?Sized>(value: &T) -> Result<String> {
    to_snbt(value, true)
}

fn to_snbt<'f, T: Facet<'f> + ?Sized>(value: &T, pretty: bool) -> Result<String> {
    let peek = Peek::new(value);
    if let Ok(v) = peek.get::<Value>() {
        return render(NodeRef::Value(v), pretty);
    }
    if let Ok(c) = peek.get::<Compound>() {
        return render(NodeRef::Compound(c), pretty);
    }
    if let Ok(l) = peek.get::<List>() {
        return render(NodeRef::List(l), pretty);
    }
    render(NodeRef::Value(&super::to_value(value)?), pretty)
}
