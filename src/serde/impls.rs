use std::fmt;
use std::marker::PhantomData;

use bstr::BString;
use serde::de::{self, DeserializeSeed, Visitor};
use serde::ser::{SerializeMap, SerializeStruct, SerializeTupleStruct};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::handoff::take_handoff;
use super::{BYTE_ARRAY, COMPOUND, INT_ARRAY, LIST, LIST_OF, LONG_ARRAY, NAMED, STRING, VALUE};
use crate::{ByteArray, Compound, IntArray, Key, List, LongArray, Named, Tag, Value};

struct Text<'a>(&'a [u8]);

impl Serialize for Text<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match std::str::from_utf8(self.0) {
            Ok(text) => s.serialize_str(text),
            Err(_) => s.serialize_newtype_struct(STRING, &Bytes(self.0)),
        }
    }
}

struct Bytes<'a>(&'a [u8]);

impl Serialize for Bytes<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(self.0)
    }
}

struct Nums<'a, T>(&'static str, &'a [T]);

impl<T: Serialize> Serialize for Nums<'_, T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_newtype_struct(self.0, self.1)
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Value::Byte(v) => s.serialize_i8(*v),
            Value::Short(v) => s.serialize_i16(*v),
            Value::Int(v) => s.serialize_i32(*v),
            Value::Long(v) => s.serialize_i64(*v),
            Value::Float(v) => s.serialize_f32(*v),
            Value::Double(v) => s.serialize_f64(*v),
            Value::ByteArray(v) => s.serialize_bytes(v),
            Value::String(v) => Text(v).serialize(s),
            Value::List(v) => v.serialize(s),
            Value::Compound(v) => v.serialize(s),
            Value::IntArray(v) => s.serialize_newtype_struct(INT_ARRAY, v),
            Value::LongArray(v) => s.serialize_newtype_struct(LONG_ARRAY, v),
        }
    }
}

impl Serialize for Compound {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.len()))?;
        for (key, value) in self {
            map.serialize_entry(&Text(key), value)?;
        }
        map.end()
    }
}

impl Serialize for List {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let name = LIST_OF[usize::from(u8::from(self.element_tag()))];
        let mut t = s.serialize_tuple_struct(name, self.len())?;
        macro_rules! each {
            ($items:expr, |$x:ident| $v:expr) => {
                for $x in $items {
                    t.serialize_field($v)?;
                }
            };
        }
        match self {
            List::End => {}
            List::Byte(items) => each!(items, |x| x),
            List::Short(items) => each!(items, |x| x),
            List::Int(items) => each!(items, |x| x),
            List::Long(items) => each!(items, |x| x),
            List::Float(items) => each!(items, |x| x),
            List::Double(items) => each!(items, |x| x),
            List::ByteArray(items) => each!(items, |x| &Bytes(x)),
            List::String(items) => each!(items, |x| &Text(x)),
            List::List(items) => each!(items, |x| x),
            List::Compound(items) => each!(items, |x| x),
            List::IntArray(items) => each!(items, |x| &Nums(INT_ARRAY, x)),
            List::LongArray(items) => each!(items, |x| &Nums(LONG_ARRAY, x)),
        }
        t.end()
    }
}

macro_rules! typed_array {
    ($name:ident, $elem:ty, $token:ident) => {
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_newtype_struct($token, &self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                struct ArrayVisitor;

                impl<'de> Visitor<'de> for ArrayVisitor {
                    type Value = $name;

                    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                        f.write_str(concat!("an ", stringify!($name)))
                    }

                    fn visit_newtype_struct<D: Deserializer<'de>>(
                        self,
                        d: D,
                    ) -> Result<$name, D::Error> {
                        Vec::<$elem>::deserialize(d).map($name)
                    }

                    fn visit_seq<A: de::SeqAccess<'de>>(
                        self,
                        mut seq: A,
                    ) -> Result<$name, A::Error> {
                        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
                        while let Some(item) = seq.next_element()? {
                            items.push(item);
                        }
                        Ok($name(items))
                    }
                }

                d.deserialize_newtype_struct($token, ArrayVisitor)
            }
        }
    };
}

impl Serialize for ByteArray {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(&self.0)
    }
}

impl<'de> Deserialize<'de> for ByteArray {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct ByteArrayVisitor;

        impl<'de> Visitor<'de> for ByteArrayVisitor {
            type Value = ByteArray;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a ByteArray")
            }

            fn visit_newtype_struct<D: Deserializer<'de>>(
                self,
                d: D,
            ) -> Result<ByteArray, D::Error> {
                d.deserialize_byte_buf(self)
            }

            fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<ByteArray, E> {
                Ok(ByteArray(v.to_vec()))
            }

            fn visit_byte_buf<E: de::Error>(self, v: Vec<u8>) -> Result<ByteArray, E> {
                Ok(ByteArray(v))
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<ByteArray, A::Error> {
                let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
                while let Some(item) = seq.next_element()? {
                    items.push(item);
                }
                Ok(ByteArray(items))
            }
        }

        d.deserialize_newtype_struct(BYTE_ARRAY, ByteArrayVisitor)
    }
}

typed_array!(IntArray, i32, INT_ARRAY);
typed_array!(LongArray, i64, LONG_ARRAY);

impl<T: Serialize> Serialize for Named<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut st = s.serialize_struct(NAMED, 2)?;
        st.serialize_field("name", &Text(&self.name))?;
        st.serialize_field("value", &self.value)?;
        st.end()
    }
}

struct TextSeed<T = BString>(PhantomData<T>);

const TEXT: TextSeed = TextSeed(PhantomData);

impl<'de, T> DeserializeSeed<'de> for TextSeed<T>
where
    T: for<'a> From<&'a str> + From<String> + for<'a> From<&'a [u8]> + From<Vec<u8>>,
{
    type Value = T;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<T, D::Error> {
        d.deserialize_byte_buf(self)
    }
}

impl<T> Visitor<'_> for TextSeed<T>
where
    T: for<'a> From<&'a str> + From<String> + for<'a> From<&'a [u8]> + From<Vec<u8>>,
{
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a string")
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<T, E> {
        Ok(v.into())
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<T, E> {
        Ok(v.into())
    }

    fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<T, E> {
        Ok(v.into())
    }

    fn visit_byte_buf<E: de::Error>(self, v: Vec<u8>) -> Result<T, E> {
        Ok(v.into())
    }
}

/// Serializes as a string if the key is valid UTF-8, and as bytes otherwise.
impl Serialize for Key {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Text(self.as_bytes()).serialize(s)
    }
}

/// Deserializes from either a string or bytes.
impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Key, D::Error> {
        TextSeed(PhantomData).deserialize(d)
    }
}

struct ValueVisitor;

impl<'de> Visitor<'de> for ValueVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an NBT value")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Byte(i8::from(v)))
    }

    fn visit_i8<E: de::Error>(self, v: i8) -> Result<Value, E> {
        Ok(Value::Byte(v))
    }

    fn visit_i16<E: de::Error>(self, v: i16) -> Result<Value, E> {
        Ok(Value::Short(v))
    }

    fn visit_i32<E: de::Error>(self, v: i32) -> Result<Value, E> {
        Ok(Value::Int(v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Value, E> {
        Ok(Value::Long(v))
    }

    fn visit_u8<E: de::Error>(self, v: u8) -> Result<Value, E> {
        Ok(Value::Byte(v.cast_signed()))
    }

    fn visit_u16<E: de::Error>(self, v: u16) -> Result<Value, E> {
        Ok(Value::Short(v.cast_signed()))
    }

    fn visit_u32<E: de::Error>(self, v: u32) -> Result<Value, E> {
        Ok(Value::Int(v.cast_signed()))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Value, E> {
        Ok(Value::Long(v.cast_signed()))
    }

    fn visit_f32<E: de::Error>(self, v: f32) -> Result<Value, E> {
        Ok(Value::Float(v))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
        Ok(Value::Double(v))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.into()))
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v.into()))
    }

    fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Value, E> {
        Ok(Value::ByteArray(v.to_vec()))
    }

    fn visit_byte_buf<E: de::Error>(self, v: Vec<u8>) -> Result<Value, E> {
        Ok(Value::ByteArray(v))
    }

    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        Value::deserialize(d)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        d.deserialize_any(self)
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut bytes = Vec::new();
        let mut items = Vec::new();
        while let Some(elem) = seq.next_element_seed(ElemSeed)? {
            match elem {
                Elem::Byte(b) if items.is_empty() => bytes.push(b),
                Elem::Byte(b) => items.push(Value::Byte(b.cast_signed())),
                Elem::Value(v) => {
                    items.extend(bytes.drain(..).map(|b| Value::Byte(b.cast_signed())));
                    items.push(v);
                }
            }
        }
        if !bytes.is_empty() {
            return Ok(Value::ByteArray(bytes));
        }
        collect_list(items).map(Value::List)
    }

    fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<Value, A::Error> {
        CompoundVisitor.visit_map(map).map(Value::Compound)
    }

    fn visit_enum<A: de::EnumAccess<'de>>(self, data: A) -> Result<Value, A::Error> {
        take_handoff(data)
    }
}

fn collect_list<E: de::Error>(mut items: Vec<Value>) -> Result<List, E> {
    widen_numbers(&mut items);
    fill_empty_byte_arrays(&mut items);
    let mut list = List::End;
    for item in items {
        list.push(item).map_err(E::custom)?;
    }
    Ok(list)
}

fn fill_empty_byte_arrays(items: &mut [Value]) {
    let empty = Value::List(List::End);
    if items.iter().any(|item| item.tag() == Tag::ByteArray) {
        for item in items.iter_mut().filter(|item| **item == empty) {
            *item = Value::ByteArray(Vec::new());
        }
    }
}

fn widen_numbers(items: &mut [Value]) {
    let mut ints = None;
    let mut floats = None;
    for item in &*items {
        match item.tag() {
            tag @ (Tag::Byte | Tag::Short | Tag::Int | Tag::Long) => ints = ints.max(Some(tag)),
            tag @ (Tag::Float | Tag::Double) => floats = floats.max(Some(tag)),
            _ => return,
        }
    }
    let target = match (ints, floats) {
        (Some(tag), None) | (None, Some(tag)) => tag,
        (Some(_), Some(_)) => Tag::Double,
        (None, None) => return,
    };
    for item in items {
        if let Some(wide) = widened(item, target) {
            *item = wide;
        }
    }
}

#[allow(clippy::cast_precision_loss)]
fn widened(value: &Value, target: Tag) -> Option<Value> {
    Some(match (target, value) {
        (Tag::Short, &Value::Byte(v)) => Value::Short(v.into()),
        (Tag::Int, &Value::Byte(v)) => Value::Int(v.into()),
        (Tag::Int, &Value::Short(v)) => Value::Int(v.into()),
        (Tag::Long, &Value::Byte(v)) => Value::Long(v.into()),
        (Tag::Long, &Value::Short(v)) => Value::Long(v.into()),
        (Tag::Long, &Value::Int(v)) => Value::Long(v.into()),
        (Tag::Double, &Value::Byte(v)) => Value::Double(v.into()),
        (Tag::Double, &Value::Short(v)) => Value::Double(v.into()),
        (Tag::Double, &Value::Int(v)) => Value::Double(v.into()),
        (Tag::Double, &Value::Long(v)) => Value::Double(v as f64),
        (Tag::Double, &Value::Float(v)) => Value::Double(v.into()),
        _ => return None,
    })
}

enum Elem {
    Byte(u8),
    Value(Value),
}

struct ElemSeed;

impl<'de> DeserializeSeed<'de> for ElemSeed {
    type Value = Elem;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Elem, D::Error> {
        d.deserialize_newtype_struct(VALUE, ElemSeed)
    }
}

macro_rules! elem_forward {
    ($($method:ident($t:ty);)*) => {$(
        fn $method<E: de::Error>(self, v: $t) -> Result<Elem, E> {
            ValueVisitor.$method(v).map(Elem::Value)
        }
    )*};
}

impl<'de> Visitor<'de> for ElemSeed {
    type Value = Elem;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        ValueVisitor.expecting(f)
    }

    fn visit_u8<E: de::Error>(self, v: u8) -> Result<Elem, E> {
        Ok(Elem::Byte(v))
    }

    elem_forward! {
        visit_bool(bool);
        visit_i8(i8);
        visit_i16(i16);
        visit_i32(i32);
        visit_i64(i64);
        visit_u16(u16);
        visit_u32(u32);
        visit_u64(u64);
        visit_f32(f32);
        visit_f64(f64);
        visit_str(&str);
        visit_string(String);
        visit_bytes(&[u8]);
        visit_byte_buf(Vec<u8>);
    }

    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Elem, D::Error> {
        Value::deserialize(d).map(Elem::Value)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, d: D) -> Result<Elem, D::Error> {
        d.deserialize_any(self)
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, seq: A) -> Result<Elem, A::Error> {
        ValueVisitor.visit_seq(seq).map(Elem::Value)
    }

    fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<Elem, A::Error> {
        ValueVisitor.visit_map(map).map(Elem::Value)
    }

    fn visit_enum<A: de::EnumAccess<'de>>(self, data: A) -> Result<Elem, A::Error> {
        take_handoff(data).map(Elem::Value)
    }
}

fn handoff_mismatch<E: de::Error>(expected: &str, other: &Value) -> E {
    E::custom(format_args!("expected {expected}, found {}", other.tag()))
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_newtype_struct(VALUE, ValueVisitor)
    }
}

struct EntryKey;

impl<'de> DeserializeSeed<'de> for EntryKey {
    type Value = Key;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Key, D::Error> {
        d.deserialize_any(TextSeed(PhantomData))
    }
}

struct CompoundVisitor;

impl<'de> Visitor<'de> for CompoundVisitor {
    type Value = Compound;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an NBT compound")
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, d: D) -> Result<Compound, D::Error> {
        d.deserialize_map(self)
    }

    fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Compound, A::Error> {
        let mut out = Compound::new();
        while let Some(key) = map.next_key_seed(EntryKey)? {
            let value: Value = map.next_value()?;
            out.insert(key, value);
        }
        Ok(out)
    }

    fn visit_enum<A: de::EnumAccess<'de>>(self, data: A) -> Result<Compound, A::Error> {
        match take_handoff(data)? {
            Value::Compound(map) => Ok(map),
            other => Err(handoff_mismatch("a compound", &other)),
        }
    }
}

impl<'de> Deserialize<'de> for Compound {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_newtype_struct(COMPOUND, CompoundVisitor)
    }
}

struct ListVisitor;

impl<'de> Visitor<'de> for ListVisitor {
    type Value = List;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an NBT list")
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, d: D) -> Result<List, D::Error> {
        d.deserialize_seq(self)
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<List, A::Error> {
        let mut items = Vec::new();
        while let Some(value) = seq.next_element()? {
            items.push(value);
        }
        collect_list(items)
    }

    fn visit_enum<A: de::EnumAccess<'de>>(self, data: A) -> Result<List, A::Error> {
        match take_handoff(data)? {
            Value::List(list) => Ok(list),
            other => Err(handoff_mismatch("a list", &other)),
        }
    }
}

impl<'de> Deserialize<'de> for List {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_newtype_struct(LIST, ListVisitor)
    }
}

enum NamedField {
    Name,
    Value,
    Other,
}

impl<'de> Deserialize<'de> for NamedField {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct FieldVisitor;

        impl Visitor<'_> for FieldVisitor {
            type Value = NamedField;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("`name` or `value`")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<NamedField, E> {
                self.visit_bytes(v.as_bytes())
            }

            fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<NamedField, E> {
                Ok(match v {
                    b"name" => NamedField::Name,
                    b"value" => NamedField::Value,
                    _ => NamedField::Other,
                })
            }
        }

        d.deserialize_identifier(FieldVisitor)
    }
}

struct NamedVisitor<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for NamedVisitor<T> {
    type Value = Named<T>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a named root")
    }

    fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Named<T>, A::Error> {
        let mut name = None;
        let mut value = None;
        while let Some(field) = map.next_key()? {
            match field {
                NamedField::Name if name.is_some() => {
                    return Err(de::Error::duplicate_field("name"));
                }
                NamedField::Name => name = Some(map.next_value_seed(TEXT)?),
                NamedField::Value if value.is_some() => {
                    return Err(de::Error::duplicate_field("value"));
                }
                NamedField::Value => value = Some(map.next_value()?),
                NamedField::Other => {
                    map.next_value::<de::IgnoredAny>()?;
                }
            }
        }
        Ok(Named {
            name: name.ok_or_else(|| de::Error::missing_field("name"))?,
            value: value.ok_or_else(|| de::Error::missing_field("value"))?,
        })
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Named<T>, A::Error> {
        struct Name(BString);

        impl<'de> Deserialize<'de> for Name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                TEXT.deserialize(d).map(Name)
            }
        }

        let Name(name) = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(0, &self))?;
        let value = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(1, &self))?;
        Ok(Named { name, value })
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Named<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_struct(NAMED, &["name", "value"], NamedVisitor(PhantomData))
    }
}
