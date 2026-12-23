use std::borrow::{Borrow, Cow};
use std::cell::Cell;

use serde::de::{self, DeserializeSeed, Visitor};

use super::read::{ByteSeq, KeyDe, KeyText, UnitVariant, check_len, visit_bytes, visit_text};
use super::{
    BYTE_ARRAY, COMPOUND, INT_ARRAY, LIST, LONG_ARRAY, NAMED, RECURSION_LIMIT, VALUE,
    deserialize_methods, hand_off, named_off_root, no_tag, single_entry, tuple::visit_tuple,
};
use crate::error::unexpected_type;
use crate::options::{Budget, Depth};
use crate::split::Container;
use crate::value::discard;
use crate::{Compound, Error, Key, List, Result, Tag, Value, compound, list};

pub(crate) trait Tree<'de>: Sized {
    type List: Borrow<List>;
    type Compound: Borrow<Compound>;
    type Key;
    type Items: ExactSizeIterator<Item: Into<Node<'de, Self>>>;
    type Entries: ExactSizeIterator<Item = (Self::Key, Self::Value)>;
    type Value: Into<Node<'de, Self>>;

    fn items(list: Self::List) -> Self::Items;

    fn entries(map: Self::Compound) -> Self::Entries;

    fn key(key: Self::Key) -> impl KeyText<'de>;

    fn into_list(list: Self::List) -> List;

    fn into_compound(map: Self::Compound) -> Compound;

    fn discard(node: Node<'de, Self>);
}

pub(crate) enum Owned {}

impl<'de> Tree<'de> for Owned {
    type List = List;
    type Compound = Compound;
    type Key = Key;
    type Items = list::IntoIter;
    type Entries = compound::IntoIter;
    type Value = Value;

    fn items(list: List) -> list::IntoIter {
        list.into_iter()
    }

    fn entries(map: Compound) -> compound::IntoIter {
        map.into_iter()
    }

    fn key(key: Key) -> impl KeyText<'de> {
        key
    }

    fn into_list(list: List) -> List {
        list
    }

    fn into_compound(map: Compound) -> Compound {
        map
    }

    fn discard(node: Node<'de, Self>) {
        discard(node.into_value());
    }
}

pub(crate) enum Borrowed {}

impl<'de> Tree<'de> for Borrowed {
    type List = &'de List;
    type Compound = &'de Compound;
    type Key = &'de Key;
    type Items = ListItems<'de>;
    type Entries = compound::Iter<'de>;
    type Value = &'de Value;

    fn items(list: &'de List) -> ListItems<'de> {
        ListItems { list, next: 0 }
    }

    fn entries(map: &'de Compound) -> compound::Iter<'de> {
        map.iter()
    }

    fn key(key: &'de Key) -> impl KeyText<'de> {
        Cow::Borrowed(key.as_bytes())
    }

    fn into_list(list: &'de List) -> List {
        list.clone()
    }

    fn into_compound(map: &'de Compound) -> Compound {
        map.clone()
    }

    fn discard(_: Node<'de, Self>) {}
}

pub(crate) enum Node<'de, T: Tree<'de>> {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Cow<'de, [u8]>),
    String(Cow<'de, [u8]>),
    List(T::List),
    Compound(T::Compound),
    IntArray(Cow<'de, [i32]>),
    LongArray(Cow<'de, [i64]>),
}

impl From<Value> for Node<'_, Owned> {
    fn from(value: Value) -> Self {
        match value {
            Value::Byte(v) => Node::Byte(v),
            Value::Short(v) => Node::Short(v),
            Value::Int(v) => Node::Int(v),
            Value::Long(v) => Node::Long(v),
            Value::Float(v) => Node::Float(v),
            Value::Double(v) => Node::Double(v),
            Value::ByteArray(v) => Node::ByteArray(Cow::Owned(v)),
            Value::String(v) => Node::String(Cow::Owned(v.into())),
            Value::List(list) => Node::List(list),
            Value::Compound(map) => Node::Compound(map),
            Value::IntArray(v) => Node::IntArray(Cow::Owned(v)),
            Value::LongArray(v) => Node::LongArray(Cow::Owned(v)),
        }
    }
}

impl<'de> From<&'de Value> for Node<'de, Borrowed> {
    fn from(value: &'de Value) -> Self {
        match value {
            Value::Byte(v) => Node::Byte(*v),
            Value::Short(v) => Node::Short(*v),
            Value::Int(v) => Node::Int(*v),
            Value::Long(v) => Node::Long(*v),
            Value::Float(v) => Node::Float(*v),
            Value::Double(v) => Node::Double(*v),
            Value::ByteArray(v) => Node::ByteArray(Cow::Borrowed(v)),
            Value::String(v) => Node::String(Cow::Borrowed(v)),
            Value::List(list) => Node::List(list),
            Value::Compound(map) => Node::Compound(map),
            Value::IntArray(v) => Node::IntArray(Cow::Borrowed(v)),
            Value::LongArray(v) => Node::LongArray(Cow::Borrowed(v)),
        }
    }
}

impl<'de, T: Tree<'de>> Node<'de, T> {
    fn tag(&self) -> Tag {
        match self {
            Node::Byte(_) => Tag::Byte,
            Node::Short(_) => Tag::Short,
            Node::Int(_) => Tag::Int,
            Node::Long(_) => Tag::Long,
            Node::Float(_) => Tag::Float,
            Node::Double(_) => Tag::Double,
            Node::ByteArray(_) => Tag::ByteArray,
            Node::String(_) => Tag::String,
            Node::List(_) => Tag::List,
            Node::Compound(_) => Tag::Compound,
            Node::IntArray(_) => Tag::IntArray,
            Node::LongArray(_) => Tag::LongArray,
        }
    }

    fn check_depth(&self, depth: Depth) -> Result<()> {
        match self {
            Node::List(list) => Container::List(list.borrow()).check_depth(depth),
            Node::Compound(map) => Container::Compound(map.borrow()).check_depth(depth),
            _ => Ok(()),
        }
    }

    fn into_value(self) -> Value {
        match self {
            Node::Byte(v) => Value::Byte(v),
            Node::Short(v) => Value::Short(v),
            Node::Int(v) => Value::Int(v),
            Node::Long(v) => Value::Long(v),
            Node::Float(v) => Value::Float(v),
            Node::Double(v) => Value::Double(v),
            Node::ByteArray(v) => Value::ByteArray(v.into_owned()),
            Node::String(v) => Value::String(v.into_owned().into()),
            Node::List(list) => Value::List(T::into_list(list)),
            Node::Compound(map) => Value::Compound(T::into_compound(map)),
            Node::IntArray(v) => Value::IntArray(v.into_owned()),
            Node::LongArray(v) => Value::LongArray(v.into_owned()),
        }
    }
}

pub(crate) struct ListItems<'de> {
    list: &'de List,
    next: usize,
}

impl<'de> Iterator for ListItems<'de> {
    type Item = Node<'de, Borrowed>;

    fn next(&mut self) -> Option<Self::Item> {
        let i = self.next;
        let node = match self.list {
            List::End => return None,
            List::Byte(v) => Node::Byte(*v.get(i)?),
            List::Short(v) => Node::Short(*v.get(i)?),
            List::Int(v) => Node::Int(*v.get(i)?),
            List::Long(v) => Node::Long(*v.get(i)?),
            List::Float(v) => Node::Float(*v.get(i)?),
            List::Double(v) => Node::Double(*v.get(i)?),
            List::ByteArray(v) => Node::ByteArray(Cow::Borrowed(v.get(i)?)),
            List::String(v) => Node::String(Cow::Borrowed(v.get(i)?)),
            List::List(v) => Node::List(v.get(i)?),
            List::Compound(v) => Node::Compound(v.get(i)?),
            List::IntArray(v) => Node::IntArray(Cow::Borrowed(v.get(i)?)),
            List::LongArray(v) => Node::LongArray(Cow::Borrowed(v.get(i)?)),
        };
        self.next += 1;
        Some(node)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.list.len() - self.next;
        (left, Some(left))
    }
}

impl ExactSizeIterator for ListItems<'_> {}

#[derive(Clone, Copy)]
struct Memory<'b>(&'b Cell<Budget>);

impl Memory<'_> {
    fn charge<T>(self) -> Result<()> {
        let mut budget = self.0.get();
        budget.charge(size_of::<T>())?;
        self.0.set(budget);
        Ok(())
    }
}

struct Counted<'b, S> {
    seq: S,
    memory: Memory<'b>,
}

impl<'de, S: de::SeqAccess<'de, Error = Error>> de::SeqAccess<'de> for Counted<'_, S> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        let element = self.seq.next_element_seed(seed)?;
        if element.is_some() {
            self.memory.charge::<T::Value>()?;
        }
        Ok(element)
    }

    fn size_hint(&self) -> Option<usize> {
        self.seq.size_hint()
    }
}

fn visit_nums<'de, V: Visitor<'de>, N: Copy + de::IntoDeserializer<'de, Error>>(
    items: Cow<'de, [N]>,
    memory: Memory<'_>,
    visitor: V,
) -> Result<V::Value> {
    match items {
        Cow::Borrowed(items) => count_nums(items.iter().copied(), memory, visitor),
        Cow::Owned(items) => count_nums(items.into_iter(), memory, visitor),
    }
}

fn count_nums<'de, V: Visitor<'de>, N: de::IntoDeserializer<'de, Error>>(
    items: impl Iterator<Item = N>,
    memory: Memory<'_>,
    visitor: V,
) -> Result<V::Value> {
    visitor.visit_seq(Counted {
        seq: de::value::SeqDeserializer::<_, Error>::new(items),
        memory,
    })
}

pub(crate) struct TreeDe<'b, 'de, T: Tree<'de>> {
    node: Node<'de, T>,
    depth: Depth,
    memory: Memory<'b>,
}

impl<'b, 'de, T: Tree<'de>> TreeDe<'b, 'de, T> {
    pub(crate) fn new(
        node: impl Into<Node<'de, T>>,
        depth: Depth,
        memory: &'b Cell<Budget>,
    ) -> Self {
        TreeDe {
            node: node.into(),
            depth,
            memory: Memory(memory),
        }
    }

    fn mismatch(&self, expected: Tag) -> Error {
        unexpected_type(expected, self.node.tag())
    }

    fn byte(&self) -> Result<i8> {
        match self.node {
            Node::Byte(v) => Ok(v),
            _ => Err(self.mismatch(Tag::Byte)),
        }
    }

    fn seq<V: Visitor<'de>>(self, visitor: V, expected: Option<usize>) -> Result<V::Value> {
        match self.node {
            Node::List(list) => {
                check_len(expected, list.borrow().len())?;
                self.depth.check()?;
                visitor.visit_seq(Counted {
                    seq: ListSeq::<T> {
                        items: T::items(list),
                        depth: self.depth.nested(1),
                        memory: self.memory,
                    },
                    memory: self.memory,
                })
            }
            Node::ByteArray(bytes) => {
                check_len(expected, bytes.len())?;
                visitor.visit_seq(Counted {
                    seq: ByteSeq::new(bytes),
                    memory: self.memory,
                })
            }
            _ => Err(self.mismatch(Tag::List)),
        }
    }

    fn map(self, inline_values: bool) -> Result<MapDe<'b, 'de, T>> {
        let Node::Compound(map) = self.node else {
            return Err(self.mismatch(Tag::Compound));
        };
        self.depth.check()?;
        Ok(MapDe {
            entries: T::entries(map),
            value: None,
            inline_values,
            depth: self.depth.nested(1),
            memory: self.memory,
        })
    }

    fn tuple_entries<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value> {
        visit_tuple(self.map(true)?, name, len, visitor)
    }

    fn whole(self, expected: Option<Tag>) -> Result<Value> {
        if let Some(expected) = expected
            && self.node.tag() != expected
        {
            return Err(self.mismatch(expected));
        }
        self.node.check_depth(self.depth)?;
        Ok(self.node.into_value())
    }
}

macro_rules! nums {
    ($($method:ident => $variant:ident, $visit:ident, |$v:ident| $conv:expr;)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
            match self.node {
                Node::$variant($v) => visitor.$visit($conv),
                _ => Err(self.mismatch(Tag::$variant)),
            }
        }
    )*};
}

macro_rules! no_tags {
    ($($method:ident => $name:literal;)*) => {$(
        fn $method<V: Visitor<'de>>(self, _: V) -> Result<V::Value> {
            Err(no_tag($name))
        }
    )*};
}

impl<'de, T: Tree<'de>> de::Deserializer<'de> for TreeDe<'_, 'de, T> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.node {
            Node::Byte(v) => visitor.visit_i8(v),
            Node::Short(v) => visitor.visit_i16(v),
            Node::Int(v) => visitor.visit_i32(v),
            Node::Long(v) => visitor.visit_i64(v),
            Node::Float(v) => visitor.visit_f32(v),
            Node::Double(v) => visitor.visit_f64(v),
            Node::String(s) => visit_text(s, visitor, false),
            Node::IntArray(ints) => visit_nums(ints, self.memory, visitor),
            Node::LongArray(longs) => visit_nums(longs, self.memory, visitor),
            Node::ByteArray(_) | Node::List(_) => self.seq(visitor, None),
            Node::Compound(_) => self.deserialize_map(visitor),
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.node {
            Node::Byte(v) => visitor.visit_bool(v != 0),
            _ => Err(self.mismatch(Tag::Byte)),
        }
    }

    fn deserialize_i8<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_i8(self.byte()?)
    }

    fn deserialize_u8<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_u8(self.byte()?.cast_unsigned())
    }

    nums! {
        deserialize_i16 => Short, visit_i16, |v| v;
        deserialize_u16 => Short, visit_u16, |v| v.cast_unsigned();
        deserialize_i32 => Int, visit_i32, |v| v;
        deserialize_u32 => Int, visit_u32, |v| v.cast_unsigned();
        deserialize_i64 => Long, visit_i64, |v| v;
        deserialize_u64 => Long, visit_u64, |v| v.cast_unsigned();
        deserialize_f32 => Float, visit_f32, |v| v;
        deserialize_f64 => Double, visit_f64, |v| v;
    }

    no_tags! {
        deserialize_i128 => "i128";
        deserialize_u128 => "u128";
        deserialize_char => "char";
        deserialize_unit => "()";
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.node {
            Node::String(s) => visit_text(s, visitor, true),
            _ => Err(self.mismatch(Tag::String)),
        }
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.deserialize_str(visitor)
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.node {
            Node::String(s) => visit_bytes(s, visitor),
            Node::ByteArray(bytes) => visit_bytes(bytes, visitor),
            Node::List(list) if list.borrow().is_empty() => visitor.visit_borrowed_bytes(&[]),
            _ => Err(self.mismatch(Tag::ByteArray)),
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
        if self.node.tag() != Tag::Compound {
            return Err(self.mismatch(Tag::Compound));
        }
        self.node.check_depth(self.depth)?;
        visitor.visit_unit()
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        match name {
            VALUE => hand_off(self.whole(None)?, visitor),
            COMPOUND => hand_off(self.whole(Some(Tag::Compound))?, visitor),
            LIST => hand_off(self.whole(Some(Tag::List))?, visitor),
            BYTE_ARRAY => match self.node {
                Node::ByteArray(bytes) => visit_bytes(bytes, visitor),
                _ => Err(self.mismatch(Tag::ByteArray)),
            },
            INT_ARRAY => match self.node {
                Node::IntArray(ints) => visit_nums(ints, self.memory, visitor),
                _ => Err(self.mismatch(Tag::IntArray)),
            },
            LONG_ARRAY => match self.node {
                Node::LongArray(longs) => visit_nums(longs, self.memory, visitor),
                _ => Err(self.mismatch(Tag::LongArray)),
            },
            _ => visitor.visit_newtype_struct(self),
        }
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.seq(visitor, None)
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value> {
        match self.node {
            Node::Compound(_) => self.tuple_entries("tuple", len, visitor),
            _ => self.seq(visitor, Some(len)),
        }
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value> {
        match self.node {
            Node::List(_) | Node::ByteArray(_) => self.seq(visitor, Some(len)),
            _ => self.tuple_entries(name, len, visitor),
        }
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_map(self.map(false)?)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        if name == NAMED {
            return Err(named_off_root());
        }
        let map = self.map(true)?;
        visitor.visit_map(map).map_err(|e| e.in_container(name))
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        match self.node {
            Node::String(s) => visitor.visit_enum(UnitVariant(s)),
            Node::Compound(_) => {
                let mut map = self.map(true)?;
                if map.entries.len() != 1 {
                    return Err(single_entry());
                }
                let Some((key, value)) = map.entries.next() else {
                    return Err(single_entry());
                };
                visitor.visit_enum(VariantDe {
                    key: T::key(key).into_cow(),
                    value: TreeDe::new(value, map.depth, map.memory.0),
                })
            }
            _ => Err(self.mismatch(Tag::String)),
        }
        .map_err(|e| e.in_container(name))
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.node {
            Node::String(s) => visit_text(s, visitor, false),
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        T::discard(self.node);
        visitor.visit_unit()
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

struct ListSeq<'b, 'de, T: Tree<'de>> {
    items: T::Items,
    depth: Depth,
    memory: Memory<'b>,
}

impl<'de, T: Tree<'de>> de::SeqAccess<'de> for ListSeq<'_, 'de, T> {
    type Error = Error;

    fn next_element_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<Option<S::Value>> {
        let Some(item) = self.items.next() else {
            return Ok(None);
        };
        seed.deserialize(TreeDe::new(item, self.depth, self.memory.0))
            .map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len())
    }
}

struct MapDe<'b, 'de, T: Tree<'de>> {
    entries: T::Entries,
    value: Option<T::Value>,
    inline_values: bool,
    depth: Depth,
    memory: Memory<'b>,
}

impl<'de, T: Tree<'de>> de::MapAccess<'de> for MapDe<'_, 'de, T> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        let Some((key, value)) = self.entries.next() else {
            return Ok(None);
        };
        self.value = Some(value);
        if !self.inline_values {
            self.memory.charge::<K::Value>()?;
        }
        seed.deserialize(KeyDe(T::key(key))).map(Some)
    }

    fn next_value_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<S::Value> {
        let value = self.value.take().ok_or_else(|| {
            <Error as de::Error>::custom("a compound value was read before its key")
        })?;
        if !self.inline_values {
            self.memory.charge::<S::Value>()?;
        }
        seed.deserialize(TreeDe::new(value, self.depth, self.memory.0))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.entries.len())
    }
}

struct VariantDe<'b, 'de, T: Tree<'de>> {
    key: Cow<'de, [u8]>,
    value: TreeDe<'b, 'de, T>,
}

impl<'b, 'de, T: Tree<'de>> de::EnumAccess<'de> for VariantDe<'b, 'de, T> {
    type Error = Error;
    type Variant = TreeDe<'b, 'de, T>;

    fn variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<(S::Value, Self::Variant)> {
        Ok((seed.deserialize(KeyDe(self.key))?, self.value))
    }
}

impl<'de, T: Tree<'de>> de::VariantAccess<'de> for TreeDe<'_, 'de, T> {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        Ok(())
    }

    fn newtype_variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<S::Value> {
        seed.deserialize(self)
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value> {
        de::Deserializer::deserialize_tuple(self, len, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        de::Deserializer::deserialize_struct(self, "", fields, visitor)
    }
}

macro_rules! tree_deserializer {
    ($(#[$doc:meta])* $ty:ty => |$this:ident| $tree:ident, $root:expr) => {
        $(#[$doc])*
        impl<'de> de::Deserializer<'de> for $ty {
            type Error = Error;

            deserialize_methods!(tree_deserializer @forward $this, $tree, $root;);

            tree_deserializer! {
                @forward $this, $tree, $root;
                deserialize_option();
                deserialize_newtype_struct(name: &'static str);
                deserialize_struct(name: &'static str, fields: &'static [&'static str]);
            }

            fn is_human_readable(&self) -> bool {
                false
            }
        }

        impl<'de> de::IntoDeserializer<'de, Error> for $ty {
            type Deserializer = Self;

            fn into_deserializer(self) -> Self {
                self
            }
        }
    };
    (@forward $this:ident, $tree:ident, $root:expr; $($method:ident($($arg:ident: $t:ty),*);)*) => {$(
        fn $method<V: Visitor<'de>>(self, $($arg: $t,)* visitor: V) -> Result<V::Value> {
            let $this = self;
            let memory = Cell::new(Budget::unlimited());
            TreeDe::<$tree>::new($root, Depth::new(RECURSION_LIMIT), &memory)
                .$method($($arg,)* visitor)
        }
    )*};
}

tree_deserializer! {
    /// Deserializes the value into any `Deserialize` type, the same way as
    /// [`from_value`](super::from_value).
    ///
    /// This lets a [`Value`] be used as a deserializer, such as in a `deserialize_with`
    /// helper or through [`IntoDeserializer`](de::IntoDeserializer). The depth limit is
    /// [`RECURSION_LIMIT`], and [`from_value_with`](super::from_value_with) can set a
    /// different one. Deserializing from a `&Value` keeps the value instead of consuming it.
    ///
    /// # Examples
    ///
    /// ```
    /// use nbt::Value;
    /// use serde::Deserialize;
    /// use serde::de::IntoDeserializer;
    ///
    /// #[derive(Deserialize, Debug, PartialEq)]
    /// struct Pos {
    ///     x: i32,
    ///     y: i32,
    /// }
    ///
    /// let value = Value::from(nbt::compound! { "x" => 1, "y" => 64 });
    /// let pos = Pos::deserialize(value.into_deserializer())?;
    /// assert_eq!(pos, Pos { x: 1, y: 64 });
    /// # Ok::<(), nbt::Error>(())
    /// ```
    Value => |value| Owned, value
}

tree_deserializer! {
    /// Deserializes the same way as [`from_value_ref`](super::from_value_ref), borrowing
    /// strings and byte arrays from the value instead of consuming it.
    ///
    /// # Examples
    ///
    /// ```
    /// use nbt::Value;
    /// use serde::Deserialize;
    /// use serde::de::IntoDeserializer;
    ///
    /// #[derive(Deserialize, Debug, PartialEq)]
    /// struct Item<'a> {
    ///     id: &'a str,
    ///     count: i8,
    /// }
    ///
    /// let value = Value::from(nbt::compound! { "id" => "minecraft:stone", "count" => 3i8 });
    /// let item = Item::deserialize((&value).into_deserializer())?;
    /// assert_eq!(item, Item { id: "minecraft:stone", count: 3 });
    /// assert_eq!(value.get("count"), Some(&Value::Byte(3)));
    /// # Ok::<(), nbt::Error>(())
    /// ```
    &'de Value => |value| Borrowed, value
}

tree_deserializer! {
    /// Deserializes the same way as a `&Value` holding the compound.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use serde::Deserialize;
    ///
    /// let compound = nbt::compound! { "a" => "x", "b" => "y" };
    /// let map = BTreeMap::<&str, &str>::deserialize(&compound)?;
    /// assert_eq!(map["b"], "y");
    /// # Ok::<(), nbt::Error>(())
    /// ```
    &'de Compound => |map| Borrowed, Node::Compound(map)
}

tree_deserializer! {
    /// Deserializes the same way as a `&Value` holding the list.
    ///
    /// # Examples
    ///
    /// ```
    /// use nbt::List;
    /// use serde::Deserialize;
    ///
    /// let list = List::from(vec![1i32, 2, 3]);
    /// assert_eq!(Vec::<i32>::deserialize(&list)?, [1, 2, 3]);
    /// # Ok::<(), nbt::Error>(())
    /// ```
    &'de List => |list| Borrowed, Node::List(list)
}
