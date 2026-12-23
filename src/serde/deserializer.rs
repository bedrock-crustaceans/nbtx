use std::io::Read;

use serde::de::{self, Visitor};

use super::deserialize_methods;
use super::read::{self, State};
use crate::binary::io::{ReadInput, SliceInput};
use crate::binary::{check_trailing, dispatch};
use crate::{DecodeOptions, Encoding, Error, Result};

/// A serde deserializer that decodes NBT documents from a slice or a reader.
///
/// Each value deserialized through `&mut Deserializer` reads a whole document, including
/// its root tag and name, following the same rules as [`from_slice`](super::from_slice)
/// for root names, [`Named`](crate::Named), a lone `TAG_End` root,
/// [repeated keys](super#repeated-keys) and [borrowing](super#borrowing). It is meant for
/// places where serde needs a deserializer instead of a function, such as a
/// `DeserializeSeed`, `serde_path_to_error`, or reading several documents in a row.
///
/// The [`DecodeOptions`] limits apply to everything the deserializer reads, across all
/// documents. After an error the input is left wherever decoding stopped, and a new
/// deserializer should be used instead of reading further.
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "little-endian")]
/// # {
/// use nbt::Encoding;
/// use nbt::serde::Deserializer;
/// use serde::Deserialize;
///
/// #[derive(Deserialize, Debug, PartialEq)]
/// struct Player<'a> {
///     name: &'a str,
///     level: i32,
/// }
///
/// let bytes = nbt::to_vec(
///     &nbt::compound! { "name" => "Steve", "level" => 30 },
///     Encoding::LittleEndian,
/// )?;
/// let mut de = Deserializer::from_slice(&bytes, Encoding::LittleEndian);
/// let player = Player::deserialize(&mut de)?;
/// de.end()?;
/// assert_eq!(player, Player { name: "Steve", level: 30 });
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub struct Deserializer<R> {
    s: State<R>,
    encoding: Encoding,
}

impl<'de> Deserializer<SliceInput<'de>> {
    /// Creates a deserializer reading from `bytes`, with the same limits as
    /// [`from_slice`](super::from_slice).
    pub fn from_slice(bytes: &'de [u8], encoding: Encoding) -> Self {
        Self::from_slice_with(bytes, encoding, &DecodeOptions::new())
    }

    /// Creates a deserializer reading from `bytes`, with custom limits.
    pub fn from_slice_with(bytes: &'de [u8], encoding: Encoding, options: &DecodeOptions) -> Self {
        Deserializer {
            s: State::new(SliceInput::new(bytes, options.max_bytes()), options),
            encoding,
        }
    }

    /// Checks that the whole input has been read, as [`from_slice`](super::from_slice)
    /// does after its document.
    ///
    /// # Errors
    ///
    /// Fails with [`ErrorKind::TrailingData`](crate::ErrorKind::TrailingData) if any data
    /// remains.
    ///
    /// # Examples
    ///
    /// ```
    /// # #[cfg(feature = "big-endian")]
    /// # {
    /// use nbt::Encoding;
    /// use nbt::serde::Deserializer;
    /// use serde::Deserialize;
    ///
    /// let mut bytes = nbt::serde::to_vec(&1i32, Encoding::BigEndian)?;
    /// bytes.extend(nbt::serde::to_vec(&"two", Encoding::BigEndian)?);
    ///
    /// let mut de = Deserializer::from_slice(&bytes, Encoding::BigEndian);
    /// assert_eq!(i32::deserialize(&mut de)?, 1);
    /// assert!(de.end().is_err());
    /// assert_eq!(<&str>::deserialize(&mut de)?, "two");
    /// de.end()?;
    /// # }
    /// # Ok::<(), nbt::Error>(())
    /// ```
    pub fn end(&self) -> Result<()> {
        check_trailing(self.s.input())
    }

    pub(super) fn rest(&self) -> &'de [u8] {
        self.s.input().rest()
    }

    /// Returns the number of bytes read so far.
    pub fn byte_offset(&self) -> u64 {
        self.s.position()
    }
}

impl<R: Read> Deserializer<ReadInput<R>> {
    /// Creates a deserializer reading from `reader`, with the same limits as
    /// [`from_reader`](super::from_reader).
    ///
    /// Each document is read up to its end, leaving the reader positioned after the last
    /// one read. Nothing can be borrowed.
    ///
    /// # Examples
    ///
    /// ```
    /// # #[cfg(feature = "network-little-endian")]
    /// # {
    /// use nbt::Encoding;
    /// use nbt::serde::Deserializer;
    /// use serde::Deserialize;
    ///
    /// let mut stream = nbt::serde::to_vec(&1i64, Encoding::NetworkLittleEndian)?;
    /// stream.extend(nbt::serde::to_vec(&2i64, Encoding::NetworkLittleEndian)?);
    ///
    /// let mut de = Deserializer::from_reader(stream.as_slice(), Encoding::NetworkLittleEndian);
    /// let pair = (i64::deserialize(&mut de)?, i64::deserialize(&mut de)?);
    /// assert_eq!(pair, (1, 2));
    /// assert!(de.into_inner().is_empty());
    /// # }
    /// # Ok::<(), nbt::Error>(())
    /// ```
    pub fn from_reader(reader: R, encoding: Encoding) -> Self {
        Self::from_reader_with(reader, encoding, &DecodeOptions::new())
    }

    /// Creates a deserializer reading from `reader`, with custom limits.
    pub fn from_reader_with(reader: R, encoding: Encoding, options: &DecodeOptions) -> Self {
        Deserializer {
            s: State::new(ReadInput::new(reader, options.max_bytes()), options),
            encoding,
        }
    }

    /// Returns the number of bytes read so far.
    pub fn byte_offset(&self) -> u64 {
        self.s.position()
    }

    /// Returns the inner reader of the deserializer.
    pub fn into_inner(self) -> R {
        self.s.into_input().into_inner()
    }
}

macro_rules! forward_document {
    ($($method:ident($($arg:ident: $t:ty),*);)*) => {$(
        fn $method<V: Visitor<'de>>(self, $($arg: $t,)* visitor: V) -> Result<V::Value> {
            dispatch!(self.encoding, E => read::document::<E, _, _>(&mut self.s, |root| {
                de::Deserializer::$method(root, $($arg,)* visitor)
            }))
        }
    )*};
}

macro_rules! impl_deserializer {
    ([$($generics:tt)*] $input:ty) => {
        impl<$($generics)*> de::Deserializer<'de> for &mut Deserializer<$input> {
            type Error = Error;

            deserialize_methods!(forward_document);

            forward_document! {
                deserialize_option();
                deserialize_newtype_struct(name: &'static str);
                deserialize_struct(name: &'static str, fields: &'static [&'static str]);
            }

            fn is_human_readable(&self) -> bool {
                false
            }
        }
    };
}

impl_deserializer!(['de] SliceInput<'de>);
impl_deserializer!(['de, R: Read] ReadInput<R>);
