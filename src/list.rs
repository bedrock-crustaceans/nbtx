//! The [`List`] type, along with its iterators and [`PushError`].

use std::fmt;
use std::hash::{Hash, Hasher};
use std::iter::FusedIterator;

use bstr::BString;

use crate::value::{float_eq, hash_bytes, hash_f32, hash_f64, hash_len_prefixed};
use crate::{ByteArray, Compound, Error, ErrorKind, IntArray, LongArray, Tag, Value};

/// An NBT list, holding elements that all have the same tag.
///
/// Each variant stores its elements directly, keeping the element tag even when the list is
/// empty. [`List::End`] is the untyped empty list, and is not equal to an empty list of any
/// other tag since the two are encoded differently.
///
/// ```
/// use nbt::{List, Tag, Value};
///
/// let mut list = List::default();
/// list.push(1i32)?;
/// list.push(2i32)?;
/// assert_eq!(list.element_tag(), Tag::Int);
/// assert_eq!(list.as_ints(), Some(&[1, 2][..]));
/// let err = list.push("three").unwrap_err();
/// assert_eq!(err.value, Value::from("three"));
/// # Ok::<(), nbt::list::PushError>(())
/// ```
#[derive(Debug, Default)]
#[cfg_attr(feature = "facet", derive(facet::Facet))]
#[repr(u8)]
pub enum List {
    /// An empty list without an element tag.
    #[default]
    End,
    /// A list of bytes.
    Byte(Vec<i8>),
    /// A list of shorts.
    Short(Vec<i16>),
    /// A list of ints.
    Int(Vec<i32>),
    /// A list of longs.
    Long(Vec<i64>),
    /// A list of floats.
    Float(Vec<f32>),
    /// A list of doubles.
    Double(Vec<f64>),
    /// A list of byte arrays.
    ByteArray(Vec<Vec<u8>>),
    /// A list of strings.
    String(Vec<BString>),
    /// A list of lists, which may each have a different element tag.
    List(Vec<List>),
    /// A list of compounds.
    Compound(Vec<Compound>),
    /// A list of int arrays.
    IntArray(Vec<Vec<i32>>),
    /// A list of long arrays.
    LongArray(Vec<Vec<i64>>),
}

macro_rules! for_each_variant {
    ($self:expr, $v:ident => $body:expr, End => $end:expr) => {
        match $self {
            List::End => $end,
            List::Byte($v) => $body,
            List::Short($v) => $body,
            List::Int($v) => $body,
            List::Long($v) => $body,
            List::Float($v) => $body,
            List::Double($v) => $body,
            List::ByteArray($v) => $body,
            List::String($v) => $body,
            List::List($v) => $body,
            List::Compound($v) => $body,
            List::IntArray($v) => $body,
            List::LongArray($v) => $body,
        }
    };
}

macro_rules! accessors {
    ($($variant:ident: $ty:ty => $as:ident, $as_mut:ident, $into:ident;)+) => {$(
        #[doc = concat!("Returns the elements if this is a list of `", stringify!($variant), "`, or an empty slice if this is an empty list of any element tag.")]
        #[inline]
        #[must_use]
        pub fn $as(&self) -> Option<&[$ty]> {
            match self {
                List::$variant(v) => Some(v),
                other if other.is_empty() => Some(&[]),
                _ => None,
            }
        }

        #[doc = concat!("Returns the elements mutably if this is a list of `", stringify!($variant), "`, which an empty list with another element tag is not.")]
        #[inline]
        pub fn $as_mut(&mut self) -> Option<&mut Vec<$ty>> {
            match self {
                List::$variant(v) => Some(v),
                _ => None,
            }
        }

        #[doc = concat!("Converts into the elements if this is a list of `", stringify!($variant), "` or an empty list of any element tag, returning `self` as the error otherwise.")]
        #[inline]
        #[allow(clippy::missing_errors_doc)]
        pub fn $into(self) -> Result<Vec<$ty>, Self> {
            match self {
                List::$variant(v) => Ok(v),
                other if other.is_empty() => Ok(Vec::new()),
                other => Err(other),
            }
        }
    )+};
}

impl List {
    /// Drops the list without recursion, avoiding a stack overflow on deeply nested values.
    ///
    /// See [Deep values](crate::Value#deep-values).
    pub fn drop_iterative(self) {
        crate::value::drop_iterative(vec![Value::List(self)]);
    }

    /// Creates an empty list with the element tag `tag`, or [`List::End`] for [`Tag::End`].
    #[must_use]
    pub fn empty(tag: Tag) -> Self {
        match tag {
            Tag::End => List::End,
            Tag::Byte => List::Byte(Vec::new()),
            Tag::Short => List::Short(Vec::new()),
            Tag::Int => List::Int(Vec::new()),
            Tag::Long => List::Long(Vec::new()),
            Tag::Float => List::Float(Vec::new()),
            Tag::Double => List::Double(Vec::new()),
            Tag::ByteArray => List::ByteArray(Vec::new()),
            Tag::String => List::String(Vec::new()),
            Tag::List => List::List(Vec::new()),
            Tag::Compound => List::Compound(Vec::new()),
            Tag::IntArray => List::IntArray(Vec::new()),
            Tag::LongArray => List::LongArray(Vec::new()),
        }
    }

    /// Returns the tag of the elements, or [`Tag::End`] for [`List::End`].
    #[must_use]
    pub fn element_tag(&self) -> Tag {
        match self {
            List::End => Tag::End,
            List::Byte(_) => Tag::Byte,
            List::Short(_) => Tag::Short,
            List::Int(_) => Tag::Int,
            List::Long(_) => Tag::Long,
            List::Float(_) => Tag::Float,
            List::Double(_) => Tag::Double,
            List::ByteArray(_) => Tag::ByteArray,
            List::String(_) => Tag::String,
            List::List(_) => Tag::List,
            List::Compound(_) => Tag::Compound,
            List::IntArray(_) => Tag::IntArray,
            List::LongArray(_) => Tag::LongArray,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        for_each_variant!(self, v => v.len(), End => 0)
    }

    /// Returns `true` if the list has no elements, regardless of its element tag.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Removes every element, keeping the element tag.
    pub fn clear(&mut self) {
        for_each_variant!(self, v => v.clear(), End => {});
    }

    /// Appends `value` to the list, giving a [`List::End`] the tag of its first element.
    ///
    /// # Errors
    ///
    /// Fails with a [`PushError`] holding `value` if its tag does not match the element tag.
    pub fn push(&mut self, value: impl Into<Value>) -> Result<(), PushError> {
        let value = value.into();
        if let List::End = self {
            *self = List::empty(value.tag());
        }
        match (&mut *self, value) {
            (List::Byte(items), Value::Byte(v)) => items.push(v),
            (List::Short(items), Value::Short(v)) => items.push(v),
            (List::Int(items), Value::Int(v)) => items.push(v),
            (List::Long(items), Value::Long(v)) => items.push(v),
            (List::Float(items), Value::Float(v)) => items.push(v),
            (List::Double(items), Value::Double(v)) => items.push(v),
            (List::ByteArray(items), Value::ByteArray(v)) => items.push(v),
            (List::String(items), Value::String(v)) => items.push(v),
            (List::List(items), Value::List(v)) => items.push(v),
            (List::Compound(items), Value::Compound(v)) => items.push(v),
            (List::IntArray(items), Value::IntArray(v)) => items.push(v),
            (List::LongArray(items), Value::LongArray(v)) => items.push(v),
            (this, value) => {
                return Err(PushError {
                    value,
                    expected: this.element_tag(),
                });
            }
        }
        Ok(())
    }

    pub fn pop(&mut self) -> Option<Value> {
        Some(match self {
            List::End => return None,
            List::Byte(v) => Value::Byte(v.pop()?),
            List::Short(v) => Value::Short(v.pop()?),
            List::Int(v) => Value::Int(v.pop()?),
            List::Long(v) => Value::Long(v.pop()?),
            List::Float(v) => Value::Float(v.pop()?),
            List::Double(v) => Value::Double(v.pop()?),
            List::ByteArray(v) => Value::ByteArray(v.pop()?),
            List::String(v) => Value::String(v.pop()?),
            List::List(v) => Value::List(v.pop()?),
            List::Compound(v) => Value::Compound(v.pop()?),
            List::IntArray(v) => Value::IntArray(v.pop()?),
            List::LongArray(v) => Value::LongArray(v.pop()?),
        })
    }

    /// Returns a copy of the element at `index` as a [`Value`].
    ///
    /// Elements are not stored as `Value`s, so they can only be borrowed through the typed
    /// accessors such as [`as_compounds`](Self::as_compounds).
    #[must_use]
    #[doc(alias = "get")]
    pub fn get_cloned(&self, index: usize) -> Option<Value> {
        Some(match self {
            List::End => return None,
            List::Byte(v) => Value::Byte(*v.get(index)?),
            List::Short(v) => Value::Short(*v.get(index)?),
            List::Int(v) => Value::Int(*v.get(index)?),
            List::Long(v) => Value::Long(*v.get(index)?),
            List::Float(v) => Value::Float(*v.get(index)?),
            List::Double(v) => Value::Double(*v.get(index)?),
            List::ByteArray(v) => Value::ByteArray(v.get(index)?.clone()),
            List::String(v) => Value::String(v.get(index)?.clone()),
            List::List(v) => Value::List(v.get(index)?.clone()),
            List::Compound(v) => Value::Compound(v.get(index)?.clone()),
            List::IntArray(v) => Value::IntArray(v.get(index)?.clone()),
            List::LongArray(v) => Value::LongArray(v.get(index)?.clone()),
        })
    }

    /// Returns an iterator over copies of the elements, as with [`get_cloned`](Self::get_cloned).
    #[doc(alias = "iter")]
    pub fn iter_cloned(&self) -> IterCloned<'_> {
        IterCloned {
            list: self,
            front: 0,
            back: self.len(),
        }
    }

    accessors! {
        Byte: i8 => as_bytes, as_bytes_mut, into_bytes;
        Short: i16 => as_shorts, as_shorts_mut, into_shorts;
        Int: i32 => as_ints, as_ints_mut, into_ints;
        Long: i64 => as_longs, as_longs_mut, into_longs;
        Float: f32 => as_floats, as_floats_mut, into_floats;
        Double: f64 => as_doubles, as_doubles_mut, into_doubles;
        ByteArray: Vec<u8> => as_byte_arrays, as_byte_arrays_mut, into_byte_arrays;
        String: BString => as_strings, as_strings_mut, into_strings;
        List: List => as_lists, as_lists_mut, into_lists;
        Compound: Compound => as_compounds, as_compounds_mut, into_compounds;
        IntArray: Vec<i32> => as_int_arrays, as_int_arrays_mut, into_int_arrays;
        LongArray: Vec<i64> => as_long_arrays, as_long_arrays_mut, into_long_arrays;
    }
}

impl TryFrom<Vec<Value>> for List {
    type Error = Error;

    /// Collects values that all have the same tag, giving [`List::End`] for an empty vector.
    ///
    /// Fails with [`ErrorKind::HeterogeneousList`] if the tags differ.
    fn try_from(values: Vec<Value>) -> Result<Self, Error> {
        let mut out = List::End;
        for value in values {
            out.push(value)?;
        }
        Ok(out)
    }
}

/// The error returned by [`List::push`], handing back the rejected value.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PushError {
    /// The value that did not match the element tag.
    pub value: Value,
    /// The list's element tag.
    pub expected: Tag,
}

impl fmt::Display for PushError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "list of {} cannot hold {}",
            self.expected,
            self.value.tag()
        )
    }
}

impl std::error::Error for PushError {}

impl From<PushError> for Error {
    fn from(e: PushError) -> Self {
        Error::new(ErrorKind::HeterogeneousList {
            expected: e.expected,
            found: e.value.tag(),
        })
    }
}

macro_rules! impl_from_seq {
    ($($ty:ty => $variant:ident),+ $(,)?) => {$(
        impl From<Vec<$ty>> for List {
            #[inline]
            fn from(items: Vec<$ty>) -> Self {
                List::$variant(items.into_iter().map(Into::into).collect())
            }
        }

        impl From<&[$ty]> for List {
            #[inline]
            fn from(items: &[$ty]) -> Self {
                List::$variant(items.iter().cloned().map(Into::into).collect())
            }
        }

        impl<const N: usize> From<[$ty; N]> for List {
            #[inline]
            fn from(items: [$ty; N]) -> Self {
                List::$variant(items.into_iter().map(Into::into).collect())
            }
        }
    )+};
}

impl_from_seq!(
    i8 => Byte,
    i16 => Short,
    i32 => Int,
    i64 => Long,
    f32 => Float,
    f64 => Double,
    BString => String,
    String => String,
    &str => String,
    Compound => Compound,
    List => List,
    Vec<u8> => ByteArray,
    ByteArray => ByteArray,
    IntArray => IntArray,
    LongArray => LongArray,
);

fn floats_eq<T: Copy + Into<f64>>(lhs: &[T], rhs: &[T]) -> bool {
    lhs.len() == rhs.len() && lhs.iter().zip(rhs).all(|(l, r)| float_eq(*l, *r))
}

macro_rules! impl_slice_eq {
    ($($ty:ty => $variant:ident, $eq:expr;)+) => {$(
        impl PartialEq<[$ty]> for List {
            #[inline]
            fn eq(&self, rhs: &[$ty]) -> bool {
                matches!(self, List::$variant(l) if $eq(l, rhs))
            }
        }

        impl PartialEq<&[$ty]> for List {
            #[inline]
            fn eq(&self, rhs: &&[$ty]) -> bool {
                *self == **rhs
            }
        }

        impl PartialEq<Vec<$ty>> for List {
            #[inline]
            fn eq(&self, rhs: &Vec<$ty>) -> bool {
                *self == **rhs
            }
        }
    )+};
}

impl_slice_eq! {
    i8 => Byte, <[i8]>::eq;
    i16 => Short, <[i16]>::eq;
    i32 => Int, <[i32]>::eq;
    i64 => Long, <[i64]>::eq;
    f32 => Float, floats_eq;
    f64 => Double, floats_eq;
}

impl PartialEq for List {
    fn eq(&self, rhs: &List) -> bool {
        match (self, rhs) {
            (List::End, List::End) => true,
            (List::Byte(l), List::Byte(r)) => l == r,
            (List::Short(l), List::Short(r)) => l == r,
            (List::Int(l), List::Int(r)) => l == r,
            (List::Long(l), List::Long(r)) => l == r,
            (List::Float(l), List::Float(r)) => floats_eq(l, r),
            (List::Double(l), List::Double(r)) => floats_eq(l, r),
            (List::ByteArray(l), List::ByteArray(r)) => l == r,
            (List::String(l), List::String(r)) => l == r,
            (List::List(l), List::List(r)) => l == r,
            (List::Compound(l), List::Compound(r)) => l == r,
            (List::IntArray(l), List::IntArray(r)) => l == r,
            (List::LongArray(l), List::LongArray(r)) => l == r,
            _ => false,
        }
    }
}

impl Eq for List {}

impl Hash for List {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u8(self.element_tag().into());
        state.write_usize(self.len());
        match self {
            List::End => {}
            List::Byte(v) => i8::hash_slice(v, state),
            List::Short(v) => i16::hash_slice(v, state),
            List::Int(v) => i32::hash_slice(v, state),
            List::Long(v) => i64::hash_slice(v, state),
            List::Float(v) => v.iter().for_each(|f| hash_f32(*f, state)),
            List::Double(v) => v.iter().for_each(|f| hash_f64(*f, state)),
            List::ByteArray(v) => v.iter().for_each(|b| hash_bytes(b, state)),
            List::String(v) => v.iter().for_each(|s| hash_bytes(s, state)),
            List::List(v) => List::hash_slice(v, state),
            List::Compound(v) => Compound::hash_slice(v, state),
            List::IntArray(v) => v.iter().for_each(|a| hash_len_prefixed(a, state)),
            List::LongArray(v) => v.iter().for_each(|a| hash_len_prefixed(a, state)),
        }
    }
}

/// An iterator over copies of a [`List`]'s elements, returned by [`List::iter_cloned`].
#[derive(Debug, Clone)]
pub struct IterCloned<'a> {
    list: &'a List,
    front: usize,
    back: usize,
}

impl Iterator for IterCloned<'_> {
    type Item = Value;

    fn next(&mut self) -> Option<Value> {
        if self.front == self.back {
            return None;
        }
        let value = self.list.get_cloned(self.front);
        self.front += 1;
        value
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.back - self.front;
        (remaining, Some(remaining))
    }
}

impl DoubleEndedIterator for IterCloned<'_> {
    fn next_back(&mut self) -> Option<Value> {
        if self.front == self.back {
            return None;
        }
        self.back -= 1;
        self.list.get_cloned(self.back)
    }
}

impl ExactSizeIterator for IterCloned<'_> {}

impl FusedIterator for IterCloned<'_> {}

/// An owning iterator over a [`List`]'s elements.
#[derive(Debug, Clone)]
pub struct IntoIter(Inner);

#[derive(Debug, Clone)]
enum Inner {
    End,
    Byte(std::vec::IntoIter<i8>),
    Short(std::vec::IntoIter<i16>),
    Int(std::vec::IntoIter<i32>),
    Long(std::vec::IntoIter<i64>),
    Float(std::vec::IntoIter<f32>),
    Double(std::vec::IntoIter<f64>),
    ByteArray(std::vec::IntoIter<Vec<u8>>),
    String(std::vec::IntoIter<BString>),
    List(std::vec::IntoIter<List>),
    Compound(std::vec::IntoIter<Compound>),
    IntArray(std::vec::IntoIter<Vec<i32>>),
    LongArray(std::vec::IntoIter<Vec<i64>>),
}

macro_rules! inner_dispatch {
    ($self:expr, $it:ident => $body:expr) => {
        match $self {
            Inner::End => None,
            Inner::Byte($it) => $body.map(Value::Byte),
            Inner::Short($it) => $body.map(Value::Short),
            Inner::Int($it) => $body.map(Value::Int),
            Inner::Long($it) => $body.map(Value::Long),
            Inner::Float($it) => $body.map(Value::Float),
            Inner::Double($it) => $body.map(Value::Double),
            Inner::ByteArray($it) => $body.map(Value::ByteArray),
            Inner::String($it) => $body.map(Value::String),
            Inner::List($it) => $body.map(Value::List),
            Inner::Compound($it) => $body.map(Value::Compound),
            Inner::IntArray($it) => $body.map(Value::IntArray),
            Inner::LongArray($it) => $body.map(Value::LongArray),
        }
    };
}

impl Iterator for IntoIter {
    type Item = Value;

    fn next(&mut self) -> Option<Value> {
        inner_dispatch!(&mut self.0, it => it.next())
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl DoubleEndedIterator for IntoIter {
    fn next_back(&mut self) -> Option<Value> {
        inner_dispatch!(&mut self.0, it => it.next_back())
    }
}

impl ExactSizeIterator for IntoIter {
    fn len(&self) -> usize {
        match &self.0 {
            Inner::End => 0,
            Inner::Byte(it) => it.len(),
            Inner::Short(it) => it.len(),
            Inner::Int(it) => it.len(),
            Inner::Long(it) => it.len(),
            Inner::Float(it) => it.len(),
            Inner::Double(it) => it.len(),
            Inner::ByteArray(it) => it.len(),
            Inner::String(it) => it.len(),
            Inner::List(it) => it.len(),
            Inner::Compound(it) => it.len(),
            Inner::IntArray(it) => it.len(),
            Inner::LongArray(it) => it.len(),
        }
    }
}

impl FusedIterator for IntoIter {}

impl IntoIterator for List {
    type Item = Value;
    type IntoIter = IntoIter;

    fn into_iter(self) -> IntoIter {
        IntoIter(match self {
            List::End => Inner::End,
            List::Byte(v) => Inner::Byte(v.into_iter()),
            List::Short(v) => Inner::Short(v.into_iter()),
            List::Int(v) => Inner::Int(v.into_iter()),
            List::Long(v) => Inner::Long(v.into_iter()),
            List::Float(v) => Inner::Float(v.into_iter()),
            List::Double(v) => Inner::Double(v.into_iter()),
            List::ByteArray(v) => Inner::ByteArray(v.into_iter()),
            List::String(v) => Inner::String(v.into_iter()),
            List::List(v) => Inner::List(v.into_iter()),
            List::Compound(v) => Inner::Compound(v.into_iter()),
            List::IntArray(v) => Inner::IntArray(v.into_iter()),
            List::LongArray(v) => Inner::LongArray(v.into_iter()),
        })
    }
}
