use std::fmt;
use std::io;

use crate::Tag;

/// A `Result` with [`Error`] as the default error type.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// An error from encoding, decoding or converting NBT.
///
/// The cause is available through [`kind`](Error::kind), and errors from decoding also
/// record where in the input they occurred through [`offset`](Error::offset).
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{Encoding, ErrorKind, Tag, Value};
///
/// let err = nbt::from_slice::<Value>(&[0x0d, 0, 0], Encoding::BigEndian).unwrap_err();
/// assert!(matches!(err.kind(), ErrorKind::InvalidTag { found: 0x0d, .. }));
/// assert_eq!(err.offset(), Some(0));
///
/// let bytes = nbt::to_vec(&Value::Int(1), Encoding::BigEndian)?;
/// let err = nbt::from_slice::<nbt::Compound>(&bytes, Encoding::BigEndian).unwrap_err();
/// assert!(matches!(
///     err.kind(),
///     ErrorKind::UnexpectedType { expected: Tag::Compound, found: Tag::Int, .. }
/// ));
/// assert_eq!(err.to_string(), "expected compound, found int at offset 3");
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub struct Error(Box<Inner>);

struct Inner {
    kind: ErrorKind,
    offset: Option<u64>,
}

impl Error {
    pub(crate) fn new(kind: ErrorKind) -> Self {
        Error(Box::new(Inner { kind, offset: None }))
    }

    #[must_use]
    pub fn kind(&self) -> &ErrorKind {
        &self.0.kind
    }

    #[must_use]
    pub fn into_kind(self) -> ErrorKind {
        self.0.kind
    }

    /// Returns the byte offset into the binary input or SNBT text where the error was
    /// detected, or `None` for errors not tied to the input, such as encoding errors.
    #[must_use]
    pub fn offset(&self) -> Option<u64> {
        self.0.offset
    }

    #[cfg(any(binary, feature = "snbt"))]
    pub(crate) fn or_offset(mut self, offset: u64) -> Self {
        self.0.offset.get_or_insert(offset);
        self
    }

    #[cfg(feature = "serde")]
    pub(crate) fn in_container(mut self, name: &'static str) -> Self {
        if let ErrorKind::MissingField { container, .. }
        | ErrorKind::UnknownField { container, .. }
        | ErrorKind::UnknownVariant { container, .. } = &mut self.0.kind
            && container.is_none()
            && !name.is_empty()
        {
            *container = Some(name);
        }
        self
    }
}

impl From<ErrorKind> for Error {
    fn from(kind: ErrorKind) -> Self {
        Error::new(kind)
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            return Error::new(ErrorKind::UnexpectedEof);
        }
        Error::new(ErrorKind::Io(error))
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Error")
            .field("kind", &self.0.kind)
            .field("offset", &self.0.offset)
            .finish()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0.kind, f)?;
        if let Some(offset) = self.0.offset {
            write!(f, " at offset {offset}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0.kind.source()
    }
}

/// The kind of an [`Error`].
#[derive(Debug)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The underlying reader or writer failed.
    Io(io::Error),
    /// The input ended in the middle of a value.
    UnexpectedEof,
    /// Data remained after a complete document.
    TrailingData,
    /// A tag byte was not one of the thirteen NBT tags.
    #[non_exhaustive]
    InvalidTag {
        /// The byte that was read.
        found: u8,
    },
    /// A `TAG_End` appeared where a value was required.
    UnexpectedEndTag,
    /// A varint was longer than its maximum length or overflowed its type.
    #[non_exhaustive]
    InvalidVarint {
        /// The maximum length in bytes.
        max_len: usize,
    },
    /// A string was longer than its length prefix can express.
    #[non_exhaustive]
    StringTooLong {
        /// The string's length in bytes.
        len: usize,
        /// The largest permitted length.
        max: usize,
    },
    /// A string decoded into a `String` was not valid UTF-8.
    ///
    /// Strings that may hold arbitrary bytes can be decoded into a
    /// [`BString`](crate::BString) instead.
    InvalidUtf8(std::str::Utf8Error),
    /// The input exceeded [`DecodeOptions::max_bytes`](crate::DecodeOptions::max_bytes).
    #[non_exhaustive]
    MaxBytesExceeded {
        /// The limit.
        max: usize,
    },
    /// The decoded value would exceed
    /// [`DecodeOptions::max_memory`](crate::DecodeOptions::max_memory).
    #[non_exhaustive]
    MaxMemoryExceeded {
        /// The limit in bytes.
        max: usize,
    },
    /// A list or array length prefix was negative.
    #[non_exhaustive]
    NegativeLength {
        /// The length that was read.
        len: i32,
    },
    /// A list or array was longer than its length prefix can express.
    #[non_exhaustive]
    ListTooLong {
        /// The number of elements.
        len: usize,
        /// The largest permitted length.
        max: usize,
    },
    /// A list or array did not match the length of the fixed-size array it was decoded into.
    #[non_exhaustive]
    LengthMismatch {
        /// The array's length.
        expected: usize,
        /// The length that was found.
        found: usize,
    },
    /// Containers were nested deeper than the depth limit.
    #[non_exhaustive]
    MaxDepthExceeded {
        /// The limit.
        max: usize,
    },
    /// A value's tag did not match the one required by the target type.
    #[non_exhaustive]
    UnexpectedType {
        /// The tag the target type requires.
        expected: Tag,
        /// The tag that was found.
        found: Tag,
    },
    /// A list would have held elements with different tags.
    #[non_exhaustive]
    HeterogeneousList {
        /// The list's element tag.
        expected: Tag,
        /// The first element tag that did not match.
        found: Tag,
    },
    /// A required struct field was missing.
    #[non_exhaustive]
    MissingField {
        /// The field's name.
        field: &'static str,
        /// The struct's name, if known.
        container: Option<&'static str>,
    },
    /// A compound key did not match any field of a struct marked with
    /// `#[facet(deny_unknown_fields)]` or `#[serde(deny_unknown_fields)]`.
    #[non_exhaustive]
    UnknownField {
        /// The key, lossily decoded as UTF-8.
        field: String,
        /// The struct's name, if known.
        container: Option<&'static str>,
    },
    /// A compound key appeared more than once.
    ///
    /// This happens when the input repeats a key, unless
    /// [`DecodeOptions::with_allow_duplicate_keys`](crate::DecodeOptions::with_allow_duplicate_keys)
    /// is set, when a compound contains both a field's name and its alias, or when a
    /// flattened field would write a key that another field also writes.
    #[non_exhaustive]
    DuplicateKey {
        /// The key, lossily decoded as UTF-8.
        key: String,
    },
    /// A Rust type has no NBT representation.
    #[non_exhaustive]
    Unsupported {
        /// The type's name.
        type_name: &'static str,
        /// Why it is not supported.
        reason: &'static str,
    },
    /// A name or discriminant did not match any variant of the target enum.
    #[non_exhaustive]
    UnknownVariant {
        /// The name or discriminant, as text.
        variant: String,
        /// The enum's name, if known.
        container: Option<&'static str>,
    },
    /// An enum is missing the required `#[facet(nbt::variant_as(...))]` attribute.
    ///
    /// Only returned by the typed functions in `nbt::facet`.
    #[non_exhaustive]
    MissingVariantAs {
        /// The enum's name.
        container: &'static str,
    },
    /// A variant's discriminant does not fit in the width set by `nbt::variant_as`.
    ///
    /// Only returned by the typed functions in `nbt::facet`.
    #[non_exhaustive]
    DiscriminantOutOfRange {
        /// The enum's name.
        container: &'static str,
        /// The variant's name.
        variant: &'static str,
        /// The discriminant.
        discriminant: i64,
        /// The declared mode, such as `"u8"`.
        mode: &'static str,
    },
    /// An `nbt::` attribute was malformed or used somewhere it has no effect.
    ///
    /// Only returned by the typed functions in `nbt::facet`.
    #[non_exhaustive]
    InvalidAttribute {
        /// The struct or enum carrying the attribute.
        container: &'static str,
        /// The field carrying the attribute, if it was on a field.
        field: Option<&'static str>,
        /// The attribute's name, such as `"lenient_width"`.
        attribute: &'static str,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// A value with a tag allowed by `nbt::lenient_width` did not fit in the target type.
    ///
    /// Only returned by the typed functions in `nbt::facet`.
    #[non_exhaustive]
    LenientWidthOutOfRange {
        /// The value as text.
        value: String,
        /// The value's tag.
        from: Tag,
        /// The target type, such as `"i8"`.
        target: &'static str,
    },
    /// Reflection failed while building or inspecting a value, such as when a required field
    /// is missing.
    ///
    /// Only returned by the typed functions in `nbt::facet`.
    Reflect(String),
    /// A custom error from a `Serialize` or `Deserialize` implementation, such as the
    /// `invalid type` error from a derived one.
    ///
    /// Only returned by the functions in `nbt::serde`.
    Custom(String),
    /// SNBT text contained an unexpected character.
    #[non_exhaustive]
    UnexpectedChar {
        /// The character found.
        found: char,
        /// What was expected instead, such as ``"`,` or `}`"``.
        expected: &'static str,
    },
    /// An SNBT number literal was malformed or out of range.
    #[non_exhaustive]
    InvalidNumber {
        /// The literal.
        literal: String,
        /// What is wrong with it, such as `"out of range"`.
        reason: &'static str,
    },
    /// An SNBT string contained an unknown or malformed escape sequence.
    #[non_exhaustive]
    InvalidEscape {
        /// The escape sequence, backslash included.
        escape: String,
    },
    /// An SNBT operation such as `bool(..)` or `uuid(..)` was unknown or used incorrectly.
    #[non_exhaustive]
    InvalidOperation {
        /// The operation's name.
        name: String,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// SNBT text contained an empty compound key such as `""`, which vanilla rejects.
    EmptyKey,
    /// A value cannot be written as SNBT that vanilla reads back correctly, such as a NaN or
    /// infinite float, an empty compound key, or a string that is not valid UTF-8.
    #[non_exhaustive]
    NotSnbt {
        /// What cannot be written, such as `"a float is not finite"`.
        reason: &'static str,
    },
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorKind::Io(_) => f.write_str("i/o error"),
            ErrorKind::UnexpectedEof => f.write_str("unexpected end of input"),
            ErrorKind::TrailingData => f.write_str("trailing data after the document"),
            ErrorKind::InvalidTag { found } => write!(f, "invalid tag {found:#04x}"),
            ErrorKind::UnexpectedEndTag => f.write_str("unexpected end tag"),
            ErrorKind::InvalidVarint { max_len } => {
                write!(f, "invalid varint of at most {max_len} bytes")
            }
            ErrorKind::StringTooLong { len, max } => {
                write!(f, "string of {len} bytes exceeds the {max}-byte limit")
            }
            ErrorKind::InvalidUtf8(_) => f.write_str("invalid utf-8 in string"),
            ErrorKind::MaxBytesExceeded { max } => {
                write!(f, "input exceeds the {max}-byte limit")
            }
            ErrorKind::MaxMemoryExceeded { max } => {
                write!(f, "decoded value exceeds the {max}-byte memory limit")
            }
            ErrorKind::NegativeLength { len } => write!(f, "negative length {len}"),
            ErrorKind::ListTooLong { len, max } => {
                write!(f, "list of {len} elements exceeds the {max}-element limit")
            }
            ErrorKind::LengthMismatch { expected, found } => {
                write!(f, "expected {expected} elements, found {found}")
            }
            ErrorKind::MaxDepthExceeded { max } => {
                write!(f, "nesting exceeds the depth limit of {max}")
            }
            ErrorKind::UnexpectedType { expected, found } => {
                write!(f, "expected {expected}, found {found}")
            }
            ErrorKind::HeterogeneousList { expected, found } => {
                write!(f, "list of {expected} cannot hold {found}")
            }
            ErrorKind::MissingField { field, container } => {
                write!(f, "missing field `{field}`")?;
                write_container(f, " in", *container)
            }
            ErrorKind::UnknownVariant { variant, container } => {
                write!(f, "unknown variant `{variant}`")?;
                write_container(f, " of", *container)
            }
            ErrorKind::UnknownField { field, container } => {
                write!(f, "unknown field `{field}`")?;
                write_container(f, " in", *container)
            }
            ErrorKind::DuplicateKey { key } => write!(f, "duplicate key `{key}`"),
            ErrorKind::Unsupported { type_name, reason } => {
                write!(f, "unsupported type `{type_name}`: {reason}")
            }
            ErrorKind::MissingVariantAs { container } => {
                write!(f, "enum `{container}` has no `nbt::variant_as` attribute")
            }
            ErrorKind::DiscriminantOutOfRange {
                container,
                variant,
                discriminant,
                mode,
            } => write!(
                f,
                "discriminant {discriminant} of `{container}::{variant}` does not fit `{mode}`"
            ),
            ErrorKind::InvalidAttribute {
                container,
                field,
                attribute,
                reason,
            } => {
                write!(f, "invalid `nbt::{attribute}` on `{container}")?;
                if let Some(field) = field {
                    write!(f, "::{field}")?;
                }
                write!(f, "`: {reason}")
            }
            ErrorKind::LenientWidthOutOfRange {
                value,
                from,
                target,
            } => write!(f, "{from} {value} does not fit `{target}`"),
            ErrorKind::Reflect(message) | ErrorKind::Custom(message) => f.write_str(message),
            ErrorKind::UnexpectedChar { found, expected } => {
                write!(f, "unexpected {found:?}, expected {expected}")
            }
            ErrorKind::InvalidNumber { literal, reason } => {
                write!(f, "invalid number `{literal}`: {reason}")
            }
            ErrorKind::InvalidEscape { escape } => write!(f, "invalid escape sequence `{escape}`"),
            ErrorKind::InvalidOperation { name, reason } => {
                write!(f, "invalid operation `{name}`: {reason}")
            }
            ErrorKind::EmptyKey => f.write_str("empty compound key"),
            ErrorKind::NotSnbt { reason } => write!(f, "cannot be written as SNBT: {reason}"),
        }
    }
}

fn write_container(
    f: &mut fmt::Formatter<'_>,
    preposition: &str,
    container: Option<&str>,
) -> fmt::Result {
    match container {
        Some(container) => write!(f, "{preposition} `{container}`"),
        None => Ok(()),
    }
}

impl std::error::Error for ErrorKind {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ErrorKind::Io(e) => Some(e),
            ErrorKind::InvalidUtf8(e) => Some(e),
            _ => None,
        }
    }
}

pub(crate) fn unexpected_type(expected: Tag, found: Tag) -> Error {
    Error::new(ErrorKind::UnexpectedType { expected, found })
}

pub(crate) fn unexpected_end() -> Error {
    Error::new(ErrorKind::UnexpectedEndTag)
}

#[cfg(any(binary, feature = "snbt", feature = "serde", feature = "facet"))]
pub(crate) fn duplicate_key(key: &[u8]) -> Error {
    Error::new(ErrorKind::DuplicateKey {
        key: bstr::BStr::new(key).to_string(),
    })
}

#[cfg(any(binary, feature = "snbt", feature = "serde", feature = "facet"))]
pub(crate) fn max_depth_exceeded(max: usize) -> Error {
    Error::new(ErrorKind::MaxDepthExceeded { max })
}

#[cfg(feature = "serde")]
impl serde::ser::Error for Error {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Error::new(ErrorKind::Custom(msg.to_string()))
    }
}

#[cfg(feature = "serde")]
impl serde::de::Error for Error {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Error::new(ErrorKind::Custom(msg.to_string()))
    }

    fn unknown_variant(variant: &str, _expected: &'static [&'static str]) -> Self {
        Error::new(ErrorKind::UnknownVariant {
            variant: variant.to_owned(),
            container: None,
        })
    }

    fn unknown_field(field: &str, _expected: &'static [&'static str]) -> Self {
        Error::new(ErrorKind::UnknownField {
            field: field.to_owned(),
            container: None,
        })
    }

    fn missing_field(field: &'static str) -> Self {
        Error::new(ErrorKind::MissingField {
            field,
            container: None,
        })
    }

    fn duplicate_field(field: &'static str) -> Self {
        Error::new(ErrorKind::DuplicateKey {
            key: field.to_owned(),
        })
    }
}
