use bstr::{BStr, BString};

#[cfg(any(feature = "serde", feature = "facet"))]
use crate::Error;
#[cfg(binary)]
use crate::Tag;
#[cfg(any(feature = "serde", feature = "facet"))]
use crate::options::Depth;
use crate::{Compound, List, Value};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Split<L, C> {
    Leaf(L),
    Container(C),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Container<L, C> {
    List(L),
    Compound(C),
}

pub(crate) type ContainerRef<'a> = Container<&'a List, &'a Compound>;

pub(crate) type Nested<'a> = Container<&'a [List], &'a [Compound]>;

impl From<Container<List, Compound>> for Value {
    fn from(container: Container<List, Compound>) -> Value {
        match container {
            Container::List(list) => Value::List(list),
            Container::Compound(map) => Value::Compound(map),
        }
    }
}

#[cfg(any(feature = "serde", feature = "facet"))]
impl ContainerRef<'_> {
    pub(crate) fn check_depth(self, depth: Depth) -> Result<(), Error> {
        let mut stack = vec![(self, depth)];
        while let Some((container, depth)) = stack.pop() {
            depth.check()?;
            let children = depth.nested(1);
            match container {
                Container::List(list) => match list.split() {
                    Split::Leaf(_) => {}
                    Split::Container(Container::List(items)) => {
                        stack.extend(items.iter().map(|list| (Container::List(list), children)));
                    }
                    Split::Container(Container::Compound(items)) => {
                        stack.extend(items.iter().map(|map| (Container::Compound(map), children)));
                    }
                },
                Container::Compound(map) => {
                    stack.extend(
                        map.values()
                            .filter_map(Value::as_container)
                            .map(|c| (c, children)),
                    );
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Leaf<'a> {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(&'a [u8]),
    String(&'a BStr),
    IntArray(&'a [i32]),
    LongArray(&'a [i64]),
}

impl Leaf<'_> {
    pub(crate) fn to_value(self) -> Value {
        match self {
            Leaf::Byte(v) => Value::Byte(v),
            Leaf::Short(v) => Value::Short(v),
            Leaf::Int(v) => Value::Int(v),
            Leaf::Long(v) => Value::Long(v),
            Leaf::Float(v) => Value::Float(v),
            Leaf::Double(v) => Value::Double(v),
            Leaf::ByteArray(v) => Value::ByteArray(v.to_vec()),
            Leaf::String(v) => Value::String(BString::from(v)),
            Leaf::IntArray(v) => Value::IntArray(v.to_vec()),
            Leaf::LongArray(v) => Value::LongArray(v.to_vec()),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum LeafList<'a> {
    End,
    Byte(&'a [i8]),
    Short(&'a [i16]),
    Int(&'a [i32]),
    Long(&'a [i64]),
    Float(&'a [f32]),
    Double(&'a [f64]),
    ByteArray(&'a [Vec<u8>]),
    String(&'a [BString]),
    IntArray(&'a [Vec<i32>]),
    LongArray(&'a [Vec<i64>]),
}

impl LeafList<'_> {
    pub(crate) fn to_list(self) -> List {
        match self {
            LeafList::End => List::End,
            LeafList::Byte(v) => List::Byte(v.to_vec()),
            LeafList::Short(v) => List::Short(v.to_vec()),
            LeafList::Int(v) => List::Int(v.to_vec()),
            LeafList::Long(v) => List::Long(v.to_vec()),
            LeafList::Float(v) => List::Float(v.to_vec()),
            LeafList::Double(v) => List::Double(v.to_vec()),
            LeafList::ByteArray(v) => List::ByteArray(v.to_vec()),
            LeafList::String(v) => List::String(v.to_vec()),
            LeafList::IntArray(v) => List::IntArray(v.to_vec()),
            LeafList::LongArray(v) => List::LongArray(v.to_vec()),
        }
    }
}

#[cfg(binary)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeafTag {
    Byte,
    Short,
    Int,
    Long,
    Float,
    Double,
    ByteArray,
    String,
    IntArray,
    LongArray,
}

#[cfg(binary)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TagKind {
    End,
    Leaf(LeafTag),
    List,
    Compound,
}

#[cfg(binary)]
impl Tag {
    #[inline]
    pub(crate) fn kind(self) -> TagKind {
        match self {
            Tag::End => TagKind::End,
            Tag::Byte => TagKind::Leaf(LeafTag::Byte),
            Tag::Short => TagKind::Leaf(LeafTag::Short),
            Tag::Int => TagKind::Leaf(LeafTag::Int),
            Tag::Long => TagKind::Leaf(LeafTag::Long),
            Tag::Float => TagKind::Leaf(LeafTag::Float),
            Tag::Double => TagKind::Leaf(LeafTag::Double),
            Tag::ByteArray => TagKind::Leaf(LeafTag::ByteArray),
            Tag::String => TagKind::Leaf(LeafTag::String),
            Tag::List => TagKind::List,
            Tag::Compound => TagKind::Compound,
            Tag::IntArray => TagKind::Leaf(LeafTag::IntArray),
            Tag::LongArray => TagKind::Leaf(LeafTag::LongArray),
        }
    }
}

impl Value {
    #[inline]
    pub(crate) fn split(&self) -> Split<Leaf<'_>, ContainerRef<'_>> {
        Split::Leaf(match self {
            Value::Byte(v) => Leaf::Byte(*v),
            Value::Short(v) => Leaf::Short(*v),
            Value::Int(v) => Leaf::Int(*v),
            Value::Long(v) => Leaf::Long(*v),
            Value::Float(v) => Leaf::Float(*v),
            Value::Double(v) => Leaf::Double(*v),
            Value::ByteArray(v) => Leaf::ByteArray(v),
            Value::String(v) => Leaf::String(v.as_ref()),
            Value::IntArray(v) => Leaf::IntArray(v),
            Value::LongArray(v) => Leaf::LongArray(v),
            Value::List(list) => return Split::Container(Container::List(list)),
            Value::Compound(map) => return Split::Container(Container::Compound(map)),
        })
    }

    #[inline]
    pub(crate) fn as_container(&self) -> Option<ContainerRef<'_>> {
        match self {
            Value::List(list) => Some(Container::List(list)),
            Value::Compound(map) => Some(Container::Compound(map)),
            _ => None,
        }
    }

    #[cfg(feature = "facet")]
    pub(crate) fn check_depth(&self, depth: Depth) -> Result<(), Error> {
        match self.as_container() {
            Some(container) => container.check_depth(depth),
            None => Ok(()),
        }
    }
}

impl List {
    #[inline]
    pub(crate) fn split(&self) -> Split<LeafList<'_>, Nested<'_>> {
        Split::Leaf(match self {
            List::End => LeafList::End,
            List::Byte(v) => LeafList::Byte(v),
            List::Short(v) => LeafList::Short(v),
            List::Int(v) => LeafList::Int(v),
            List::Long(v) => LeafList::Long(v),
            List::Float(v) => LeafList::Float(v),
            List::Double(v) => LeafList::Double(v),
            List::ByteArray(v) => LeafList::ByteArray(v),
            List::String(v) => LeafList::String(v),
            List::IntArray(v) => LeafList::IntArray(v),
            List::LongArray(v) => LeafList::LongArray(v),
            List::List(items) => return Split::Container(Container::List(items)),
            List::Compound(items) => return Split::Container(Container::Compound(items)),
        })
    }
}
