use std::borrow::Cow;
use std::io::Read;
use std::slice;

use bstr::BString;

use crate::binary::{Wire, mutf8};
use crate::compound::{self, SMALL_MAX};
use crate::error::{duplicate_key, unexpected_end};
use crate::options::{Budget, Depth, ENTRY_OVERHEAD};
use crate::split::{Container, ContainerRef, Leaf, LeafList, LeafTag, Split, TagKind};
use crate::value::{discard, drop_iterative};
use crate::{Compound, DecodeOptions, Error, ErrorKind, Key, List, Tag, Value};

#[cfg(any(feature = "facet", feature = "serde"))]
mod keys;
#[cfg(any(feature = "facet", feature = "serde"))]
mod typed;
#[cfg(any(feature = "facet", feature = "serde"))]
pub(crate) use keys::{KeySet, Keys};
#[cfg(any(feature = "facet", feature = "serde"))]
use typed::Skipping;

pub(crate) const MAX_STRING_LEN: usize = u16::MAX as usize;
const MAX_BEDROCK_STRING_LEN: usize = i16::MAX as usize;

const MAX_VARINT_STRING_LEN: usize = u32::MAX as usize;

const MAX_LIST_LEN: usize = i32::MAX as usize;

const STREAM_PREALLOC: usize = 4096;

const STREAM_CHUNK: usize = 1 << 16;

#[cfg(any(feature = "facet", feature = "serde"))]
pub(crate) const fn key_copy_cost(len: usize) -> usize {
    ENTRY_OVERHEAD + len
}

fn eof() -> Error {
    Error::new(ErrorKind::UnexpectedEof)
}

pub(crate) trait Input {
    fn position(&self) -> u64;

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], Error>;

    fn read_vec(&mut self, len: usize) -> Result<Vec<u8>, Error>;

    fn read_with<T>(&mut self, len: usize, f: impl FnOnce(&[u8]) -> T) -> Result<T, Error>;

    fn ensure(&self, len: usize) -> Result<(), Error>;

    fn prealloc(&self, len: usize) -> usize;

    #[inline]
    fn take_varu64(&mut self, _: usize) -> Option<u64> {
        None
    }

    #[cfg(any(feature = "facet", feature = "serde"))]
    fn skip(&mut self, len: usize) -> Result<(), Error>;
}

/// Slice input for a [`Deserializer`](crate::serde::Deserializer), from which strings and
/// byte arrays can be borrowed.
pub struct SliceInput<'a> {
    data: &'a [u8],
    pos: usize,
    limit: usize,
    max_bytes: usize,
}

impl<'a> SliceInput<'a> {
    pub(crate) fn new(data: &'a [u8], max_bytes: usize) -> Self {
        SliceInput {
            data,
            pos: 0,
            limit: data.len().min(max_bytes),
            max_bytes,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.pos == self.data.len()
    }

    pub(crate) fn rest(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }

    fn short(&self, len: usize) -> Error {
        if self.pos.saturating_add(len) > self.data.len() {
            eof()
        } else {
            Error::new(ErrorKind::MaxBytesExceeded {
                max: self.max_bytes,
            })
        }
    }

    #[inline]
    fn take(&mut self, len: usize) -> Result<&'a [u8], Error> {
        if len > self.limit - self.pos {
            return Err(self.short(len));
        }
        let bytes = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(bytes)
    }
}

impl Input for SliceInput<'_> {
    fn position(&self) -> u64 {
        self.pos as u64
    }

    #[inline]
    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn read_vec(&mut self, len: usize) -> Result<Vec<u8>, Error> {
        Ok(self.take(len)?.to_vec())
    }

    fn read_with<T>(&mut self, len: usize, f: impl FnOnce(&[u8]) -> T) -> Result<T, Error> {
        Ok(f(self.take(len)?))
    }

    fn ensure(&self, len: usize) -> Result<(), Error> {
        if len > self.limit - self.pos {
            return Err(self.short(len));
        }
        Ok(())
    }

    fn prealloc(&self, len: usize) -> usize {
        len
    }

    #[inline]
    fn take_varu64(&mut self, max_len: usize) -> Option<u64> {
        let rest = &self.data[self.pos..self.limit];
        let mut out = 0u64;
        for (i, &byte) in rest.iter().take(max_len).enumerate() {
            let bits = u64::from(byte & 0x7F);
            let shift = 7 * i as u32;
            out |= bits << shift;
            if byte & 0x80 == 0 {
                if i == max_len - 1 && (bits << shift) >> shift != bits {
                    return None;
                }
                self.pos += i + 1;
                return Some(out);
            }
        }
        None
    }

    #[cfg(any(feature = "facet", feature = "serde"))]
    fn skip(&mut self, len: usize) -> Result<(), Error> {
        self.take(len).map(drop)
    }
}

/// Reader input for a [`Deserializer`](crate::serde::Deserializer), reading no further
/// than the end of each document.
pub struct ReadInput<R> {
    reader: R,
    pos: u64,
    left: usize,
    max_bytes: usize,
}

impl<R: Read> ReadInput<R> {
    pub(crate) fn new(reader: R, max_bytes: usize) -> Self {
        ReadInput {
            reader,
            pos: 0,
            left: max_bytes,
            max_bytes,
        }
    }

    #[cfg(feature = "serde")]
    pub(crate) fn into_inner(self) -> R {
        self.reader
    }
}

impl<R: Read> Input for ReadInput<R> {
    fn position(&self) -> u64 {
        self.pos
    }

    #[inline]
    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.ensure(N)?;
        let mut out = [0; N];
        self.reader.read_exact(&mut out)?;
        self.left -= N;
        self.pos += N as u64;
        Ok(out)
    }

    fn read_vec(&mut self, len: usize) -> Result<Vec<u8>, Error> {
        self.ensure(len)?;
        let mut out = Vec::with_capacity(len.min(STREAM_CHUNK));
        (&mut self.reader).take(len as u64).read_to_end(&mut out)?;
        if out.len() != len {
            return Err(eof());
        }
        self.left -= len;
        self.pos += len as u64;
        Ok(out)
    }

    fn read_with<T>(&mut self, len: usize, f: impl FnOnce(&[u8]) -> T) -> Result<T, Error> {
        if len <= 64 {
            self.ensure(len)?;
            let mut buf = [0; 64];
            self.reader.read_exact(&mut buf[..len])?;
            self.left -= len;
            self.pos += len as u64;
            return Ok(f(&buf[..len]));
        }
        Ok(f(&self.read_vec(len)?))
    }

    fn ensure(&self, len: usize) -> Result<(), Error> {
        if len > self.left {
            return Err(Error::new(ErrorKind::MaxBytesExceeded {
                max: self.max_bytes,
            }));
        }
        Ok(())
    }

    fn prealloc(&self, len: usize) -> usize {
        len.min(STREAM_PREALLOC)
    }

    #[cfg(any(feature = "facet", feature = "serde"))]
    fn skip(&mut self, len: usize) -> Result<(), Error> {
        self.ensure(len)?;
        let skipped = std::io::copy(
            &mut (&mut self.reader).take(len as u64),
            &mut std::io::sink(),
        )?;
        if skipped != len as u64 {
            return Err(eof());
        }
        self.left -= len;
        self.pos += skipped;
        Ok(())
    }
}

#[cfg(feature = "serde")]
pub(crate) trait Borrowing<'de>: Input {
    fn read_cow(&mut self, len: usize) -> Result<Cow<'de, [u8]>, Error>;
}

#[cfg(feature = "serde")]
impl<'de> Borrowing<'de> for SliceInput<'de> {
    fn read_cow(&mut self, len: usize) -> Result<Cow<'de, [u8]>, Error> {
        self.take(len).map(Cow::Borrowed)
    }
}

#[cfg(feature = "serde")]
impl<'de, R: Read> Borrowing<'de> for ReadInput<R> {
    fn read_cow(&mut self, len: usize) -> Result<Cow<'de, [u8]>, Error> {
        self.read_vec(len).map(Cow::Owned)
    }
}

#[cfg(feature = "serde")]
impl<'de, I: Borrowing<'de>> Reader<I> {
    pub(crate) fn read_str_cow<W: Wire>(&mut self) -> Result<Cow<'de, [u8]>, Error> {
        let len = self.read_str_len::<W>()?;
        self.charge(len)?;
        Ok(W::str_from_wire(self.input.read_cow(len)?))
    }

    pub(crate) fn read_bytes_cow(&mut self, len: usize) -> Result<Cow<'de, [u8]>, Error> {
        self.charge(len)?;
        self.input.read_cow(len)
    }
}

pub(crate) trait Num: Copy {
    const SIZE: usize;

    fn read_fixed<I: Input>(input: &mut I, big: bool) -> Result<Self, Error>;

    fn decode_fixed(bytes: &[u8], big: bool) -> Vec<Self>;

    fn put_fixed(self, out: &mut Vec<u8>, big: bool);

    fn store_many(items: &[Self], dst: &mut [u8], big: bool);

    #[inline]
    fn read<W: Wire, I: Input>(r: &mut Reader<I>) -> Result<Self, Error> {
        Self::read_fixed(&mut r.input, W::BIG)
    }

    #[inline]
    fn read_many<W: Wire, I: Input>(r: &mut Reader<I>, len: usize) -> Result<Vec<Self>, Error> {
        read_fixed_many::<W, Self, I>(r, len)
    }

    #[cfg(any(feature = "facet", feature = "serde"))]
    #[inline]
    fn skip_many<W: Wire, I: Input>(r: &mut Reader<I>, len: usize) -> Result<(), Error> {
        r.input.skip(len.checked_mul(Self::SIZE).ok_or_else(eof)?)
    }

    #[inline]
    fn put<W: Wire>(self, out: &mut Vec<u8>) {
        self.put_fixed(out, W::BIG);
    }

    #[inline]
    fn put_many<W: Wire>(items: &[Self], out: &mut Vec<u8>) {
        put_fixed_many::<W, Self>(items, out);
    }
}

pub(crate) trait VarNum: Num {
    fn read_varint<I: Input>(r: &mut Reader<I>) -> Result<Self, Error>;

    fn put_varint(self, out: &mut Vec<u8>);
}

fn read_fixed_many<W: Wire, T: Num, I: Input>(
    r: &mut Reader<I>,
    len: usize,
) -> Result<Vec<T>, Error> {
    r.charge_n(len, T::SIZE)?;
    let bytes = len.checked_mul(T::SIZE).ok_or_else(eof)?;
    r.input.read_with(bytes, |b| T::decode_fixed(b, W::BIG))
}

fn read_varint_many<T: VarNum, I: Input>(r: &mut Reader<I>, len: usize) -> Result<Vec<T>, Error> {
    r.charge_n(len, T::SIZE)?;
    r.input.ensure(len)?;
    let mut out = Vec::with_capacity(r.prealloc(len));
    for _ in 0..len {
        out.push(T::read_varint(r)?);
    }
    Ok(out)
}

fn put_fixed_many<W: Wire, T: Num>(items: &[T], out: &mut Vec<u8>) {
    const BUF: usize = 1024;
    let mut buf = [0u8; BUF];
    out.reserve(items.len() * T::SIZE);
    for part in items.chunks(BUF / T::SIZE) {
        let bytes = &mut buf[..part.len() * T::SIZE];
        T::store_many(part, bytes, W::BIG);
        out.extend_from_slice(bytes);
    }
}

macro_rules! fixed_width {
    ($t:ty) => {
        const SIZE: usize = size_of::<$t>();

        #[inline]
        fn read_fixed<I: Input>(input: &mut I, big: bool) -> Result<Self, Error> {
            let bytes = input.read_array::<{ size_of::<$t>() }>()?;
            Ok(if big {
                <$t>::from_be_bytes(bytes)
            } else {
                <$t>::from_le_bytes(bytes)
            })
        }

        #[inline]
        fn decode_fixed(bytes: &[u8], big: bool) -> Vec<Self> {
            let (chunks, _) = bytes.as_chunks::<{ size_of::<$t>() }>();
            if big {
                chunks.iter().map(|&c| <$t>::from_be_bytes(c)).collect()
            } else {
                chunks.iter().map(|&c| <$t>::from_le_bytes(c)).collect()
            }
        }

        #[inline]
        fn store_many(items: &[Self], dst: &mut [u8], big: bool) {
            let (chunks, _) = dst.as_chunks_mut::<{ size_of::<$t>() }>();
            for (dst, v) in chunks.iter_mut().zip(items) {
                *dst = if big {
                    v.to_be_bytes()
                } else {
                    v.to_le_bytes()
                };
            }
        }

        #[inline]
        fn put_fixed(self, out: &mut Vec<u8>, big: bool) {
            if big {
                out.extend_from_slice(&self.to_be_bytes());
            } else {
                out.extend_from_slice(&self.to_le_bytes());
            }
        }
    };
}

macro_rules! varint_on_wire {
    () => {
        #[inline]
        fn read<W: Wire, I: Input>(r: &mut Reader<I>) -> Result<Self, Error> {
            if W::VARINT {
                Self::read_varint(r)
            } else {
                Self::read_fixed(&mut r.input, W::BIG)
            }
        }

        #[inline]
        fn read_many<W: Wire, I: Input>(r: &mut Reader<I>, len: usize) -> Result<Vec<Self>, Error> {
            if W::VARINT {
                read_varint_many::<Self, I>(r, len)
            } else {
                read_fixed_many::<W, Self, I>(r, len)
            }
        }

        #[cfg(any(feature = "facet", feature = "serde"))]
        #[inline]
        fn skip_many<W: Wire, I: Input>(r: &mut Reader<I>, len: usize) -> Result<(), Error> {
            if !W::VARINT {
                return r.input.skip(len.checked_mul(Self::SIZE).ok_or_else(eof)?);
            }
            for _ in 0..len {
                Self::read_varint(r)?;
            }
            Ok(())
        }

        #[inline]
        fn put<W: Wire>(self, out: &mut Vec<u8>) {
            if W::VARINT {
                self.put_varint(out);
            } else {
                self.put_fixed(out, W::BIG);
            }
        }

        #[inline]
        fn put_many<W: Wire>(items: &[Self], out: &mut Vec<u8>) {
            if W::VARINT {
                for &v in items {
                    v.put_varint(out);
                }
            } else {
                put_fixed_many::<W, Self>(items, out);
            }
        }
    };
}

impl Num for i8 {
    fixed_width!(i8);
}

impl Num for i16 {
    fixed_width!(i16);
}

impl Num for f32 {
    fixed_width!(f32);
}

impl Num for f64 {
    fixed_width!(f64);
}

impl Num for i32 {
    fixed_width!(i32);
    varint_on_wire!();
}

impl Num for i64 {
    fixed_width!(i64);
    varint_on_wire!();
}

impl VarNum for i32 {
    #[inline]
    fn read_varint<I: Input>(r: &mut Reader<I>) -> Result<Self, Error> {
        let n = u32::try_from(r.read_varu64(5)?)
            .map_err(|_| Error::new(ErrorKind::InvalidVarint { max_len: 5 }))?;
        Ok((n >> 1).cast_signed() ^ -(n & 1).cast_signed())
    }

    #[inline]
    fn put_varint(self, out: &mut Vec<u8>) {
        put_varu64(out, u64::from(((self << 1) ^ (self >> 31)).cast_unsigned()));
    }
}

impl VarNum for i64 {
    #[inline]
    fn read_varint<I: Input>(r: &mut Reader<I>) -> Result<Self, Error> {
        let n = r.read_varu64(10)?;
        Ok((n >> 1).cast_signed() ^ -(n & 1).cast_signed())
    }

    #[inline]
    fn put_varint(self, out: &mut Vec<u8>) {
        put_varu64(out, ((self << 1) ^ (self >> 63)).cast_unsigned());
    }
}

fn min_payload<W: Wire>(tag: Tag) -> usize {
    match tag {
        Tag::End => 0,
        Tag::Byte | Tag::Compound => 1,
        Tag::Int | Tag::Long | Tag::ByteArray | Tag::String | Tag::IntArray | Tag::LongArray
            if W::VARINT =>
        {
            1
        }
        Tag::List if W::VARINT => 2,
        Tag::Short | Tag::String => 2,
        Tag::Int | Tag::Float | Tag::ByteArray | Tag::IntArray | Tag::LongArray => 4,
        Tag::List => 5,
        Tag::Long | Tag::Double => 8,
    }
}

pub(crate) struct Reader<I> {
    pub(crate) input: I,
    budget: Budget,
    depth: Depth,
    #[cfg(any(feature = "facet", feature = "serde"))]
    pub(crate) keys: Keys,
    #[cfg(any(feature = "facet", feature = "serde"))]
    skipping: Vec<Skipping>,
    #[cfg(feature = "facet")]
    key: Vec<u8>,
    pending: Vec<(Key, Value)>,
}

impl<I: Input> Reader<I> {
    pub(crate) fn new(input: I, options: &DecodeOptions) -> Self {
        Reader {
            input,
            budget: Budget::new(options),
            depth: Depth::new(options.max_depth_or_default()),
            #[cfg(any(feature = "facet", feature = "serde"))]
            keys: Keys::default(),
            #[cfg(any(feature = "facet", feature = "serde"))]
            skipping: Vec::new(),
            #[cfg(feature = "facet")]
            key: Vec::new(),
            pending: Vec::new(),
        }
    }

    pub(crate) fn position(&self) -> u64 {
        self.input.position()
    }

    pub(crate) fn input(&self) -> &I {
        &self.input
    }

    pub(crate) fn read_document<T>(
        input: I,
        options: &DecodeOptions,
        read_root: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<(T, I), Error> {
        let mut r = Reader::new(input, options);
        match read_root(&mut r) {
            Ok(value) => Ok((value, r.input)),
            Err(e) => Err(e.or_offset(r.position())),
        }
    }

    fn admit_key(&mut self, present: bool, key: &[u8], at: u64) -> Result<(), Error> {
        if present {
            self.repeated_key(key, at)
        } else {
            self.charge(ENTRY_OVERHEAD + size_of::<Value>())
        }
    }

    pub(crate) fn repeated_key(&self, key: &[u8], at: u64) -> Result<(), Error> {
        if self.budget.allows_duplicate_keys() {
            Ok(())
        } else {
            Err(duplicate_key(key).or_offset(at))
        }
    }

    #[inline]
    pub(crate) fn enter(&self, depth: usize) -> Result<(), Error> {
        self.depth.enter(depth)
    }

    #[inline]
    pub(crate) fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        self.budget.charge(bytes)
    }

    #[inline]
    pub(crate) fn charge_n(&mut self, len: usize, size: usize) -> Result<(), Error> {
        self.budget.charge(len.saturating_mul(size))
    }

    #[inline]
    pub(crate) fn read_u8(&mut self) -> Result<u8, Error> {
        Ok(self.input.read_array::<1>()?[0])
    }

    pub(crate) fn read_tag(&mut self) -> Result<Tag, Error> {
        let pos = self.position();
        let byte = self.read_u8()?;
        Tag::try_from(byte).map_err(|e| e.or_offset(pos))
    }

    #[inline]
    pub(crate) fn read_num<W: Wire, T: Num>(&mut self) -> Result<T, Error> {
        T::read::<W, I>(self)
    }

    #[inline]
    fn read_varu64(&mut self, max_len: usize) -> Result<u64, Error> {
        match self.input.take_varu64(max_len) {
            Some(value) => Ok(value),
            None => self.read_varu64_bytewise(max_len),
        }
    }

    #[inline(never)]
    fn read_varu64_bytewise(&mut self, max_len: usize) -> Result<u64, Error> {
        let mut out = 0u64;
        for i in 0..max_len {
            let byte = self.read_u8()?;
            let bits = u64::from(byte & 0x7F);
            let shift = 7 * i as u32;
            if i == max_len - 1 && (byte & 0x80 != 0 || (bits << shift) >> shift != bits) {
                break;
            }
            out |= bits << shift;
            if byte & 0x80 == 0 {
                return Ok(out);
            }
        }
        Err(Error::new(ErrorKind::InvalidVarint { max_len }))
    }

    pub(crate) fn read_len<W: Wire>(&mut self, tag: Tag) -> Result<usize, Error> {
        let len: i32 = self.read_num::<W, i32>()?;
        let len =
            usize::try_from(len).map_err(|_| Error::new(ErrorKind::NegativeLength { len }))?;
        self.input
            .ensure(len.saturating_mul(min_payload::<W>(tag)))?;
        Ok(len)
    }

    pub(crate) fn prealloc(&self, len: usize) -> usize {
        self.input.prealloc(len)
    }

    fn read_str_len<W: Wire>(&mut self) -> Result<usize, Error> {
        if W::VARINT {
            let len = u32::try_from(self.read_varu64(5)?)
                .map_err(|_| Error::new(ErrorKind::InvalidVarint { max_len: 5 }))?;
            return Ok(usize::try_from(len).unwrap_or(usize::MAX));
        }
        Ok(usize::from(self.read_num::<W, i16>()?.cast_unsigned()))
    }

    pub(crate) fn read_str<W: Wire>(&mut self) -> Result<Vec<u8>, Error> {
        let len = self.read_str_len::<W>()?;
        self.charge(len)?;
        let bytes = self.input.read_vec(len)?;
        Ok(W::str_from_wire(Cow::Owned(bytes)).into_owned())
    }

    pub(crate) fn read_name<W: Wire>(&mut self) -> Result<Key, Error> {
        let len = self.read_str_len::<W>()?;
        self.charge(len)?;
        self.input.read_with(len, |bytes| {
            Key::from(W::str_from_wire(Cow::Borrowed(bytes)))
        })
    }

    #[cfg(feature = "facet")]
    pub(crate) fn read_key<W: Wire>(&mut self) -> Result<Vec<u8>, Error> {
        let len = self.read_str_len::<W>()?;
        self.charge(len)?;
        let mut key = std::mem::take(&mut self.key);
        key.clear();
        self.input
            .read_with(len, |bytes| key.extend_from_slice(bytes))?;
        Ok(W::str_from_wire(Cow::Owned(key)).into_owned())
    }

    #[cfg(feature = "facet")]
    pub(crate) fn reuse_key(&mut self, key: Vec<u8>) {
        self.key = key;
    }

    pub(crate) fn read_nums<W: Wire, T: Num>(&mut self, len: usize) -> Result<Vec<T>, Error> {
        T::read_many::<W, I>(self, len)
    }

    pub(crate) fn read_bytes(&mut self, len: usize) -> Result<Vec<u8>, Error> {
        self.charge(len)?;
        self.input.read_vec(len)
    }

    pub(crate) fn read_byte_array<W: Wire>(&mut self) -> Result<Vec<u8>, Error> {
        let len = self.read_len::<W>(Tag::Byte)?;
        self.read_bytes(len)
    }

    pub(crate) fn read_int_array<W: Wire>(&mut self) -> Result<Vec<i32>, Error> {
        let len = self.read_len::<W>(Tag::Int)?;
        self.read_nums::<W, i32>(len)
    }

    pub(crate) fn read_long_array<W: Wire>(&mut self) -> Result<Vec<i64>, Error> {
        let len = self.read_len::<W>(Tag::Long)?;
        self.read_nums::<W, i64>(len)
    }
}

#[inline]
fn put_varu64(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

pub(crate) fn string_too_long(len: usize, max: usize) -> Error {
    Error::new(ErrorKind::StringTooLong { len, max })
}

#[inline]
pub(crate) fn put_num<W: Wire, T: Num>(out: &mut Vec<u8>, v: T) {
    v.put::<W>(out);
}

#[inline]
pub(crate) fn put_tag(out: &mut Vec<u8>, tag: Tag) {
    out.push(tag.into());
}

pub(crate) fn put_len<W: Wire>(out: &mut Vec<u8>, len: usize) -> Result<(), Error> {
    let len = i32::try_from(len).map_err(|_| {
        Error::new(ErrorKind::ListTooLong {
            len,
            max: MAX_LIST_LEN,
        })
    })?;
    put_num::<W, i32>(out, len);
    Ok(())
}

pub(crate) fn put_str<W: Wire>(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), Error> {
    if W::MUTF8 {
        mutf8::put_str(out, bytes)
    } else {
        put_raw_str::<W>(out, bytes)
    }
}

#[inline]
fn put_raw_str<W: Wire>(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), Error> {
    let len = bytes.len();
    if W::VARINT {
        let len = u32::try_from(len).map_err(|_| string_too_long(len, MAX_VARINT_STRING_LEN))?;
        put_varu64(out, u64::from(len));
    } else {
        let len = i16::try_from(len).map_err(|_| string_too_long(len, MAX_BEDROCK_STRING_LEN))?;
        put_num::<W, i16>(out, len);
    }
    out.extend_from_slice(bytes);
    Ok(())
}

pub(crate) fn put_nums<W: Wire, T: Num>(out: &mut Vec<u8>, items: &[T]) {
    T::put_many::<W>(items, out);
}

pub(crate) fn put_byte_array<W: Wire>(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), Error> {
    put_len::<W>(out, bytes.len())?;
    out.extend_from_slice(bytes);
    Ok(())
}

pub(crate) fn put_num_array<W: Wire, T: Num>(out: &mut Vec<u8>, items: &[T]) -> Result<(), Error> {
    put_len::<W>(out, items.len())?;
    put_nums::<W, T>(out, items);
    Ok(())
}

pub(crate) fn write_value<W: Wire>(
    out: &mut Vec<u8>,
    value: &Value,
    depth: Depth,
) -> Result<(), Error> {
    match value.split() {
        Split::Leaf(leaf) => write_leaf_value::<W>(out, leaf),
        Split::Container(container) => write_container::<W>(out, container, depth),
    }
}

pub(crate) fn write_list<W: Wire>(
    out: &mut Vec<u8>,
    list: &List,
    depth: Depth,
) -> Result<(), Error> {
    write_container::<W>(out, Container::List(list), depth)
}

pub(crate) fn write_compound<W: Wire>(
    out: &mut Vec<u8>,
    map: &Compound,
    depth: Depth,
) -> Result<(), Error> {
    write_container::<W>(out, Container::Compound(map), depth)
}

enum Writing<'a> {
    Compound(compound::Iter<'a>),
    Lists(slice::Iter<'a, List>),
    Compounds(slice::Iter<'a, Compound>),
}

impl<'a> Writing<'a> {
    fn next_child<W: Wire>(
        &mut self,
        out: &mut Vec<u8>,
        depth: Depth,
    ) -> Result<Option<Writing<'a>>, Error> {
        loop {
            let child = match self {
                Writing::Compound(entries) => {
                    let Some((key, value)) = entries.next() else {
                        put_tag(out, Tag::End);
                        return Ok(None);
                    };
                    put_tag(out, value.tag());
                    put_str::<W>(out, key)?;
                    match value.split() {
                        Split::Leaf(leaf) => {
                            write_leaf_value::<W>(out, leaf)?;
                            continue;
                        }
                        Split::Container(container) => container,
                    }
                }
                Writing::Lists(items) => {
                    let Some(list) = items.next() else {
                        return Ok(None);
                    };
                    Container::List(list)
                }
                Writing::Compounds(items) => {
                    let Some(map) = items.next() else {
                        return Ok(None);
                    };
                    Container::Compound(map)
                }
            };
            if let Some(writing) = start_writing::<W>(out, child, depth)? {
                return Ok(Some(writing));
            }
        }
    }
}

fn write_container<W: Wire>(
    out: &mut Vec<u8>,
    root: ContainerRef<'_>,
    depth: Depth,
) -> Result<(), Error> {
    let Some(mut current) = start_writing::<W>(out, root, depth)? else {
        return Ok(());
    };
    let mut parents = Vec::new();
    loop {
        match current.next_child::<W>(out, depth.nested(parents.len() + 1))? {
            Some(child) => parents.push(std::mem::replace(&mut current, child)),
            None => match parents.pop() {
                Some(parent) => current = parent,
                None => return Ok(()),
            },
        }
    }
}

fn start_writing<'a, W: Wire>(
    out: &mut Vec<u8>,
    container: ContainerRef<'a>,
    depth: Depth,
) -> Result<Option<Writing<'a>>, Error> {
    depth.check()?;
    let list = match container {
        Container::Compound(map) => return Ok(Some(Writing::Compound(map.iter()))),
        Container::List(list) => list,
    };
    put_tag(out, list.element_tag());
    put_len::<W>(out, list.len())?;
    Ok(match list.split() {
        Split::Leaf(leaf) => {
            write_leaf_list::<W>(out, leaf)?;
            None
        }
        Split::Container(Container::List(items)) => Some(Writing::Lists(items.iter())),
        Split::Container(Container::Compound(items)) => Some(Writing::Compounds(items.iter())),
    })
}

fn write_leaf_list<W: Wire>(out: &mut Vec<u8>, list: LeafList<'_>) -> Result<(), Error> {
    match list {
        LeafList::End => {}
        LeafList::Byte(items) => put_nums::<W, i8>(out, items),
        LeafList::Short(items) => put_nums::<W, i16>(out, items),
        LeafList::Int(items) => put_nums::<W, i32>(out, items),
        LeafList::Long(items) => put_nums::<W, i64>(out, items),
        LeafList::Float(items) => put_nums::<W, f32>(out, items),
        LeafList::Double(items) => put_nums::<W, f64>(out, items),
        LeafList::ByteArray(items) => {
            for bytes in items {
                put_byte_array::<W>(out, bytes)?;
            }
        }
        LeafList::String(items) => {
            for s in items {
                put_str::<W>(out, s)?;
            }
        }
        LeafList::IntArray(items) => {
            for ints in items {
                put_num_array::<W, i32>(out, ints)?;
            }
        }
        LeafList::LongArray(items) => {
            for longs in items {
                put_num_array::<W, i64>(out, longs)?;
            }
        }
    }
    Ok(())
}

fn write_leaf_value<W: Wire>(out: &mut Vec<u8>, leaf: Leaf<'_>) -> Result<(), Error> {
    match leaf {
        Leaf::Byte(v) => put_num::<W, i8>(out, v),
        Leaf::Short(v) => put_num::<W, i16>(out, v),
        Leaf::Int(v) => put_num::<W, i32>(out, v),
        Leaf::Long(v) => put_num::<W, i64>(out, v),
        Leaf::Float(v) => put_num::<W, f32>(out, v),
        Leaf::Double(v) => put_num::<W, f64>(out, v),
        Leaf::ByteArray(bytes) => put_byte_array::<W>(out, bytes)?,
        Leaf::String(s) => put_str::<W>(out, s)?,
        Leaf::IntArray(ints) => put_num_array::<W, i32>(out, ints)?,
        Leaf::LongArray(longs) => put_num_array::<W, i64>(out, longs)?,
    }
    Ok(())
}

pub(crate) fn read_value<W: Wire, I: Input>(
    r: &mut Reader<I>,
    tag: Tag,
    depth: usize,
) -> Result<Value, Error> {
    Ok(match tag.kind() {
        TagKind::End => return Err(unexpected_end()),
        TagKind::Leaf(leaf) => read_leaf_value::<W, I>(r, leaf)?,
        TagKind::List => Value::List(read_list::<W, I>(r, depth)?),
        TagKind::Compound => Value::Compound(read_compound::<W, I>(r, depth)?),
    })
}

pub(crate) fn read_list<W: Wire, I: Input>(r: &mut Reader<I>, depth: usize) -> Result<List, Error> {
    match start_list::<W, I>(r, depth)? {
        Split::Leaf(list) => Ok(list),
        Split::Container(mut root) => {
            read_children::<W, I>(r, &mut root, depth)?;
            Ok(root.finish())
        }
    }
}

pub(crate) fn read_compound<W: Wire, I: Input>(
    r: &mut Reader<I>,
    depth: usize,
) -> Result<Compound, Error> {
    r.enter(depth)?;
    let mut root = CompoundReading::open(r);
    read_children::<W, I>(r, &mut root, depth)?;
    Ok(root.finish(r))
}

type Reading = Container<ListReading, CompoundReading>;

trait Parent {
    fn next_child<W: Wire, I: Input>(
        &mut self,
        r: &mut Reader<I>,
        depth: usize,
    ) -> Result<Option<Reading>, Error>;

    fn push<I>(&mut self, r: &mut Reader<I>, child: Container<List, Compound>);

    fn take(&mut self) -> Option<Value>;
}

struct CompoundReading {
    start: usize,
    key: Key,
    slot: Option<usize>,
    map: Option<Compound>,
}

impl CompoundReading {
    fn open<I>(r: &Reader<I>) -> Self {
        CompoundReading {
            start: r.pending.len(),
            key: Key::new(),
            slot: None,
            map: None,
        }
    }

    fn find<I>(&self, r: &Reader<I>, key: &[u8]) -> Option<usize> {
        match &self.map {
            Some(map) => map.index_of(key),
            None => r.pending[self.start..].iter().position(|(k, _)| k.is(key)),
        }
    }

    fn put<I>(&mut self, r: &mut Reader<I>, slot: Option<usize>, key: Key, value: Value) {
        match (&mut self.map, slot) {
            (Some(map), Some(i)) => discard(std::mem::replace(map.value_at_mut(i), value)),
            (Some(map), None) => {
                map.push_unique(key, value);
            }
            (None, Some(i)) => {
                discard(std::mem::replace(&mut r.pending[self.start + i].1, value));
            }
            (None, None) => {
                r.pending.push((key, value));
                if r.pending.len() - self.start > SMALL_MAX {
                    self.map = Some(Compound::spill(r.pending.drain(self.start..)));
                }
            }
        }
    }

    fn finish<I>(self, r: &mut Reader<I>) -> Compound {
        match self.map {
            Some(map) => map,
            None => Compound::from_small(r.pending.drain(self.start..).collect()),
        }
    }
}

impl Parent for CompoundReading {
    fn next_child<W: Wire, I: Input>(
        &mut self,
        r: &mut Reader<I>,
        depth: usize,
    ) -> Result<Option<Reading>, Error> {
        loop {
            let kind = r.read_tag()?.kind();
            let at = r.position();
            if matches!(kind, TagKind::End) {
                return Ok(None);
            }
            let name = r.read_name::<W>()?;
            let slot = self.find(r, &name);
            r.admit_key(slot.is_some(), &name, at)?;
            let child = match kind {
                TagKind::Leaf(leaf) => {
                    let value = read_leaf_value::<W, I>(r, leaf)?;
                    self.put(r, slot, name, value);
                    continue;
                }
                TagKind::List => match start_list::<W, I>(r, depth)? {
                    Split::Leaf(list) => {
                        self.put(r, slot, name, Value::List(list));
                        continue;
                    }
                    Split::Container(list) => Container::List(list),
                },
                TagKind::Compound | TagKind::End => {
                    r.enter(depth)?;
                    Container::Compound(CompoundReading::open(r))
                }
            };
            self.key = name;
            self.slot = slot;
            return Ok(Some(child));
        }
    }

    fn push<I>(&mut self, r: &mut Reader<I>, child: Container<List, Compound>) {
        let slot = self.slot.take();
        let key = std::mem::take(&mut self.key);
        self.put(r, slot, key, Value::from(child));
    }

    fn take(&mut self) -> Option<Value> {
        self.map.take().map(Value::Compound)
    }
}

enum ListReading {
    Lists { items: Vec<List>, len: usize },
    Compounds { items: Vec<Compound>, len: usize },
}

impl ListReading {
    fn finish(self) -> List {
        match self {
            ListReading::Lists { items, .. } => List::List(items),
            ListReading::Compounds { items, .. } => List::Compound(items),
        }
    }
}

impl Parent for ListReading {
    fn next_child<W: Wire, I: Input>(
        &mut self,
        r: &mut Reader<I>,
        depth: usize,
    ) -> Result<Option<Reading>, Error> {
        loop {
            match self {
                ListReading::Lists { items, len } if items.len() < *len => {
                    match start_list::<W, I>(r, depth)? {
                        Split::Leaf(list) => items.push(list),
                        Split::Container(list) => return Ok(Some(Container::List(list))),
                    }
                }
                ListReading::Compounds { items, len } if items.len() < *len => {
                    r.enter(depth)?;
                    return Ok(Some(Container::Compound(CompoundReading::open(r))));
                }
                ListReading::Lists { .. } | ListReading::Compounds { .. } => return Ok(None),
            }
        }
    }

    fn push<I>(&mut self, _: &mut Reader<I>, child: Container<List, Compound>) {
        match (self, child) {
            (ListReading::Lists { items, .. }, Container::List(list)) => items.push(list),
            (ListReading::Compounds { items, .. }, Container::Compound(map)) => items.push(map),
            _ => unreachable!("a list reads only children of its element tag"),
        }
    }

    fn take(&mut self) -> Option<Value> {
        Some(Value::List(match self {
            ListReading::Lists { items, .. } => List::List(std::mem::take(items)),
            ListReading::Compounds { items, .. } => List::Compound(std::mem::take(items)),
        }))
    }
}

impl Parent for Reading {
    fn next_child<W: Wire, I: Input>(
        &mut self,
        r: &mut Reader<I>,
        depth: usize,
    ) -> Result<Option<Reading>, Error> {
        match self {
            Container::List(list) => list.next_child::<W, I>(r, depth),
            Container::Compound(map) => map.next_child::<W, I>(r, depth),
        }
    }

    fn push<I>(&mut self, r: &mut Reader<I>, child: Container<List, Compound>) {
        match self {
            Container::List(list) => list.push(r, child),
            Container::Compound(map) => map.push(r, child),
        }
    }

    fn take(&mut self) -> Option<Value> {
        match self {
            Container::List(list) => list.take(),
            Container::Compound(map) => map.take(),
        }
    }
}

fn read_children<W: Wire, I: Input>(
    r: &mut Reader<I>,
    root: &mut impl Parent,
    depth: usize,
) -> Result<(), Error> {
    let start = r.pending.len();
    let mut stack = Vec::new();
    let result = read_nested::<W, I>(r, root, &mut stack, depth);
    if result.is_err() {
        let mut unfinished: Vec<Value> = r.pending.drain(start..).map(|(_, v)| v).collect();
        unfinished.extend(stack.iter_mut().filter_map(Parent::take));
        unfinished.extend(root.take());
        drop_iterative(unfinished);
    }
    result
}

fn read_nested<W: Wire, I: Input>(
    r: &mut Reader<I>,
    root: &mut impl Parent,
    stack: &mut Vec<Reading>,
    depth: usize,
) -> Result<(), Error> {
    loop {
        let level = depth + stack.len() + 1;
        let child = match stack.last_mut() {
            Some(top) => top.next_child::<W, I>(r, level)?,
            None => root.next_child::<W, I>(r, level)?,
        };
        if let Some(child) = child {
            stack.push(child);
            continue;
        }
        let Some(done) = stack.pop() else {
            return Ok(());
        };
        let done = match done {
            Container::List(list) => Container::List(list.finish()),
            Container::Compound(map) => Container::Compound(map.finish(r)),
        };
        match stack.last_mut() {
            Some(parent) => parent.push(r, done),
            None => root.push(r, done),
        }
    }
}

fn start_list<W: Wire, I: Input>(
    r: &mut Reader<I>,
    depth: usize,
) -> Result<Split<List, ListReading>, Error> {
    r.enter(depth)?;
    let elem = r.read_tag()?;
    let len = r.read_len::<W>(elem)?;
    Ok(match elem.kind() {
        TagKind::End if len != 0 => return Err(unexpected_end()),
        TagKind::End => Split::Leaf(List::End),
        TagKind::Leaf(leaf) => Split::Leaf(read_leaf_list::<W, I>(r, leaf, len)?),
        TagKind::List => {
            r.charge_n(len, size_of::<List>())?;
            let items = Vec::with_capacity(r.prealloc(len));
            Split::Container(ListReading::Lists { items, len })
        }
        TagKind::Compound => {
            r.charge_n(len, size_of::<Compound>())?;
            let items = Vec::with_capacity(r.prealloc(len));
            Split::Container(ListReading::Compounds { items, len })
        }
    })
}

fn read_leaf_list<W: Wire, I: Input>(
    r: &mut Reader<I>,
    leaf: LeafTag,
    len: usize,
) -> Result<List, Error> {
    macro_rules! collect {
        ($variant:ident, $elem:ty, $read:expr) => {{
            r.charge_n(len, size_of::<$elem>())?;
            let mut out: Vec<$elem> = Vec::with_capacity(r.prealloc(len));
            for _ in 0..len {
                out.push($read?);
            }
            List::$variant(out)
        }};
    }
    Ok(match leaf {
        LeafTag::Byte => List::Byte(r.read_nums::<W, i8>(len)?),
        LeafTag::Short => List::Short(r.read_nums::<W, i16>(len)?),
        LeafTag::Int => List::Int(r.read_nums::<W, i32>(len)?),
        LeafTag::Long => List::Long(r.read_nums::<W, i64>(len)?),
        LeafTag::Float => List::Float(r.read_nums::<W, f32>(len)?),
        LeafTag::Double => List::Double(r.read_nums::<W, f64>(len)?),
        LeafTag::ByteArray => collect!(ByteArray, Vec<u8>, r.read_byte_array::<W>()),
        LeafTag::String => collect!(String, BString, r.read_str::<W>().map(BString::from)),
        LeafTag::IntArray => collect!(IntArray, Vec<i32>, r.read_int_array::<W>()),
        LeafTag::LongArray => collect!(LongArray, Vec<i64>, r.read_long_array::<W>()),
    })
}

fn read_leaf_value<W: Wire, I: Input>(r: &mut Reader<I>, leaf: LeafTag) -> Result<Value, Error> {
    Ok(match leaf {
        LeafTag::Byte => Value::Byte(r.read_num::<W, i8>()?),
        LeafTag::Short => Value::Short(r.read_num::<W, i16>()?),
        LeafTag::Int => Value::Int(r.read_num::<W, i32>()?),
        LeafTag::Long => Value::Long(r.read_num::<W, i64>()?),
        LeafTag::Float => Value::Float(r.read_num::<W, f32>()?),
        LeafTag::Double => Value::Double(r.read_num::<W, f64>()?),
        LeafTag::ByteArray => Value::ByteArray(r.read_byte_array::<W>()?),
        LeafTag::String => Value::String(BString::from(r.read_str::<W>()?)),
        LeafTag::IntArray => Value::IntArray(r.read_int_array::<W>()?),
        LeafTag::LongArray => Value::LongArray(r.read_long_array::<W>()?),
    })
}
