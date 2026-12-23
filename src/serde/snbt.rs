//! SNBT for any `Serialize` or `Deserialize` type.
//!
//! Text is parsed into a [`Value`](crate::Value) and converted with
//! [`from_value`](super::from_value), and written by converting with
//! [`to_value`](super::to_value) first. The grammar and output format are described in
//! [`crate::snbt`].
//!
//! ```
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize, Debug, PartialEq)]
//! struct Item {
//!     id: String,
//!     count: i8,
//! }
//!
//! let item: Item = nbt::serde::snbt::from_str("{id: 'minecraft:stone', count: 64b}")?;
//! assert_eq!(item, Item { id: "minecraft:stone".into(), count: 64 });
//! assert_eq!(nbt::serde::snbt::to_string(&item)?, r#"{id:"minecraft:stone",count:64b}"#);
//! # Ok::<(), nbt::Error>(())
//! ```

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::document::sealed::NodeRef;
use crate::options::Budget;
use crate::snbt::{read, render};
use crate::{DecodeOptions, Result};

/// Parses SNBT text into `T`.
///
/// # Errors
///
/// Fails on:
///
/// - invalid SNBT, as in [`crate::snbt::from_str`]
/// - a value that does not fit `T`, as in [`from_value`](super::from_value)
pub fn from_str<T: DeserializeOwned>(input: &str) -> Result<T> {
    from_str_with(input, &DecodeOptions::new())
}

/// Similar to [`from_str`], but with custom limits.
///
/// # Errors
///
/// Similar to [`from_str`].
pub fn from_str_with<T: DeserializeOwned>(input: &str, options: &DecodeOptions) -> Result<T> {
    let value = read::parse(input, options)?;
    super::from_tree(value, options, Budget::new(options))
}

/// Writes `value` as compact SNBT that vanilla Minecraft can read back.
///
/// # Errors
///
/// Similar to [`to_value`](super::to_value), but also fails on a value that SNBT cannot
/// express ([`ErrorKind::NotSnbt`](crate::ErrorKind::NotSnbt)).
pub fn to_string<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    render(NodeRef::Value(&super::to_value(value)?), false)
}

/// Writes `value` as SNBT indented with four spaces, putting each compound entry on its
/// own line.
///
/// # Errors
///
/// Similar to [`to_string`].
pub fn to_string_pretty<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    render(NodeRef::Value(&super::to_value(value)?), true)
}
