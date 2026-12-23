pub(crate) mod io;
mod mutf8;

use std::borrow::Cow;
use std::io::{Read, Write};

use crate::binary::io::{
    Input, ReadInput, Reader, SliceInput, put_str, put_tag, read_value, write_compound, write_list,
    write_value,
};
use crate::document::sealed::{self, NodeRef};
use crate::error::unexpected_type;
use crate::options::Depth;
use crate::value::discard;
use crate::{DecodeOptions, Document, EncodeOptions, Error, ErrorKind, Result, Tag};

/// A binary NBT encoding.
///
/// NBT data does not identify its own encoding, so it must be chosen when decoding.
///
/// ```
/// # #[cfg(all(feature = "little-endian", feature = "network-little-endian"))]
/// # {
/// use nbt::Encoding;
///
/// let le = nbt::to_vec(&nbt::compound! { "n" => 300 }, Encoding::LittleEndian)?;
/// let net = nbt::to_vec(&nbt::compound! { "n" => 300 }, Encoding::NetworkLittleEndian)?;
/// assert!(net.len() < le.len());
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Encoding {
    /// Java Edition, with big-endian numbers and strings in modified UTF-8.
    ///
    /// Strings are converted to and from UTF-8 automatically. A string that is not valid
    /// UTF-8 is written as raw bytes, and may come back changed if those bytes happen to be
    /// valid modified UTF-8, such as `C0 80`.
    #[cfg(feature = "big-endian")]
    BigEndian,
    /// Bedrock Edition files, with little-endian numbers.
    ///
    /// Strings and keys longer than 32,767 bytes are not written, since the game cannot
    /// read them. Up to 65,535 bytes are accepted when decoding.
    #[cfg(feature = "little-endian")]
    LittleEndian,
    /// Bedrock Edition network protocol, similar to [`LittleEndian`](Self::LittleEndian) but
    /// with varints.
    ///
    /// Ints, longs and list and array lengths are zigzag varints, and string lengths are
    /// unsigned varints.
    #[cfg(feature = "network-little-endian")]
    NetworkLittleEndian,
    /// Java Edition network protocol since 1.20.2, similar to [`BigEndian`](Self::BigEndian)
    /// but without a root name.
    ///
    /// A [`Named`](crate::Named) root decodes with an empty name, and its name is not
    /// written.
    #[cfg(feature = "network-big-endian")]
    NetworkBigEndian,
}

pub(crate) const ENCODE_PREALLOC: usize = 4096;

pub(crate) trait Wire: Sized {
    const BIG: bool;
    const VARINT: bool;
    const ROOT_NAME: bool;
    const MUTF8: bool;

    #[inline]
    fn str_from_wire(bytes: Cow<'_, [u8]>) -> Cow<'_, [u8]> {
        if Self::MUTF8 {
            mutf8::from_wire(bytes)
        } else {
            bytes
        }
    }
}

#[cfg(feature = "big-endian")]
pub(crate) struct Be;

#[cfg(feature = "big-endian")]
impl Wire for Be {
    const BIG: bool = true;
    const VARINT: bool = false;
    const ROOT_NAME: bool = true;
    const MUTF8: bool = true;
}

#[cfg(feature = "little-endian")]
pub(crate) struct Le;

#[cfg(feature = "little-endian")]
impl Wire for Le {
    const BIG: bool = false;
    const VARINT: bool = false;
    const ROOT_NAME: bool = true;
    const MUTF8: bool = false;
}

#[cfg(feature = "network-little-endian")]
pub(crate) struct Net;

#[cfg(feature = "network-little-endian")]
impl Wire for Net {
    const BIG: bool = false;
    const VARINT: bool = true;
    const ROOT_NAME: bool = true;
    const MUTF8: bool = false;
}

#[cfg(feature = "network-big-endian")]
pub(crate) struct NetBe;

#[cfg(feature = "network-big-endian")]
impl Wire for NetBe {
    const BIG: bool = true;
    const VARINT: bool = false;
    const ROOT_NAME: bool = false;
    const MUTF8: bool = true;
}

macro_rules! dispatch {
    ($encoding:expr, $e:ident => $body:expr) => {
        match $encoding {
            #[cfg(feature = "big-endian")]
            Encoding::BigEndian => {
                type $e = $crate::binary::Be;
                $body
            }
            #[cfg(feature = "little-endian")]
            Encoding::LittleEndian => {
                type $e = $crate::binary::Le;
                $body
            }
            #[cfg(feature = "network-little-endian")]
            Encoding::NetworkLittleEndian => {
                type $e = $crate::binary::Net;
                $body
            }
            #[cfg(feature = "network-big-endian")]
            Encoding::NetworkBigEndian => {
                type $e = $crate::binary::NetBe;
                $body
            }
        }
    };
}

#[cfg(any(feature = "facet", feature = "serde"))]
pub(crate) use dispatch;

fn read_document<W: Wire, T: Document, I: Input>(
    input: I,
    options: &DecodeOptions,
    check_end: fn(&I) -> Result<()>,
) -> Result<(T, I)> {
    Reader::read_document(input, options, |r| read_root::<W, T, I>(r, check_end))
}

fn read_root<W: Wire, T: Document, I: Input>(
    r: &mut Reader<I>,
    check_end: fn(&I) -> Result<()>,
) -> Result<T> {
    let tag = r.read_tag()?;
    if tag == Tag::End {
        let root = T::from_root(None)?;
        check_end(r.input())?;
        return Ok(root);
    }
    let name = if W::ROOT_NAME {
        r.read_str::<W>()?
    } else {
        Vec::new()
    };
    if let Some(expected) = <T as sealed::Document>::TAG
        && expected != tag
    {
        return Err(unexpected_type(expected, tag));
    }
    let value = read_value::<W, I>(r, tag, 0)?;
    if let Err(e) = check_end(r.input()) {
        discard(value);
        return Err(e);
    }
    T::from_root(Some((name, value)))
}

fn write_document<W: Wire, T: Document>(
    out: &mut Vec<u8>,
    value: &T,
    max_depth: usize,
) -> Result<()> {
    let Some((name, node)) = value.as_root() else {
        put_tag(out, Tag::End);
        return Ok(());
    };
    put_tag(out, node.tag());
    if W::ROOT_NAME {
        put_str::<W>(out, name)?;
    }
    let depth = Depth::new(max_depth);
    match node {
        NodeRef::Value(v) => write_value::<W>(out, v, depth),
        NodeRef::Compound(c) => write_compound::<W>(out, c, depth),
        NodeRef::List(l) => write_list::<W>(out, l, depth),
    }
}

/// Decodes a single document from `bytes`, failing if any data remains after it.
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
/// - a root tag that does not match `T`
/// - exceeding a [`DecodeOptions`] limit
/// - a compound with a repeated key ([`ErrorKind::DuplicateKey`])
/// - leftover data ([`ErrorKind::TrailingData`])
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "little-endian")]
/// # {
/// use nbt::{Encoding, Value};
///
/// let bytes = nbt::to_vec(&nbt::compound! { "a" => 1 }, Encoding::LittleEndian)?;
/// let value: Value = nbt::from_slice(&bytes, Encoding::LittleEndian)?;
/// assert_eq!(value.get("a"), Some(&Value::Int(1)));
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn from_slice<T: Document>(bytes: &[u8], encoding: Encoding) -> Result<T> {
    from_slice_with(bytes, encoding, &DecodeOptions::new())
}

/// Similar to [`from_slice`], but with custom decode limits.
///
/// # Errors
///
/// Similar to [`from_slice`].
pub fn from_slice_with<T: Document>(
    bytes: &[u8],
    encoding: Encoding,
    options: &DecodeOptions,
) -> Result<T> {
    let input = SliceInput::new(bytes, options.max_bytes());
    let (value, _) =
        dispatch!(encoding, E => read_document::<E, T, _>(input, options, check_trailing))?;
    Ok(value)
}

pub(crate) fn check_trailing(input: &SliceInput<'_>) -> Result<()> {
    if input.is_empty() {
        return Ok(());
    }
    Err(Error::new(ErrorKind::TrailingData).or_offset(input.position()))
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
/// let mut stream = nbt::to_vec(&Value::Int(1), Encoding::BigEndian)?;
/// stream.extend(nbt::to_vec(&Value::Int(2), Encoding::BigEndian)?);
///
/// let mut input = stream.as_slice();
/// let first: Value = nbt::take_from_slice(&mut input, Encoding::BigEndian)?;
/// let second: Value = nbt::take_from_slice(&mut input, Encoding::BigEndian)?;
/// assert_eq!((first, second), (Value::Int(1), Value::Int(2)));
/// assert!(input.is_empty());
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn take_from_slice<T: Document>(bytes: &mut &[u8], encoding: Encoding) -> Result<T> {
    take_from_slice_with(bytes, encoding, &DecodeOptions::new())
}

/// Similar to [`take_from_slice`], but with custom decode limits.
///
/// # Errors
///
/// Similar to [`take_from_slice`].
pub fn take_from_slice_with<T: Document>(
    bytes: &mut &[u8],
    encoding: Encoding,
    options: &DecodeOptions,
) -> Result<T> {
    let input = SliceInput::new(bytes, options.max_bytes());
    let (value, input) =
        dispatch!(encoding, E => read_document::<E, T, _>(input, options, |_| Ok(())))?;
    *bytes = input.rest();
    Ok(value)
}

/// Decodes a single document from `reader`, leaving it positioned at the end of the
/// document.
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
/// - a failing reader ([`ErrorKind::Io`])
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{Encoding, Value};
///
/// let mut stream = nbt::to_vec(&Value::Int(1), Encoding::BigEndian)?;
/// stream.extend(nbt::to_vec(&Value::Int(2), Encoding::BigEndian)?);
///
/// let mut input = stream.as_slice();
/// let first: Value = nbt::from_reader(&mut input, Encoding::BigEndian)?;
/// let second: Value = nbt::from_reader(&mut input, Encoding::BigEndian)?;
/// assert_eq!((first, second), (Value::Int(1), Value::Int(2)));
/// assert!(input.is_empty());
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn from_reader<T: Document>(reader: impl Read, encoding: Encoding) -> Result<T> {
    from_reader_with(reader, encoding, &DecodeOptions::new())
}

/// Similar to [`from_reader`], but with custom decode limits.
///
/// # Errors
///
/// Similar to [`from_reader`].
pub fn from_reader_with<T: Document>(
    reader: impl Read,
    encoding: Encoding,
    options: &DecodeOptions,
) -> Result<T> {
    let input = ReadInput::new(reader, options.max_bytes());
    let (value, _) =
        dispatch!(encoding, E => read_document::<E, T, _>(input, options, |_| Ok(())))?;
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
/// - a string too long for the encoding
/// - a list or array too long for its length prefix
/// - nesting deeper than [`EncodeOptions::DEFAULT_MAX_DEPTH`]
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{Encoding, Value};
///
/// let bytes = nbt::to_vec(&Value::Byte(7), Encoding::BigEndian)?;
/// assert_eq!(bytes, [1, 0, 0, 7]);
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn to_vec<T: Document>(value: &T, encoding: Encoding) -> Result<Vec<u8>> {
    to_vec_with(value, encoding, &EncodeOptions::new())
}

/// Similar to [`to_vec`], but with custom encode limits.
///
/// # Errors
///
/// Similar to [`to_vec`].
pub fn to_vec_with<T: Document>(
    value: &T,
    encoding: Encoding,
    options: &EncodeOptions,
) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(ENCODE_PREALLOC);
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
/// nbt::append_to_vec(&mut out, &Value::Byte(7), Encoding::BigEndian)?;
/// assert_eq!(out, [0xFF, 1, 0, 0, 7]);
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn append_to_vec<T: Document>(out: &mut Vec<u8>, value: &T, encoding: Encoding) -> Result<()> {
    append_to_vec_with(out, value, encoding, &EncodeOptions::new())
}

/// Similar to [`append_to_vec`], but with custom encode limits.
///
/// # Errors
///
/// Similar to [`append_to_vec`].
pub fn append_to_vec_with<T: Document>(
    out: &mut Vec<u8>,
    value: &T,
    encoding: Encoding,
    options: &EncodeOptions,
) -> Result<()> {
    let start = out.len();
    let written = dispatch!(encoding, E => write_document::<E, T>(out, value, options.max_depth_or_default()));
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
pub fn to_writer<T: Document>(writer: impl Write, value: &T, encoding: Encoding) -> Result<()> {
    to_writer_with(writer, value, encoding, &EncodeOptions::new())
}

/// Similar to [`to_writer`], but with custom encode limits.
///
/// # Errors
///
/// Similar to [`to_writer`].
pub fn to_writer_with<T: Document>(
    mut writer: impl Write,
    value: &T,
    encoding: Encoding,
    options: &EncodeOptions,
) -> Result<()> {
    writer.write_all(&to_vec_with(value, encoding, options)?)?;
    Ok(())
}
