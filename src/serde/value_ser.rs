use std::collections::HashSet;

use serde::Serialize;
use serde::ser;

use super::capture::{ArraySer, TextSer};
use super::{INT_ARRAY, LONG_ARRAY, NAMED, STRING, list_of, named_off_root, no_tag, none_here};
use crate::error::duplicate_key;
use crate::options::Depth;
use crate::{Compound, Error, ErrorKind, Key, List, Result, Tag, Value};

const MAX_PRESIZE: usize = 4096;

pub(crate) fn to_value<T: Serialize + ?Sized>(value: &T, max_depth: usize) -> Result<Value> {
    let depth = Depth::new(max_depth);
    value
        .serialize(ValueSer {
            depth,
            entry: false,
        })?
        .into_value(depth)?
        .ok_or_else(none_here)
}

enum Built {
    Value(Value),
    U8(u8),
    EmptySeq,
    Omitted,
}

impl Built {
    fn into_value(self, depth: Depth) -> Result<Option<Value>> {
        Ok(match self {
            Built::Value(v) => Some(v),
            Built::U8(v) => Some(Value::Byte(v.cast_signed())),
            Built::EmptySeq => {
                depth.check()?;
                Some(Value::List(List::End))
            }
            Built::Omitted => None,
        })
    }

    fn tag(&self) -> Tag {
        match self {
            Built::Value(v) => v.tag(),
            Built::U8(_) => Tag::Byte,
            Built::EmptySeq => Tag::List,
            Built::Omitted => Tag::End,
        }
    }
}

fn heterogeneous(expected: Tag, found: Tag) -> Error {
    Error::new(ErrorKind::HeterogeneousList { expected, found })
}

struct ValueSer {
    depth: Depth,
    entry: bool,
}

impl ValueSer {
    fn compound(self, len: usize, variant: Option<&'static str>) -> Result<MapBuilder> {
        self.depth.check()?;
        let mut depth = self.depth;
        if variant.is_some() {
            depth = depth.nested(1);
            depth.check()?;
        }
        Ok(MapBuilder {
            map: Compound::with_capacity(len.min(MAX_PRESIZE)),
            omitted: HashSet::new(),
            key: None,
            index: 0,
            variant,
            depth,
        })
    }

    fn seq(
        self,
        len: usize,
        fixed: Option<Tag>,
        variant: Option<&'static str>,
    ) -> Result<SeqBuilder> {
        let depth = match variant {
            Some(_) => {
                self.depth.check()?;
                self.depth.nested(1)
            }
            None => self.depth,
        };
        Ok(SeqBuilder {
            items: Vec::with_capacity(len.min(MAX_PRESIZE)),
            fixed,
            variant,
            depth,
        })
    }
}

struct SeqBuilder {
    items: Vec<Built>,
    fixed: Option<Tag>,
    variant: Option<&'static str>,
    depth: Depth,
}

impl SeqBuilder {
    fn element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        let item = v.serialize(ValueSer {
            depth: self.depth.nested(1),
            entry: false,
        })?;
        self.items.push(item);
        Ok(())
    }

    fn list(&self, elem: Tag, items: Vec<Built>) -> Result<Built> {
        self.depth.check()?;
        let mut list = List::empty(elem);
        for item in items {
            let value = match item {
                Built::EmptySeq if elem == Tag::ByteArray => Value::ByteArray(Vec::new()),
                item if elem == Tag::End => return Err(heterogeneous(Tag::End, item.tag())),
                item => item
                    .into_value(self.depth.nested(1))?
                    .ok_or_else(none_here)?,
            };
            if value.tag() != elem {
                return Err(heterogeneous(elem, value.tag()));
            }
            list.push(value)?;
        }
        Ok(Built::Value(Value::List(list)))
    }

    fn finish(mut self) -> Result<Built> {
        let items = std::mem::take(&mut self.items);
        let built = if let Some(elem) = self.fixed {
            self.list(elem, items)?
        } else {
            match items.iter().find(|b| !matches!(b, Built::EmptySeq)) {
                None if items.is_empty() => Built::EmptySeq,
                None => self.list(Tag::List, items)?,
                Some(Built::U8(_)) => {
                    let bytes = items
                        .into_iter()
                        .map(|b| match b {
                            Built::U8(v) => Ok(v),
                            Built::Value(Value::Byte(v)) => Ok(v.cast_unsigned()),
                            Built::EmptySeq => Err(heterogeneous(Tag::List, Tag::Byte)),
                            other => Err(heterogeneous(Tag::Byte, other.tag())),
                        })
                        .collect::<Result<Vec<u8>>>()?;
                    Built::Value(Value::ByteArray(bytes))
                }
                Some(first) => {
                    let elem = first.tag();
                    self.list(elem, items)?
                }
            }
        };
        Ok(match self.variant {
            Some(variant) => {
                let mut map = Compound::new();
                map.insert(
                    variant,
                    built.into_value(self.depth)?.ok_or_else(none_here)?,
                );
                Built::Value(Value::Compound(map))
            }
            None => built,
        })
    }
}

impl ser::SerializeSeq for SeqBuilder {
    type Ok = Built;
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        self.element(v)
    }

    fn end(self) -> Result<Built> {
        self.finish()
    }
}

impl ser::SerializeTuple for SeqBuilder {
    type Ok = Built;
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        self.element(v)
    }

    fn end(self) -> Result<Built> {
        self.finish()
    }
}

impl ser::SerializeTupleVariant for SeqBuilder {
    type Ok = Built;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        self.element(v)
    }

    fn end(self) -> Result<Built> {
        self.finish()
    }
}

struct MapBuilder {
    map: Compound,
    omitted: HashSet<Key>,
    key: Option<Key>,
    index: usize,
    variant: Option<&'static str>,
    depth: Depth,
}

impl MapBuilder {
    fn entry<T: Serialize + ?Sized>(&mut self, key: Key, v: &T) -> Result<()> {
        if self.map.contains_key(&key) || self.omitted.contains(&key) {
            return Err(duplicate_key(&key));
        }
        let built = v.serialize(ValueSer {
            depth: self.depth.nested(1),
            entry: true,
        })?;
        match built.into_value(self.depth.nested(1))? {
            Some(value) => {
                self.map.insert(key, value);
            }
            None => {
                self.omitted.insert(key);
            }
        }
        Ok(())
    }

    fn finish(self) -> Built {
        let mut value = Value::Compound(self.map);
        if let Some(variant) = self.variant {
            let mut outer = Compound::new();
            outer.insert(variant, value);
            value = Value::Compound(outer);
        }
        Built::Value(value)
    }
}

impl ser::SerializeStruct for MapBuilder {
    type Ok = Built;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, v: &T) -> Result<()> {
        self.entry(key.into(), v)
    }

    fn end(self) -> Result<Built> {
        Ok(self.finish())
    }
}

impl ser::SerializeStructVariant for MapBuilder {
    type Ok = Built;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, v: &T) -> Result<()> {
        self.entry(key.into(), v)
    }

    fn end(self) -> Result<Built> {
        Ok(self.finish())
    }
}

impl ser::SerializeMap for MapBuilder {
    type Ok = Built;
    type Error = Error;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<()> {
        self.key = Some(Key::from(key.serialize(TextSer::KEY)?));
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        let key = self.key.take().unwrap_or_default();
        self.entry(key, v)
    }

    fn end(self) -> Result<Built> {
        Ok(self.finish())
    }
}

enum TupleStructBuilder {
    List(SeqBuilder),
    Compound(MapBuilder),
}

impl ser::SerializeTupleStruct for TupleStructBuilder {
    type Ok = Built;
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        match self {
            TupleStructBuilder::List(seq) => seq.element(v),
            TupleStructBuilder::Compound(map) => {
                let key = map.index.to_string();
                map.index += 1;
                map.entry(key.into(), v)
            }
        }
    }

    fn end(self) -> Result<Built> {
        match self {
            TupleStructBuilder::List(seq) => seq.finish(),
            TupleStructBuilder::Compound(map) => Ok(map.finish()),
        }
    }
}

macro_rules! leaves {
    ($($method:ident($t:ty) => |$v:ident| $built:expr;)*) => {$(
        fn $method(self, $v: $t) -> Result<Built> {
            Ok($built)
        }
    )*};
}

impl ser::Serializer for ValueSer {
    type Ok = Built;
    type Error = Error;
    type SerializeSeq = SeqBuilder;
    type SerializeTuple = SeqBuilder;
    type SerializeTupleStruct = TupleStructBuilder;
    type SerializeTupleVariant = SeqBuilder;
    type SerializeMap = MapBuilder;
    type SerializeStruct = MapBuilder;
    type SerializeStructVariant = MapBuilder;

    leaves! {
        serialize_bool(bool) => |v| Built::Value(Value::Byte(i8::from(v)));
        serialize_i8(i8) => |v| Built::Value(Value::Byte(v));
        serialize_u8(u8) => |v| Built::U8(v);
        serialize_i16(i16) => |v| Built::Value(Value::Short(v));
        serialize_u16(u16) => |v| Built::Value(Value::Short(v.cast_signed()));
        serialize_i32(i32) => |v| Built::Value(Value::Int(v));
        serialize_u32(u32) => |v| Built::Value(Value::Int(v.cast_signed()));
        serialize_i64(i64) => |v| Built::Value(Value::Long(v));
        serialize_u64(u64) => |v| Built::Value(Value::Long(v.cast_signed()));
        serialize_f32(f32) => |v| Built::Value(Value::Float(v));
        serialize_f64(f64) => |v| Built::Value(Value::Double(v));
        serialize_str(&str) => |v| Built::Value(Value::String(v.into()));
        serialize_bytes(&[u8]) => |v| Built::Value(Value::ByteArray(v.to_vec()));
    }

    fn serialize_i128(self, _: i128) -> Result<Built> {
        Err(no_tag("i128"))
    }

    fn serialize_u128(self, _: u128) -> Result<Built> {
        Err(no_tag("u128"))
    }

    fn serialize_char(self, _: char) -> Result<Built> {
        Err(no_tag("char"))
    }

    fn serialize_none(self) -> Result<Built> {
        if self.entry {
            Ok(Built::Omitted)
        } else {
            Err(none_here())
        }
    }

    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> Result<Built> {
        v.serialize(self)
    }

    fn serialize_unit(self) -> Result<Built> {
        Err(no_tag("()"))
    }

    fn serialize_unit_struct(self, _: &'static str) -> Result<Built> {
        self.depth.check()?;
        Ok(Built::Value(Value::Compound(Compound::new())))
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<Built> {
        Ok(Built::Value(Value::String(variant.into())))
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        v: &T,
    ) -> Result<Built> {
        Ok(Built::Value(match name {
            INT_ARRAY => Value::IntArray(v.serialize(ArraySer::new())?),
            LONG_ARRAY => Value::LongArray(v.serialize(ArraySer::new())?),
            STRING => Value::String(v.serialize(TextSer::STRING)?.into()),
            _ => return v.serialize(self),
        }))
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        v: &T,
    ) -> Result<Built> {
        let mut map = self.compound(1, None)?;
        let value = v.serialize(ValueSer {
            depth: map.depth.nested(1),
            entry: false,
        })?;
        let value = value
            .into_value(map.depth.nested(1))?
            .ok_or_else(none_here)?;
        map.map.insert(variant, value);
        Ok(map.finish())
    }

    fn serialize_seq(self, len: Option<usize>) -> Result<SeqBuilder> {
        self.seq(len.unwrap_or(0), None, None)
    }

    fn serialize_tuple(self, len: usize) -> Result<SeqBuilder> {
        self.seq(len, None, None)
    }

    fn serialize_tuple_struct(self, name: &'static str, len: usize) -> Result<TupleStructBuilder> {
        Ok(match list_of(name) {
            Some(elem) => TupleStructBuilder::List(self.seq(len, Some(elem), None)?),
            None => TupleStructBuilder::Compound(self.compound(len, None)?),
        })
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<SeqBuilder> {
        self.seq(len, None, Some(variant))
    }

    fn serialize_map(self, len: Option<usize>) -> Result<MapBuilder> {
        self.compound(len.unwrap_or(0), None)
    }

    fn serialize_struct(self, name: &'static str, len: usize) -> Result<MapBuilder> {
        if name == NAMED {
            return Err(named_off_root());
        }
        self.compound(len, None)
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<MapBuilder> {
        self.compound(len, Some(variant))
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}
