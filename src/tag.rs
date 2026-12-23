use std::fmt;

use crate::{Error, ErrorKind};

/// The type of an NBT value, as stored in the byte before each payload.
///
/// ```
/// use nbt::{Tag, Value};
///
/// assert_eq!(Value::Int(1).tag(), Tag::Int);
/// assert_eq!(Tag::try_from(10)?, Tag::Compound);
/// assert_eq!(u8::from(Tag::LongArray), 12);
/// assert_eq!(Tag::ByteArray.to_string(), "byte array");
/// # Ok::<(), nbt::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Tag {
    /// Marks the end of a compound, and is the element tag of an untyped empty list.
    End = 0,
    /// A signed 8-bit integer.
    Byte = 1,
    /// A signed 16-bit integer.
    Short = 2,
    /// A signed 32-bit integer.
    Int = 3,
    /// A signed 64-bit integer.
    Long = 4,
    /// A 32-bit float.
    Float = 5,
    /// A 64-bit float.
    Double = 6,
    /// An array of bytes.
    ByteArray = 7,
    /// A string.
    String = 8,
    /// A list of values that all have the same tag.
    List = 9,
    /// A map from string keys to values.
    Compound = 10,
    /// An array of 32-bit integers.
    IntArray = 11,
    /// An array of 64-bit integers.
    LongArray = 12,
}

impl Tag {
    /// Returns the tag's lowercase name, as used in error messages.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Tag::End => "end",
            Tag::Byte => "byte",
            Tag::Short => "short",
            Tag::Int => "int",
            Tag::Long => "long",
            Tag::Float => "float",
            Tag::Double => "double",
            Tag::ByteArray => "byte array",
            Tag::String => "string",
            Tag::List => "list",
            Tag::Compound => "compound",
            Tag::IntArray => "int array",
            Tag::LongArray => "long array",
        }
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl From<Tag> for u8 {
    #[inline]
    fn from(tag: Tag) -> u8 {
        tag as u8
    }
}

impl TryFrom<u8> for Tag {
    type Error = Error;

    /// Converts a tag byte, failing with [`ErrorKind::InvalidTag`] for bytes above 12.
    fn try_from(byte: u8) -> Result<Self, Error> {
        Ok(match byte {
            0 => Tag::End,
            1 => Tag::Byte,
            2 => Tag::Short,
            3 => Tag::Int,
            4 => Tag::Long,
            5 => Tag::Float,
            6 => Tag::Double,
            7 => Tag::ByteArray,
            8 => Tag::String,
            9 => Tag::List,
            10 => Tag::Compound,
            11 => Tag::IntArray,
            12 => Tag::LongArray,
            found => return Err(Error::new(ErrorKind::InvalidTag { found })),
        })
    }
}
