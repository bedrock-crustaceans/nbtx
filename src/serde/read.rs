use std::borrow::Cow;
#[cfg(binary)]
use std::cell::Cell;
#[cfg(binary)]
use std::marker::PhantomData;

#[cfg(binary)]
use bstr::BString;
use serde::de::{self, DeserializeSeed, IntoDeserializer, Visitor};

#[cfg(binary)]
use super::tree::{Owned, TreeDe};
#[cfg(binary)]
use super::{
    BYTE_ARRAY, COMPOUND, INT_ARRAY, LIST, LONG_ARRAY, NAMED, VALUE, deserialize_methods, hand_off,
    named_off_root, no_tag, single_entry, tuple::visit_tuple,
};
use super::{ByteDe, invalid_utf8, not_a_key};
#[cfg(binary)]
use crate::binary::Wire;
#[cfg(binary)]
use crate::binary::io::{
    Borrowing, Input, KeySet, Reader, key_copy_cost, read_compound, read_list, read_value,
};
#[cfg(binary)]
use crate::error::unexpected_end;
use crate::error::unexpected_type;
#[cfg(binary)]
use crate::{Compound, DecodeOptions, List, Value};
use crate::{Error, ErrorKind, Key, Result, Tag};

#[cfg(binary)]
pub(crate) struct State<I> {
    r: Reader<I>,
    key_at: u64,
}

#[cfg(binary)]
impl<I: Input> State<I> {
    pub(crate) fn new(input: I, options: &DecodeOptions) -> Self {
        let options = options.with_max_depth(super::decode_depth(options));
        State {
            r: Reader::new(input, &options),
            key_at: 0,
        }
    }

    pub(crate) fn input(&self) -> &I {
        &self.r.input
    }

    pub(crate) fn into_input(self) -> I {
        self.r.input
    }

    pub(crate) fn position(&self) -> u64 {
        self.r.position()
    }
}

#[cfg(binary)]
pub(crate) fn document<'de, W: Wire, I: Borrowing<'de>, T>(
    s: &mut State<I>,
    visit: impl FnOnce(RootDe<'_, 'de, W, I>) -> Result<T>,
) -> Result<T> {
    match root::<W, I, T>(s, visit) {
        Ok(value) => Ok(value),
        Err(e) => Err(e.or_offset(s.r.position())),
    }
}

#[cfg(binary)]
fn root<'de, W: Wire, I: Borrowing<'de>, T>(
    s: &mut State<I>,
    visit: impl FnOnce(RootDe<'_, 'de, W, I>) -> Result<T>,
) -> Result<T> {
    let tag = s.r.read_tag()?;
    let name = if tag != Tag::End && W::ROOT_NAME {
        s.r.read_str_cow::<W>()?
    } else {
        Cow::Borrowed(&[][..])
    };
    visit(RootDe {
        s,
        tag,
        name,
        wire: PhantomData,
    })
}

pub(crate) fn visit_text<'de, V: Visitor<'de>>(
    bytes: Cow<'de, [u8]>,
    visitor: V,
    strict: bool,
) -> Result<V::Value> {
    match bytes {
        Cow::Borrowed(b) => match std::str::from_utf8(b) {
            Ok(s) => visitor.visit_borrowed_str(s),
            Err(e) if strict => Err(invalid_utf8(e)),
            Err(_) => visitor.visit_borrowed_bytes(b),
        },
        Cow::Owned(b) => match String::from_utf8(b) {
            Ok(s) => visitor.visit_string(s),
            Err(e) if strict => Err(invalid_utf8(e.utf8_error())),
            Err(e) => visitor.visit_byte_buf(e.into_bytes()),
        },
    }
}

pub(crate) fn visit_bytes<'de, V: Visitor<'de>>(
    bytes: Cow<'de, [u8]>,
    visitor: V,
) -> Result<V::Value> {
    match bytes {
        Cow::Borrowed(b) => visitor.visit_borrowed_bytes(b),
        Cow::Owned(b) => visitor.visit_byte_buf(b),
    }
}

#[cfg(binary)]
fn in_container<I>(s: &State<I>, e: Error, name: &'static str) -> Error {
    let e = e.in_container(name);
    if matches!(e.kind(), ErrorKind::DuplicateKey { .. }) {
        e.or_offset(s.key_at)
    } else {
        e
    }
}

#[cfg(binary)]
struct ValueDe<'a, W, I> {
    s: &'a mut State<I>,
    tag: Tag,
    depth: usize,
    wire: PhantomData<W>,
}

#[cfg(binary)]
impl<'a, 'de, W: Wire, I: Borrowing<'de>> ValueDe<'a, W, I> {
    fn new(s: &'a mut State<I>, tag: Tag, depth: usize) -> Self {
        ValueDe {
            s,
            tag,
            depth,
            wire: PhantomData,
        }
    }

    fn expect(&self, tag: Tag) -> Result<()> {
        if self.tag == tag {
            Ok(())
        } else {
            Err(unexpected_type(tag, self.tag))
        }
    }

    fn byte(&mut self) -> Result<i8> {
        self.expect(Tag::Byte)?;
        self.s.r.read_num::<W, i8>()
    }

    fn open_list(&mut self, expected: Option<usize>) -> Result<(Tag, usize, usize)> {
        self.s.r.enter(self.depth)?;
        let elem = self.s.r.read_tag()?;
        let len = self.s.r.read_len::<W>(elem)?;
        if elem == Tag::End && len != 0 {
            return Err(unexpected_end());
        }
        check_len(expected, len)?;
        let size = match elem {
            Tag::End => 0,
            Tag::Byte => 1,
            Tag::Short => 2,
            Tag::Int | Tag::Float => 4,
            Tag::Long | Tag::Double => 8,
            Tag::ByteArray | Tag::IntArray | Tag::LongArray => size_of::<Vec<u8>>(),
            Tag::String => size_of::<BString>(),
            Tag::List => size_of::<List>(),
            Tag::Compound => size_of::<Compound>(),
        };
        self.s.r.charge_n(len, size)?;
        Ok((elem, len, size))
    }

    fn seq<V: Visitor<'de>>(mut self, visitor: V, expected: Option<usize>) -> Result<V::Value> {
        match self.tag {
            Tag::List => {
                let (elem, len, charged) = self.open_list(expected)?;
                let mut seq = ListAccess::<W, I> {
                    s: self.s,
                    elem,
                    left: len,
                    charged,
                    depth: self.depth + 1,
                    wire: PhantomData,
                };
                let value = visitor.visit_seq(&mut seq)?;
                seq.drain()?;
                Ok(value)
            }
            Tag::ByteArray => {
                let len = self.s.r.read_len::<W>(Tag::Byte)?;
                check_len(expected, len)?;
                let bytes = self.s.r.read_bytes_cow(len)?;
                visitor.visit_seq(ArrayAccess {
                    seq: ByteSeq::new(bytes),
                    reader: &mut self.s.r,
                    charged: 1,
                })
            }
            other => Err(unexpected_type(Tag::List, other)),
        }
    }

    fn map(self, inline_values: bool) -> Result<MapDe<'a, 'de, W, I>> {
        self.expect(Tag::Compound)?;
        self.s.r.enter(self.depth)?;
        let keys = self.s.r.keys.open();
        Ok(MapDe {
            s: self.s,
            depth: self.depth + 1,
            keys,
            value: None,
            inline_values,
            done: false,
            wire: PhantomData,
        })
    }
}

#[cfg(binary)]
impl<'de, W: Wire, I: Borrowing<'de>> ValueDe<'_, W, I> {
    fn allows_duplicate_keys(&mut self) -> bool {
        self.s.r.budget().allows_duplicate_keys()
    }

    #[inline(never)]
    fn last_wins<T>(self, visit: impl FnOnce(TreeDe<'_, 'de, Owned>) -> Result<T>) -> Result<T> {
        let at = self.s.r.position();
        let map = read_compound::<W, I>(&mut self.s.r, self.depth)?;
        let memory = Cell::new(*self.s.r.budget());
        let visited = visit(TreeDe::new(
            Value::Compound(map),
            self.s.r.depth().nested(self.depth),
            &memory,
        ));
        *self.s.r.budget() = memory.get();
        visited.map_err(|e| e.or_offset(at))
    }

    fn tuple_entries<V: Visitor<'de>>(
        mut self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value> {
        if self.tag == Tag::Compound && self.allows_duplicate_keys() {
            return self.last_wins(|tree| {
                de::Deserializer::deserialize_tuple_struct(tree, name, len, visitor)
            });
        }
        visit_tuple(self.map(true)?, name, len, visitor)
    }
}

#[cfg(binary)]
fn nums<'de, V: Visitor<'de>, N: IntoDeserializer<'de, Error>>(
    items: impl Iterator<Item = N>,
    visitor: V,
) -> Result<V::Value> {
    visitor.visit_seq(de::value::SeqDeserializer::<_, Error>::new(items))
}

pub(crate) fn check_len(expected: Option<usize>, found: usize) -> Result<()> {
    match expected {
        Some(expected) if expected != found => {
            Err(Error::new(ErrorKind::LengthMismatch { expected, found }))
        }
        _ => Ok(()),
    }
}

#[cfg(binary)]
macro_rules! nums {
    ($($method:ident => $tag:ident, $t:ty, $visit:ident, |$v:ident| $conv:expr;)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
            self.expect(Tag::$tag)?;
            let $v: $t = self.s.r.read_num::<W, $t>()?;
            visitor.$visit($conv)
        }
    )*};
}

#[cfg(binary)]
macro_rules! no_tags {
    ($($method:ident => $name:literal;)*) => {$(
        fn $method<V: Visitor<'de>>(self, _: V) -> Result<V::Value> {
            Err(no_tag($name))
        }
    )*};
}

#[cfg(binary)]
impl<'de, W: Wire, I: Borrowing<'de>> de::Deserializer<'de> for ValueDe<'_, W, I> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        let r = &mut self.s.r;
        match self.tag {
            Tag::End => Err(unexpected_end()),
            Tag::Byte => visitor.visit_i8(r.read_num::<W, i8>()?),
            Tag::Short => visitor.visit_i16(r.read_num::<W, i16>()?),
            Tag::Int => visitor.visit_i32(r.read_num::<W, i32>()?),
            Tag::Long => visitor.visit_i64(r.read_num::<W, i64>()?),
            Tag::Float => visitor.visit_f32(r.read_num::<W, f32>()?),
            Tag::Double => visitor.visit_f64(r.read_num::<W, f64>()?),
            Tag::String => visit_text(r.read_str_cow::<W>()?, visitor, false),
            Tag::ByteArray => {
                let len = r.read_len::<W>(Tag::Byte)?;
                visitor.visit_seq(ArrayAccess {
                    seq: ByteSeq::new(r.read_bytes_cow(len)?),
                    reader: r,
                    charged: 1,
                })
            }
            Tag::IntArray => {
                let ints = r.read_int_array::<W>()?;
                visitor.visit_seq(ArrayAccess {
                    seq: de::value::SeqDeserializer::<_, Error>::new(ints.into_iter()),
                    reader: r,
                    charged: size_of::<i32>(),
                })
            }
            Tag::LongArray => {
                let longs = r.read_long_array::<W>()?;
                visitor.visit_seq(ArrayAccess {
                    seq: de::value::SeqDeserializer::<_, Error>::new(longs.into_iter()),
                    reader: r,
                    charged: size_of::<i64>(),
                })
            }
            Tag::List => self.seq(visitor, None),
            Tag::Compound => self.deserialize_map(visitor),
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.expect(Tag::Byte)?;
        visitor.visit_bool(self.s.r.read_num::<W, i8>()? != 0)
    }

    fn deserialize_i8<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value> {
        visitor.visit_i8(self.byte()?)
    }

    fn deserialize_u8<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value> {
        visitor.visit_u8(self.byte()?.cast_unsigned())
    }

    nums! {
        deserialize_i16 => Short, i16, visit_i16, |v| v;
        deserialize_u16 => Short, i16, visit_u16, |v| v.cast_unsigned();
        deserialize_i32 => Int, i32, visit_i32, |v| v;
        deserialize_u32 => Int, i32, visit_u32, |v| v.cast_unsigned();
        deserialize_i64 => Long, i64, visit_i64, |v| v;
        deserialize_u64 => Long, i64, visit_u64, |v| v.cast_unsigned();
        deserialize_f32 => Float, f32, visit_f32, |v| v;
        deserialize_f64 => Double, f64, visit_f64, |v| v;
    }

    no_tags! {
        deserialize_i128 => "i128";
        deserialize_u128 => "u128";
        deserialize_char => "char";
        deserialize_unit => "()";
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.expect(Tag::String)?;
        visit_text(self.s.r.read_str_cow::<W>()?, visitor, true)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.deserialize_str(visitor)
    }

    fn deserialize_bytes<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value> {
        let r = &mut self.s.r;
        match self.tag {
            Tag::String => visit_bytes(r.read_str_cow::<W>()?, visitor),
            Tag::ByteArray => {
                let len = r.read_len::<W>(Tag::Byte)?;
                visit_bytes(r.read_bytes_cow(len)?, visitor)
            }
            Tag::List => match self.open_list(None)? {
                (_, 0, _) => visitor.visit_borrowed_bytes(&[]),
                _ => Err(unexpected_type(Tag::ByteArray, Tag::List)),
            },
            other => Err(unexpected_type(Tag::ByteArray, other)),
        }
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_some(self)
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        self.expect(Tag::Compound)?;
        self.s.r.skip_payload::<W>(Tag::Compound, self.depth)?;
        visitor.visit_unit()
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        match name {
            VALUE => hand_off(
                read_value::<W, I>(&mut self.s.r, self.tag, self.depth)?,
                visitor,
            ),
            COMPOUND => {
                self.expect(Tag::Compound)?;
                let map = read_compound::<W, I>(&mut self.s.r, self.depth)?;
                hand_off(Value::Compound(map), visitor)
            }
            LIST => {
                self.expect(Tag::List)?;
                let list = read_list::<W, I>(&mut self.s.r, self.depth)?;
                hand_off(Value::List(list), visitor)
            }
            BYTE_ARRAY => {
                self.expect(Tag::ByteArray)?;
                let r = &mut self.s.r;
                let len = r.read_len::<W>(Tag::Byte)?;
                visit_bytes(r.read_bytes_cow(len)?, visitor)
            }
            INT_ARRAY => {
                self.expect(Tag::IntArray)?;
                let ints = self.s.r.read_int_array::<W>()?;
                nums(ints.into_iter(), visitor)
            }
            LONG_ARRAY => {
                self.expect(Tag::LongArray)?;
                let longs = self.s.r.read_long_array::<W>()?;
                nums(longs.into_iter(), visitor)
            }
            _ => visitor.visit_newtype_struct(self),
        }
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.seq(visitor, None)
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value> {
        match self.tag {
            Tag::Compound => self.tuple_entries("tuple", len, visitor),
            _ => self.seq(visitor, Some(len)),
        }
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value> {
        match self.tag {
            Tag::List | Tag::ByteArray => self.seq(visitor, Some(len)),
            _ => self.tuple_entries(name, len, visitor),
        }
    }

    fn deserialize_map<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value> {
        if self.tag == Tag::Compound && self.allows_duplicate_keys() {
            return self.last_wins(|tree| tree.deserialize_map(visitor));
        }
        let mut map = self.map(false)?;
        let value = visitor.visit_map(&mut map)?;
        map.drain()?;
        Ok(value)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        mut self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        if name == NAMED {
            return Err(named_off_root());
        }
        self.expect(Tag::Compound)?;
        if self.allows_duplicate_keys() {
            return self.last_wins(|tree| tree.deserialize_struct(name, fields, visitor));
        }
        let mut map = self.map(true)?;
        let value = match visitor.visit_map(&mut map) {
            Ok(value) => value,
            Err(e) => return Err(in_container(map.s, e, name)),
        };
        map.drain()?;
        Ok(value)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        mut self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        if self.tag == Tag::Compound && self.allows_duplicate_keys() {
            return self.last_wins(|tree| tree.deserialize_enum(name, variants, visitor));
        }
        match self.tag {
            Tag::String => {
                let key = self.s.r.read_str_cow::<W>()?;
                visitor
                    .visit_enum(UnitVariant(key))
                    .map_err(|e| e.in_container(name))
            }
            Tag::Compound => {
                let mut map = self.map(true)?;
                let Some(key) = map.next_entry()? else {
                    return Err(single_entry());
                };
                let value = visitor
                    .visit_enum(VariantDe { map: &mut map, key })
                    .map_err(|e| e.in_container(name))?;
                if map.value.is_some() || map.next_entry()?.is_some() {
                    return Err(single_entry());
                }
                Ok(value)
            }
            other => Err(unexpected_type(Tag::String, other)),
        }
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if self.tag == Tag::String {
            return visit_text(self.s.r.read_str_cow::<W>()?, visitor, false);
        }
        self.deserialize_any(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.s.r.skip_payload::<W>(self.tag, self.depth)?;
        visitor.visit_unit()
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

#[cfg(binary)]
struct ListAccess<'a, W, I> {
    s: &'a mut State<I>,
    elem: Tag,
    left: usize,
    charged: usize,
    depth: usize,
    wire: PhantomData<W>,
}

#[cfg(binary)]
impl<'de, W: Wire, I: Borrowing<'de>> ListAccess<'_, W, I> {
    fn drain(&mut self) -> Result<()> {
        while self.left > 0 {
            self.left -= 1;
            self.s.r.skip_payload::<W>(self.elem, self.depth)?;
        }
        Ok(())
    }
}

#[cfg(binary)]
impl<'de, W: Wire, I: Borrowing<'de>> de::SeqAccess<'de> for ListAccess<'_, W, I> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        charge_element::<T::Value, I>(&mut self.s.r, self.charged)?;
        seed.deserialize(ValueDe::<W, I>::new(self.s, self.elem, self.depth))
            .map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.left)
    }
}

#[cfg(binary)]
struct ArrayAccess<'a, S, I> {
    seq: S,
    reader: &'a mut Reader<I>,
    charged: usize,
}

#[cfg(binary)]
impl<'de, S: de::SeqAccess<'de, Error = Error>, I: Input> de::SeqAccess<'de>
    for ArrayAccess<'_, S, I>
{
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        let element = self.seq.next_element_seed(seed)?;
        if element.is_some() {
            charge_element::<T::Value, I>(self.reader, self.charged)?;
        }
        Ok(element)
    }

    fn size_hint(&self) -> Option<usize> {
        self.seq.size_hint()
    }
}

#[cfg(binary)]
#[inline]
fn charge_element<T, I: Input>(reader: &mut Reader<I>, charged: usize) -> Result<()> {
    reader.charge(size_of::<T>().saturating_sub(charged))
}

pub(crate) struct ByteSeq<'de> {
    bytes: Cow<'de, [u8]>,
    pos: usize,
}

impl<'de> ByteSeq<'de> {
    pub(crate) fn new(bytes: Cow<'de, [u8]>) -> Self {
        ByteSeq { bytes, pos: 0 }
    }
}

impl<'de> de::SeqAccess<'de> for ByteSeq<'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        let Some(&byte) = self.bytes.get(self.pos) else {
            return Ok(None);
        };
        self.pos += 1;
        seed.deserialize(ByteDe(byte.cast_signed())).map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.bytes.len() - self.pos)
    }
}

#[cfg(binary)]
struct MapDe<'a, 'de, W, I> {
    s: &'a mut State<I>,
    depth: usize,
    keys: KeySet,
    value: Option<Tag>,
    inline_values: bool,
    done: bool,
    wire: PhantomData<(W, &'de ())>,
}

#[cfg(binary)]
impl<'de, W: Wire, I: Borrowing<'de>> MapDe<'_, 'de, W, I> {
    fn next_entry(&mut self) -> Result<Option<Cow<'de, [u8]>>> {
        if self.done {
            return Ok(None);
        }
        let r = &mut self.s.r;
        let tag = r.read_tag()?;
        if tag == Tag::End {
            self.done = true;
            r.keys.close(&self.keys);
            return Ok(None);
        }
        let at = r.position();
        let key = r.read_str_cow::<W>()?;
        if r.keys.insert(&mut self.keys, &key) {
            let copied = match &key {
                Cow::Borrowed(_) => 0,
                Cow::Owned(key) => key.len(),
            };
            r.charge(size_of::<Value>() + key_copy_cost(copied))?;
        } else {
            r.repeated_key(&key, at)?;
        }
        self.s.key_at = at;
        self.value = Some(tag);
        Ok(Some(key))
    }

    fn value_de(&mut self) -> Result<ValueDe<'_, W, I>> {
        let tag = self.value.take().ok_or_else(|| {
            <Error as de::Error>::custom("a compound value was read before its key")
        })?;
        Ok(ValueDe::new(self.s, tag, self.depth))
    }

    fn drain(&mut self) -> Result<()> {
        loop {
            if let Some(tag) = self.value.take() {
                self.s.r.skip_payload::<W>(tag, self.depth)?;
            }
            if self.next_entry()?.is_none() {
                return Ok(());
            }
        }
    }
}

#[cfg(binary)]
impl<'de, W: Wire, I: Borrowing<'de>> de::MapAccess<'de> for MapDe<'_, 'de, W, I> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        if let Some(tag) = self.value.take() {
            self.s.r.skip_payload::<W>(tag, self.depth)?;
        }
        match self.next_entry()? {
            Some(key) => seed.deserialize(KeyDe(key)).map(Some),
            None => Ok(None),
        }
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value> {
        if !self.inline_values {
            charge_element::<T::Value, I>(&mut self.s.r, size_of::<Value>())?;
        }
        seed.deserialize(self.value_de()?)
    }
}

pub(crate) struct UnitVariant<'de>(pub(crate) Cow<'de, [u8]>);

impl<'de> de::EnumAccess<'de> for UnitVariant<'de> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self)> {
        let name = seed.deserialize(KeyDe(self.0.clone()))?;
        Ok((name, self))
    }
}

fn needs_data() -> Error {
    unexpected_type(Tag::Compound, Tag::String)
}

impl<'de> de::VariantAccess<'de> for UnitVariant<'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        Ok(())
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, _: T) -> Result<T::Value> {
        Err(needs_data())
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, _: V) -> Result<V::Value> {
        Err(needs_data())
    }

    fn struct_variant<V: Visitor<'de>>(self, _: &'static [&'static str], _: V) -> Result<V::Value> {
        Err(needs_data())
    }
}

#[cfg(binary)]
struct VariantDe<'b, 'a, 'de, W, I> {
    map: &'b mut MapDe<'a, 'de, W, I>,
    key: Cow<'de, [u8]>,
}

#[cfg(binary)]
impl<'b, 'a, 'de, W: Wire, I: Borrowing<'de>> de::EnumAccess<'de> for VariantDe<'b, 'a, 'de, W, I> {
    type Error = Error;
    type Variant = &'b mut MapDe<'a, 'de, W, I>;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self::Variant)> {
        Ok((seed.deserialize(KeyDe(self.key))?, self.map))
    }
}

#[cfg(binary)]
impl<'de, W: Wire, I: Borrowing<'de>> de::VariantAccess<'de> for &mut MapDe<'_, 'de, W, I> {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        if let Some(tag) = self.value.take() {
            self.s.r.skip_payload::<W>(tag, self.depth)?;
        }
        Ok(())
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value> {
        seed.deserialize(self.value_de()?)
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value> {
        de::Deserializer::deserialize_tuple(self.value_de()?, len, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        de::Deserializer::deserialize_struct(self.value_de()?, "", fields, visitor)
    }
}

pub(crate) struct KeyDe<T>(pub(crate) T);

pub(crate) trait KeyText<'de> {
    fn text<V: Visitor<'de>>(self, visitor: V, strict: bool) -> Result<V::Value>;

    fn bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value>;

    fn into_cow(self) -> Cow<'de, [u8]>;
}

impl<'de> KeyText<'de> for Cow<'de, [u8]> {
    fn text<V: Visitor<'de>>(self, visitor: V, strict: bool) -> Result<V::Value> {
        visit_text(self, visitor, strict)
    }

    fn bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visit_bytes(self, visitor)
    }

    fn into_cow(self) -> Cow<'de, [u8]> {
        self
    }
}

impl<'de> KeyText<'de> for Key {
    fn text<V: Visitor<'de>>(self, visitor: V, strict: bool) -> Result<V::Value> {
        if self.spilled() {
            return visit_text(Cow::Owned(self.into_vec()), visitor, strict);
        }
        match std::str::from_utf8(self.as_bytes()) {
            Ok(s) => visitor.visit_str(s),
            Err(e) if strict => Err(invalid_utf8(e)),
            Err(_) => visitor.visit_bytes(self.as_bytes()),
        }
    }

    fn bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if self.spilled() {
            return visitor.visit_byte_buf(self.into_vec());
        }
        visitor.visit_bytes(self.as_bytes())
    }

    fn into_cow(self) -> Cow<'de, [u8]> {
        Cow::Owned(self.into_vec())
    }
}

macro_rules! not_keys {
    ($($method:ident => $name:literal;)*) => {$(
        fn $method<V: Visitor<'de>>(self, _: V) -> Result<V::Value> {
            Err(not_a_key($name))
        }
    )*};
}

impl<'de, T: KeyText<'de>> de::Deserializer<'de> for KeyDe<T> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.0.text(visitor, false)
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.0.text(visitor, false)
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.0.text(visitor, true)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.0.text(visitor, true)
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.0.bytes(visitor)
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.0.bytes(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        match self.0.into_cow() {
            Cow::Borrowed(b) => {
                let s = std::str::from_utf8(b).map_err(invalid_utf8)?;
                let s = de::value::BorrowedStrDeserializer::<'de, Error>::new(s);
                visitor.visit_enum(s)
            }
            Cow::Owned(b) => {
                let s = String::from_utf8(b).map_err(|e| invalid_utf8(e.utf8_error()))?;
                let s: de::value::StringDeserializer<Error> = s.into_deserializer();
                visitor.visit_enum(s)
            }
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_unit()
    }

    not_keys! {
        deserialize_bool => "bool";
        deserialize_i8 => "i8";
        deserialize_i16 => "i16";
        deserialize_i32 => "i32";
        deserialize_i64 => "i64";
        deserialize_i128 => "i128";
        deserialize_u8 => "u8";
        deserialize_u16 => "u16";
        deserialize_u32 => "u32";
        deserialize_u64 => "u64";
        deserialize_u128 => "u128";
        deserialize_f32 => "f32";
        deserialize_f64 => "f64";
        deserialize_char => "char";
        deserialize_unit => "()";
        deserialize_seq => "sequence";
        deserialize_map => "map";
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(self, _: &'static str, _: V) -> Result<V::Value> {
        Err(not_a_key("unit struct"))
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, _: usize, _: V) -> Result<V::Value> {
        Err(not_a_key("tuple"))
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: usize,
        _: V,
    ) -> Result<V::Value> {
        Err(not_a_key("tuple struct"))
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        _: V,
    ) -> Result<V::Value> {
        Err(not_a_key("struct"))
    }
}

#[cfg(binary)]
pub(crate) struct RootDe<'a, 'de, W, I> {
    s: &'a mut State<I>,
    tag: Tag,
    name: Cow<'de, [u8]>,
    wire: PhantomData<W>,
}

#[cfg(binary)]
impl<'a, 'de, W: Wire, I: Borrowing<'de>> RootDe<'a, 'de, W, I> {
    fn value(self) -> Result<ValueDe<'a, W, I>> {
        if self.tag == Tag::End {
            return Err(unexpected_end());
        }
        Ok(ValueDe::new(self.s, self.tag, 0))
    }
}

#[cfg(binary)]
macro_rules! forward_root {
    ($($method:ident($($arg:ident: $t:ty),*);)*) => {$(
        fn $method<V: Visitor<'de>>(self, $($arg: $t,)* visitor: V) -> Result<V::Value> {
            self.value()?.$method($($arg,)* visitor)
        }
    )*};
}

#[cfg(binary)]
impl<'de, W: Wire, I: Borrowing<'de>> de::Deserializer<'de> for RootDe<'_, 'de, W, I> {
    type Error = Error;

    deserialize_methods!(forward_root);

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if self.tag == Tag::End {
            return visitor.visit_none();
        }
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        match name {
            VALUE | COMPOUND | LIST | BYTE_ARRAY | INT_ARRAY | LONG_ARRAY => {
                self.value()?.deserialize_newtype_struct(name, visitor)
            }
            _ => visitor.visit_newtype_struct(self),
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        if name != NAMED {
            return self.value()?.deserialize_struct(name, fields, visitor);
        }
        let name = self.name.clone();
        let value = self.value()?;
        visitor.visit_map(NamedAccess {
            name: Some(name),
            value: Some(value),
            step: 0,
        })
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

#[cfg(binary)]
struct NamedAccess<'de, D> {
    name: Option<Cow<'de, [u8]>>,
    value: Option<D>,
    step: u8,
}

#[cfg(binary)]
impl<'de, D: de::Deserializer<'de, Error = Error>> de::MapAccess<'de> for NamedAccess<'de, D> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        let key = match self.step {
            0 => "name",
            1 => "value",
            _ => return Ok(None),
        };
        self.step += 1;
        let key = de::value::BorrowedStrDeserializer::<'de, Error>::new(key);
        seed.deserialize(key).map(Some)
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value> {
        if let Some(name) = self.name.take() {
            return seed.deserialize(KeyDe(name));
        }
        match self.value.take() {
            Some(value) => seed.deserialize(value),
            None => Err(de::Error::custom("a `Named` has two fields")),
        }
    }
}
