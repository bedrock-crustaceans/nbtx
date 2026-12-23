use std::io::{Read, Write};

use ::facet::Facet;

use super::{de, ser};
use crate::binary::io::{ReadInput, SliceInput};
use crate::binary::{check_trailing, dispatch};
use crate::{DecodeOptions, EncodeOptions, Encoding, Result};

/// Decodes a single document from `bytes` into `T`, failing if any data remains after it.
///
/// The root name is discarded unless decoding into [`Named<T>`](crate::Named). A lone
/// `TAG_End` root, as Bedrock sends for a missing document, decodes as `None` into an
/// `Option<T>` and fails for anything else.
///
/// # Errors
///
/// Fails on:
///
/// - malformed input
/// - input that does not match `T`
/// - exceeding a [`DecodeOptions`] limit
/// - a repeated key, or a compound containing both a field's name and its alias
///   ([`ErrorKind::DuplicateKey`](crate::ErrorKind::DuplicateKey))
/// - leftover data ([`ErrorKind::TrailingData`](crate::ErrorKind::TrailingData))
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "little-endian")]
/// # {
/// use nbt::{Encoding, Value};
///
/// let bytes = nbt::facet::to_vec(&nbt::compound! { "a" => 1 }, Encoding::LittleEndian)?;
/// let value: Value = nbt::facet::from_slice(&bytes, Encoding::LittleEndian)?;
/// assert_eq!(value.get("a"), Some(&Value::Int(1)));
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn from_slice<T: Facet<'static>>(bytes: &[u8], encoding: Encoding) -> Result<T> {
    from_slice_with(bytes, encoding, &DecodeOptions::new())
}

/// Similar to [`from_slice`], but with custom limits.
///
/// # Errors
///
/// Similar to [`from_slice`].
pub fn from_slice_with<T: Facet<'static>>(
    bytes: &[u8],
    encoding: Encoding,
    options: &DecodeOptions,
) -> Result<T> {
    let input = SliceInput::new(bytes, options.max_bytes());
    let (value, input) = dispatch!(encoding, E => de::read_document::<E, T, _>(input, options))?;
    check_trailing(&input)?;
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
/// let mut stream = nbt::facet::to_vec(&Value::Int(1), Encoding::BigEndian)?;
/// stream.extend(nbt::facet::to_vec(&Value::Int(2), Encoding::BigEndian)?);
///
/// let mut input = stream.as_slice();
/// let first: Value = nbt::facet::take_from_slice(&mut input, Encoding::BigEndian)?;
/// let second: Value = nbt::facet::take_from_slice(&mut input, Encoding::BigEndian)?;
/// assert_eq!((first, second), (Value::Int(1), Value::Int(2)));
/// assert!(input.is_empty());
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn take_from_slice<T: Facet<'static>>(bytes: &mut &[u8], encoding: Encoding) -> Result<T> {
    take_from_slice_with(bytes, encoding, &DecodeOptions::new())
}

/// Similar to [`take_from_slice`], but with custom limits.
///
/// # Errors
///
/// Similar to [`take_from_slice`].
pub fn take_from_slice_with<T: Facet<'static>>(
    bytes: &mut &[u8],
    encoding: Encoding,
    options: &DecodeOptions,
) -> Result<T> {
    let input = SliceInput::new(bytes, options.max_bytes());
    let (value, input) = dispatch!(encoding, E => de::read_document::<E, T, _>(input, options))?;
    *bytes = input.rest();
    Ok(value)
}

/// Decodes a single document from `reader` into `T`, leaving it positioned at the end of
/// the document.
///
/// Documents written back to back can be read with repeated calls. The reader is read in
/// small pieces, so unbuffered sources like files should be wrapped in a
/// [`BufReader`](std::io::BufReader). The root is handled the same way as in
/// [`from_slice`].
///
/// # Errors
///
/// Similar to [`from_slice`], but leftover data is not an error. Also fails on:
///
/// - a failing reader ([`ErrorKind::Io`](crate::ErrorKind::Io))
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{Encoding, Value};
///
/// let mut stream = nbt::facet::to_vec(&Value::Int(1), Encoding::BigEndian)?;
/// stream.extend(nbt::facet::to_vec(&Value::Int(2), Encoding::BigEndian)?);
///
/// let mut input = stream.as_slice();
/// let first: Value = nbt::facet::from_reader(&mut input, Encoding::BigEndian)?;
/// let second: Value = nbt::facet::from_reader(&mut input, Encoding::BigEndian)?;
/// assert_eq!((first, second), (Value::Int(1), Value::Int(2)));
/// assert!(input.is_empty());
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn from_reader<T: Facet<'static>>(reader: impl Read, encoding: Encoding) -> Result<T> {
    from_reader_with(reader, encoding, &DecodeOptions::new())
}

/// Similar to [`from_reader`], but with custom limits.
///
/// # Errors
///
/// Similar to [`from_reader`].
pub fn from_reader_with<T: Facet<'static>>(
    reader: impl Read,
    encoding: Encoding,
    options: &DecodeOptions,
) -> Result<T> {
    let input = ReadInput::new(reader, options.max_bytes());
    let (value, _) = dispatch!(encoding, E => de::read_document::<E, T, _>(input, options))?;
    Ok(value)
}

/// Encodes `value` as a single document.
///
/// The root name is empty unless `value` is a [`Named<T>`](crate::Named), and a `None`
/// root is written as a lone `TAG_End`.
///
/// # Errors
///
/// Fails on:
///
/// - a type with no NBT equivalent
/// - an enum without `nbt::variant_as`
/// - a string too long for the encoding
/// - a list whose elements have different tags
/// - nesting deeper than [`EncodeOptions::DEFAULT_MAX_DEPTH`]
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{Encoding, Value};
///
/// let bytes = nbt::facet::to_vec(&Value::Byte(7), Encoding::BigEndian)?;
/// assert_eq!(bytes, [1, 0, 0, 7]);
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn to_vec<'f, T: Facet<'f> + ?Sized>(value: &T, encoding: Encoding) -> Result<Vec<u8>> {
    to_vec_with(value, encoding, &EncodeOptions::new())
}

/// Similar to [`to_vec`], but with custom limits.
///
/// # Errors
///
/// Similar to [`to_vec`].
pub fn to_vec_with<'f, T: Facet<'f> + ?Sized>(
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
/// nbt::facet::append_to_vec(&mut out, &Value::Byte(7), Encoding::BigEndian)?;
/// assert_eq!(out, [0xFF, 1, 0, 0, 7]);
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn append_to_vec<'f, T: Facet<'f> + ?Sized>(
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
pub fn append_to_vec_with<'f, T: Facet<'f> + ?Sized>(
    out: &mut Vec<u8>,
    value: &T,
    encoding: Encoding,
    options: &EncodeOptions,
) -> Result<()> {
    let start = out.len();
    let written = dispatch!(encoding, E => ser::write_document::<E>(out, facet_reflect::Peek::new(value), options.max_depth_or_default()));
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
/// Similar to [`to_vec`], but also fails on a failing writer
/// ([`ErrorKind::Io`](crate::ErrorKind::Io)).
pub fn to_writer<'f, T: Facet<'f> + ?Sized>(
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
pub fn to_writer_with<'f, T: Facet<'f> + ?Sized>(
    mut writer: impl Write,
    value: &T,
    encoding: Encoding,
    options: &EncodeOptions,
) -> Result<()> {
    writer.write_all(&to_vec_with(value, encoding, options)?)?;
    Ok(())
}
