use std::fmt;

use bstr::BStr;
use serde::de::{self, DeserializeSeed, MapAccess, Visitor};

use crate::{Error, ErrorKind, Result};

pub(crate) fn visit_tuple<'de, A, V>(
    map: A,
    name: &'static str,
    len: usize,
    visitor: V,
) -> Result<V::Value>
where
    A: MapAccess<'de, Error = Error>,
    V: Visitor<'de>,
{
    let mut entries = TupleAccess {
        map,
        key: None,
        index: 0,
        len,
    };
    let visited = visitor.visit_seq(&mut entries);
    visited
        .and_then(|value| entries.finish().map(|()| value))
        .map_err(|e| e.in_container(name))
}

struct TupleAccess<A> {
    map: A,
    key: Option<TupleKey>,
    index: usize,
    len: usize,
}

impl<'de, A: MapAccess<'de, Error = Error>> TupleAccess<A> {
    fn finish(&mut self) -> Result<()> {
        while let Some(key) = self.next_key()? {
            if key.index.is_some_and(|index| index < self.index) {
                return Err(key.unknown());
            }
        }
        Ok(())
    }

    fn next_key(&mut self) -> Result<Option<TupleKey>> {
        match self.key.take() {
            Some(key) => Ok(Some(key)),
            None => self.map.next_key_seed(TupleKeySeed),
        }
    }
}

impl<'de, A: MapAccess<'de, Error = Error>> de::SeqAccess<'de> for TupleAccess<A> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        if self.index == self.len {
            return Ok(None);
        }
        let key = self.next_key()?;
        if key
            .as_ref()
            .is_some_and(|key| key.index == Some(self.index))
        {
            self.index += 1;
            return self.map.next_value_seed(seed).map(Some);
        }
        match (seed.deserialize(Missing), key) {
            (Ok(value), key) => {
                self.key = key;
                self.index += 1;
                Ok(Some(value))
            }
            (Err(_), Some(key)) => Err(key.unknown()),
            (Err(_), None) => Ok(None),
        }
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.len - self.index)
    }
}

struct TupleKey {
    index: Option<usize>,
    other: String,
}

impl TupleKey {
    fn unknown(self) -> Error {
        Error::new(ErrorKind::UnknownField {
            field: self.index.map_or(self.other, |index| index.to_string()),
            container: None,
        })
    }
}

struct TupleKeySeed;

impl<'de> DeserializeSeed<'de> for TupleKeySeed {
    type Value = TupleKey;

    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<TupleKey, D::Error> {
        d.deserialize_bytes(self)
    }
}

impl Visitor<'_> for TupleKeySeed {
    type Value = TupleKey;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a compound key")
    }

    fn visit_bytes<E: de::Error>(self, key: &[u8]) -> Result<TupleKey, E> {
        let index = tuple_index(key);
        Ok(TupleKey {
            index,
            other: match index {
                Some(_) => String::new(),
                None => BStr::new(key).to_string(),
            },
        })
    }
}

fn tuple_index(key: &[u8]) -> Option<usize> {
    let leading_zero = key.len() > 1 && key.starts_with(b"0");
    if leading_zero || !key.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(key).ok()?.parse().ok()
}

struct Missing;

impl<'de> de::Deserializer<'de> for Missing {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value> {
        Err(de::Error::custom("missing tuple element"))
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_none()
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        unit unit_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}
