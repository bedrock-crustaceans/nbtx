//! Stringified NBT (SNBT), the text format of Minecraft commands.
//!
//! ```
//! use nbt::Value;
//!
//! let value: Value = nbt::snbt::from_str("{name: 'Steve', id: \"a:b\", health: 20.0f, pos: [I; 1, 64, -3]}")?;
//! assert_eq!(value.get("health"), Some(&Value::Float(20.0)));
//! assert_eq!(value.to_string(), r#"{name:Steve,id:"a:b",health:20f,pos:[I;1,64,-3]}"#);
//! # Ok::<(), nbt::Error>(())
//! ```
//!
//! # Reading
//!
//! Parsing follows the Java Edition 1.21.5 grammar:
//!
//! - Strings can be quoted with `"double"` or `'single'` quotes, and support the escapes
//!   `\\ \' \" \b \f \n \r \s \t`, `\xHH`, `\uHHHH` (combining surrogate pairs) and
//!   `\UHHHHHHHH`, but not `\N{name}` or lone surrogates. Unquoted strings can contain
//!   `0-9 A-Z a-z _ - . +`, but cannot start with a digit, `+`, `-` or `.`.
//! - Integers can be decimal, `0x` hex or `0b` binary, with `_` between digits and an
//!   optional `b`, `s`, `i` or `l` suffix, itself optionally preceded by `s` (signed) or
//!   `u` (unsigned). Hex and binary are unsigned by default, so `0xFFub` is equal to `-1b`
//!   and `0xFFsb` is out of range. Since `b`, `d` and `f` are hex digits,
//!   `0x1b` is the `Int` 27. Integers without a suffix are `Int`, and out-of-range
//!   literals fail.
//! - Floats can have a fraction, an exponent and an `f` or `d` suffix, with unsuffixed
//!   numbers being `Double` if they have a fraction or exponent. Overflowing to infinity
//!   fails, and NaN and infinity cannot be written at all, `NaNf` being an unquoted string
//!   and `-Infinityf` an invalid number.
//! - `true` and `false` are `Byte`s in any letter case. Typed arrays `[B; ..]`, `[I; ..]` and `[L; ..]` only
//!   accept elements no wider than the array, and trailing commas and the operations
//!   `bool(x)` and `uuid("..")` are supported.
//! - Lists with mixed element tags become lists of compounds, wrapping each element that is
//!   not already a compound as `{"": element}`, as vanilla does.
//! - Compound keys cannot be empty, with `{"":1}` failing with [`ErrorKind::EmptyKey`].
//! - Some unusual text that vanilla accepts fails instead: whitespace inside a number, a
//!   typed array prefix or before the `(` of an operation (`- 5`, `[I ;1]`, `bool (1)`),
//!   nested operations, and `uuid` groups with too many digits.
//!
//! A repeated key fails with [`ErrorKind::DuplicateKey`] at the repeat, unless
//! [`DecodeOptions::with_allow_duplicate_keys`] is set, in which case the last value wins
//! at the position of the first. The typed functions in `nbt::facet::snbt` parse into a
//! [`Value`] the same way before building `T` from it, and always fail on a compound
//! containing both a field's name and its alias.
//!
//! # Writing
//!
//! [`to_string`] and [`to_string_pretty`] write text that vanilla reads back as an equal
//! value, with the exception of empty lists, whose element tag SNBT cannot express and
//! which read back as [`List::End`]. Values that vanilla cannot read fail with
//! [`ErrorKind::NotSnbt`], namely NaN or infinite floats, empty compound keys, and strings
//! or keys that are not valid UTF-8.
//!
//! Output is compact, or indented with [`to_string_pretty`] or `{:#}`. Strings are only
//! quoted when needed, using whichever quote needs fewer escapes, and a list of compounds
//! that vanilla would print as a mixed list is written as one, without the
//! `{"": element}` wrappers. Values of any depth can be written.
//!
//! The `Display` impls of [`Value`], [`Compound`] and [`List`] never fail, writing values
//! that vanilla cannot read in a lossy form meant for logs: invalid UTF-8 as U+FFFD,
//! non-finite floats as Java prints them (`NaNf`, `Infinityd`, `-Infinityf`), and empty
//! keys as `""`. Their `FromStr` impls are as strict as [`from_str`].
//!
//! ```
//! use nbt::{ErrorKind, Value, compound};
//!
//! let value = Value::from(compound! { "speed" => f32::INFINITY });
//! assert_eq!(value.to_string(), "{speed:Infinityf}");
//! let err = nbt::snbt::to_string(&value).unwrap_err();
//! assert!(matches!(err.kind(), ErrorKind::NotSnbt { .. }));
//! ```

mod number;
pub(crate) mod read;
mod write;

use std::fmt;
use std::str::FromStr;

use crate::document::sealed::NodeRef;
use crate::{Compound, DecodeOptions, Error, ErrorKind, List, Node, Result, Value};

fn is_bare_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'+')
}

fn bool_literal(token: &[u8]) -> Option<bool> {
    if token.eq_ignore_ascii_case(b"true") {
        Some(true)
    } else if token.eq_ignore_ascii_case(b"false") {
        Some(false)
    } else {
        None
    }
}

/// Parses a single SNBT value, failing if anything other than whitespace follows it.
///
/// Parsing into a [`Compound`] or [`List`] requires a value with that tag, while a
/// [`Value`] accepts any.
///
/// # Errors
///
/// Fails on:
///
/// - malformed text, reporting the byte [`offset`](Error::offset) of the error
/// - anything after the value ([`ErrorKind::TrailingData`])
/// - exceeding a [`DecodeOptions`] limit
/// - a value with the wrong tag ([`ErrorKind::UnexpectedType`])
pub fn from_str<T: Node>(input: &str) -> Result<T> {
    from_str_with(input, &DecodeOptions::new())
}

/// Similar to [`from_str`], but with custom decode limits.
///
/// # Errors
///
/// Similar to [`from_str`].
pub fn from_str_with<T: Node>(input: &str, options: &DecodeOptions) -> Result<T> {
    T::from_value(read::parse(input, options)?)
}

/// Writes a value as compact SNBT that vanilla Minecraft can read back.
///
/// # Errors
///
/// Fails on a value that SNBT cannot express ([`ErrorKind::NotSnbt`]):
///
/// - a NaN or infinite float
/// - an empty compound key
/// - a string or key that is not valid UTF-8
///
/// `Display` writes these in a lossy form instead.
pub fn to_string<T: Node>(value: &T) -> Result<String> {
    render(value.as_node(), false)
}

/// Writes a value as SNBT indented with four spaces, putting each compound entry on its
/// own line.
///
/// # Errors
///
/// Similar to [`to_string`].
pub fn to_string_pretty<T: Node>(value: &T) -> Result<String> {
    render(value.as_node(), true)
}

pub(crate) fn render(node: NodeRef<'_>, pretty: bool) -> Result<String> {
    let mut out = String::new();
    match write::write(&mut out, node, pretty, true) {
        Ok(()) => Ok(out),
        Err(write::Fail::NotSnbt(reason)) => Err(Error::new(ErrorKind::NotSnbt { reason })),
        Err(write::Fail::Fmt) => Err(Error::from(std::io::Error::other(
            "formatting into a string failed",
        ))),
    }
}

macro_rules! impl_text {
    ($($ty:ident),+) => {$(
        /// Formats as compact SNBT, or indented with `{:#}`, for display and logging.
        ///
        /// The output is lossy and may not parse back, replacing invalid UTF-8 with U+FFFD,
        /// writing NaN and infinite floats as Java prints them (`NaNf`, `-Infinityd`), and
        /// writing empty keys as `""`. [`to_string`] writes text that vanilla reads back.
        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let pretty = f.alternate();
                write::write(f, NodeRef::$ty(self), pretty, false).map_err(|_| fmt::Error)
            }
        }

        /// Parses SNBT the same way as [`from_str`].
        impl FromStr for $ty {
            type Err = Error;

            fn from_str(s: &str) -> Result<Self> {
                from_str(s)
            }
        }
    )+};
}

impl_text!(Value, Compound, List);
