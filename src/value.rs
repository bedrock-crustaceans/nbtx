use std::hash::{Hash, Hasher};

use bstr::{BStr, BString};

use crate::{ByteArray, Compound, IntArray, List, LongArray, Tag};

/// A dynamically typed NBT value, for documents whose structure is not known in advance.
///
/// A `Value` keeps the exact tag of every node and stores strings as [`BString`], so any
/// document can be decoded and encoded again without losing data, even with strings that are
/// not valid UTF-8.
///
/// # Equality
///
/// `Value` implements `Eq` and `Hash`. Floats compare as usual, except that all `NaN`s are
/// equal to each other, and compounds compare regardless of key order.
///
/// ```
/// use nbt::{Value, compound};
///
/// let mut value = Value::from(compound! { "name" => "Steve", "health" => 20.0f32 });
/// assert_eq!(value.get("health").and_then(Value::as_float), Some(20.0));
/// value.as_compound_mut().unwrap().insert("level", 3);
/// assert_eq!(value.tag(), nbt::Tag::Compound);
/// ```
///
/// # Deep values
///
/// Decoding, encoding and cloning work at any depth without recursion. Dropping, comparing,
/// hashing and `Debug` formatting do recurse, but stay within a 1 MiB stack (the main
/// thread's size on Windows) at the default depth limit of 512, set by
/// [`DecodeOptions::DEFAULT_MAX_DEPTH`](crate::DecodeOptions::DEFAULT_MAX_DEPTH).
///
/// Values that decoding itself discards, such as after an error, are dropped without
/// recursion. The exception is a failed typed decode with `nbt::facet` or `nbt::serde`,
/// which drops the partially built type as usual, so limits far above the default are only
/// safe there for trusted input.
///
/// When decoding with a much higher limit, values should be dropped with
/// [`Value::drop_iterative`], for example from a wrapper type:
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{DecodeOptions, Encoding, Value};
///
/// struct Deep(Option<Value>);
///
/// impl Drop for Deep {
///     fn drop(&mut self) {
///         if let Some(value) = self.0.take() {
///             value.drop_iterative();
///         }
///     }
/// }
///
/// let depth = 100_000;
/// let mut bytes = vec![10, 0, 0];
/// for _ in 1..depth {
///     bytes.extend([10, 0, 1, b'c']);
/// }
/// bytes.extend(std::iter::repeat_n(0, depth));
/// let options = DecodeOptions::new().with_max_depth(depth);
/// let value = Deep(Some(nbt::from_slice_with(&bytes, Encoding::BigEndian, &options)?));
/// drop(value);
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
#[derive(Debug)]
#[cfg_attr(feature = "facet", derive(facet::Facet))]
#[repr(u8)]
pub enum Value {
    /// A signed 8-bit integer.
    Byte(i8),
    /// A signed 16-bit integer.
    Short(i16),
    /// A signed 32-bit integer.
    Int(i32),
    /// A signed 64-bit integer.
    Long(i64),
    /// A 32-bit float.
    Float(f32),
    /// A 64-bit float.
    Double(f64),
    /// An array of bytes, stored as `u8`.
    ///
    /// NBT bytes are signed, and a single [`Byte`](Self::Byte) or a [`List::Byte`] holds
    /// `i8`, but byte arrays are usually raw data and use `u8` instead.
    ByteArray(Vec<u8>),
    /// A string, stored as raw bytes that are usually but not always valid UTF-8.
    String(BString),
    /// A list of values that all have the same tag.
    List(List),
    /// A map from keys to values, kept in insertion order.
    Compound(Compound),
    /// An array of 32-bit integers.
    IntArray(Vec<i32>),
    /// An array of 64-bit integers.
    LongArray(Vec<i64>),
}

macro_rules! scalar_accessors {
    ($($variant:ident: $ty:ty => $is:ident, $as:ident, $as_mut:ident, $into:ident;)+) => {$(
        #[doc = concat!("Returns `true` if this is a `", stringify!($variant), "`.")]
        #[inline]
        #[must_use]
        pub fn $is(&self) -> bool {
            matches!(self, Value::$variant(_))
        }

        #[doc = concat!("Returns the contents if this is a `", stringify!($variant), "`.")]
        #[inline]
        #[must_use]
        pub fn $as(&self) -> Option<$ty> {
            match *self {
                Value::$variant(v) => Some(v),
                _ => None,
            }
        }

        #[doc = concat!("Returns a mutable reference to the contents if this is a `", stringify!($variant), "`.")]
        #[inline]
        pub fn $as_mut(&mut self) -> Option<&mut $ty> {
            match self {
                Value::$variant(v) => Some(v),
                _ => None,
            }
        }

        #[doc = concat!("Converts into the contents if this is a `", stringify!($variant), "`, returning `self` as the error otherwise.")]
        #[inline]
        #[allow(clippy::missing_errors_doc)]
        pub fn $into(self) -> Result<$ty, Self> {
            match self {
                Value::$variant(v) => Ok(v),
                other => Err(other),
            }
        }
    )+};
}

macro_rules! container_accessors {
    ($($variant:ident: $owned:ty, $borrowed:ty => $is:ident, $as:ident, $as_mut:ident, $into:ident;)+) => {$(
        #[doc = concat!("Returns `true` if this is a `", stringify!($variant), "`.")]
        #[inline]
        #[must_use]
        pub fn $is(&self) -> bool {
            matches!(self, Value::$variant(_))
        }

        #[doc = concat!("Returns the contents if this is a `", stringify!($variant), "`.")]
        #[inline]
        #[must_use]
        pub fn $as(&self) -> Option<&$borrowed> {
            match self {
                Value::$variant(v) => Some(<$owned as std::borrow::Borrow<$borrowed>>::borrow(v)),
                _ => None,
            }
        }

        #[doc = concat!("Returns a mutable reference to the contents if this is a `", stringify!($variant), "`.")]
        #[inline]
        pub fn $as_mut(&mut self) -> Option<&mut $owned> {
            match self {
                Value::$variant(v) => Some(v),
                _ => None,
            }
        }

        #[doc = concat!("Converts into the contents if this is a `", stringify!($variant), "`, returning `self` as the error otherwise.")]
        #[inline]
        #[allow(clippy::missing_errors_doc)]
        pub fn $into(self) -> Result<$owned, Self> {
            match self {
                Value::$variant(v) => Ok(v),
                other => Err(other),
            }
        }
    )+};
}

impl Value {
    /// Drops the value without recursion, avoiding a stack overflow on deeply nested values.
    ///
    /// See [Deep values](Self#deep-values).
    pub fn drop_iterative(self) {
        drop_iterative(vec![self]);
    }

    #[must_use]
    pub fn tag(&self) -> Tag {
        match self {
            Value::Byte(_) => Tag::Byte,
            Value::Short(_) => Tag::Short,
            Value::Int(_) => Tag::Int,
            Value::Long(_) => Tag::Long,
            Value::Float(_) => Tag::Float,
            Value::Double(_) => Tag::Double,
            Value::ByteArray(_) => Tag::ByteArray,
            Value::String(_) => Tag::String,
            Value::List(_) => Tag::List,
            Value::Compound(_) => Tag::Compound,
            Value::IntArray(_) => Tag::IntArray,
            Value::LongArray(_) => Tag::LongArray,
        }
    }

    scalar_accessors! {
        Byte: i8 => is_byte, as_byte, as_byte_mut, into_byte;
        Short: i16 => is_short, as_short, as_short_mut, into_short;
        Int: i32 => is_int, as_int, as_int_mut, into_int;
        Long: i64 => is_long, as_long, as_long_mut, into_long;
        Float: f32 => is_float, as_float, as_float_mut, into_float;
        Double: f64 => is_double, as_double, as_double_mut, into_double;
    }

    container_accessors! {
        ByteArray: Vec<u8>, [u8] => is_byte_array, as_byte_array, as_byte_array_mut, into_byte_array;
        String: BString, BStr => is_string, as_bstr, as_bstring_mut, into_bstring;
        List: List, List => is_list, as_list, as_list_mut, into_list;
        Compound: Compound, Compound => is_compound, as_compound, as_compound_mut, into_compound;
        IntArray: Vec<i32>, [i32] => is_int_array, as_int_array, as_int_array_mut, into_int_array;
        LongArray: Vec<i64>, [i64] => is_long_array, as_long_array, as_long_array_mut, into_long_array;
    }

    /// Returns the string if this is a `String` holding valid UTF-8.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(self.as_bstr()?).ok()
    }

    /// Returns the byte as a boolean if this is a `Byte`, treating any non-zero value as `true`.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        self.as_byte().map(|b| b != 0)
    }

    /// Returns the value of any integer tag (`Byte`, `Short`, `Int` or `Long`) as an `i64`.
    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Value::Byte(v) => Some(v.into()),
            Value::Short(v) => Some(v.into()),
            Value::Int(v) => Some(v.into()),
            Value::Long(v) => Some(v),
            _ => None,
        }
    }

    /// Returns the value of any numeric tag as an `f64`, rounding a `Long` that an `f64`
    /// cannot hold exactly.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Value::Byte(v) => Some(v.into()),
            Value::Short(v) => Some(v.into()),
            Value::Int(v) => Some(v.into()),
            Value::Long(v) => Some(v as f64),
            Value::Float(v) => Some(v.into()),
            Value::Double(v) => Some(v),
            _ => None,
        }
    }

    /// Returns the value for `key` if this is a compound containing it.
    #[must_use]
    pub fn get(&self, key: impl AsRef<[u8]>) -> Option<&Value> {
        self.as_compound()?.get(key)
    }

    /// Returns a mutable reference to the value for `key` if this is a compound containing it.
    pub fn get_mut(&mut self, key: impl AsRef<[u8]>) -> Option<&mut Value> {
        self.as_compound_mut()?.get_mut(key)
    }
}

macro_rules! impl_from {
    ($($ty:ty => $variant:ident),+ $(,)?) => {$(
        impl From<$ty> for Value {
            #[inline]
            fn from(value: $ty) -> Self {
                Value::$variant(value.into())
            }
        }
    )+};
}

impl_from!(
    i8 => Byte,
    i16 => Short,
    i32 => Int,
    i64 => Long,
    f32 => Float,
    f64 => Double,
    Vec<u8> => ByteArray,
    &[u8] => ByteArray,
    BString => String,
    String => String,
    &str => String,
    &BStr => String,
    List => List,
    Compound => Compound,
);

impl<const N: usize> From<[u8; N]> for Value {
    #[inline]
    fn from(value: [u8; N]) -> Self {
        Value::ByteArray(value.to_vec())
    }
}

macro_rules! impl_from_seq {
    ($($ty:ty),+ $(,)?) => {$(
        impl From<Vec<$ty>> for Value {
            #[inline]
            fn from(items: Vec<$ty>) -> Self {
                Value::List(items.into())
            }
        }

        impl From<&[$ty]> for Value {
            #[inline]
            fn from(items: &[$ty]) -> Self {
                Value::List(items.into())
            }
        }

        impl<const N: usize> From<[$ty; N]> for Value {
            #[inline]
            fn from(items: [$ty; N]) -> Self {
                Value::List(items.into())
            }
        }
    )+};
}

impl_from_seq!(
    i8,
    i16,
    i32,
    i64,
    f32,
    f64,
    BString,
    String,
    &str,
    Compound,
    List,
    Vec<u8>,
    ByteArray,
    IntArray,
    LongArray,
);

/// Converts `true` to `Byte(1)` and `false` to `Byte(0)`.
impl From<bool> for Value {
    #[inline]
    fn from(value: bool) -> Self {
        Value::Byte(value.into())
    }
}

impl<K: Into<crate::Key>, V: Into<Value>> FromIterator<(K, V)> for Value {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Value::Compound(iter.into_iter().collect())
    }
}

pub(crate) fn float_eq<T: Copy + Into<f64>>(lhs: T, rhs: T) -> bool {
    let (l, r) = (lhs.into(), rhs.into());
    l == r || (l.is_nan() && r.is_nan())
}

pub(crate) fn hash_f32<H: Hasher>(v: f32, state: &mut H) {
    let v = if v.is_nan() {
        f32::NAN
    } else if v == 0.0 {
        0.0
    } else {
        v
    };
    state.write_u32(v.to_bits());
}

pub(crate) fn hash_f64<H: Hasher>(v: f64, state: &mut H) {
    let v = if v.is_nan() {
        f64::NAN
    } else if v == 0.0 {
        0.0
    } else {
        v
    };
    state.write_u64(v.to_bits());
}

pub(crate) fn hash_bytes<H: Hasher>(bytes: &[u8], state: &mut H) {
    state.write_usize(bytes.len());
    state.write(bytes);
}

pub(crate) fn hash_len_prefixed<T: Hash, H: Hasher>(items: &[T], state: &mut H) {
    state.write_usize(items.len());
    T::hash_slice(items, state);
}

impl PartialEq for Value {
    fn eq(&self, rhs: &Value) -> bool {
        match (self, rhs) {
            (Value::Byte(l), Value::Byte(r)) => l == r,
            (Value::Short(l), Value::Short(r)) => l == r,
            (Value::Int(l), Value::Int(r)) => l == r,
            (Value::Long(l), Value::Long(r)) => l == r,
            (Value::Float(l), Value::Float(r)) => float_eq(*l, *r),
            (Value::Double(l), Value::Double(r)) => float_eq(*l, *r),
            (Value::ByteArray(l), Value::ByteArray(r)) => l == r,
            (Value::String(l), Value::String(r)) => l == r,
            (Value::List(l), Value::List(r)) => l == r,
            (Value::Compound(l), Value::Compound(r)) => l == r,
            (Value::IntArray(l), Value::IntArray(r)) => l == r,
            (Value::LongArray(l), Value::LongArray(r)) => l == r,
            _ => false,
        }
    }
}

impl Eq for Value {}

impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u8(self.tag().into());
        match self {
            Value::Byte(v) => state.write_i8(*v),
            Value::Short(v) => state.write_i16(*v),
            Value::Int(v) => state.write_i32(*v),
            Value::Long(v) => state.write_i64(*v),
            Value::Float(v) => hash_f32(*v, state),
            Value::Double(v) => hash_f64(*v, state),
            Value::ByteArray(v) => hash_bytes(v, state),
            Value::String(v) => hash_bytes(v, state),
            Value::List(v) => v.hash(state),
            Value::Compound(v) => v.hash(state),
            Value::IntArray(v) => hash_len_prefixed(v, state),
            Value::LongArray(v) => hash_len_prefixed(v, state),
        }
    }
}

macro_rules! impl_eq {
    ($($ty:ty: |$lhs:ident, $rhs:ident| $eq:expr;)+) => {$(
        impl PartialEq<$ty> for Value {
            #[inline]
            fn eq(&self, $rhs: &$ty) -> bool {
                let $lhs = self;
                $eq
            }
        }

        impl PartialEq<$ty> for &Value {
            #[inline]
            fn eq(&self, $rhs: &$ty) -> bool {
                let $lhs = *self;
                $eq
            }
        }

        impl PartialEq<$ty> for &mut Value {
            #[inline]
            fn eq(&self, $rhs: &$ty) -> bool {
                let $lhs = &**self;
                $eq
            }
        }
    )+};
}

impl_eq! {
    i8: |l, r| l.as_byte() == Some(*r);
    i16: |l, r| l.as_short() == Some(*r);
    i32: |l, r| l.as_int() == Some(*r);
    i64: |l, r| l.as_long() == Some(*r);
    f32: |l, r| l.as_float().is_some_and(|l| float_eq(l, *r));
    f64: |l, r| l.as_double().is_some_and(|l| float_eq(l, *r));
    &[u8]: |l, r| l.as_byte_array() == Some(*r);
    Vec<u8>: |l, r| l.as_byte_array() == Some(r.as_slice());
    ByteArray: |l, r| l.as_byte_array() == Some(r.as_slice());
    IntArray: |l, r| l.as_int_array() == Some(r.as_slice());
    LongArray: |l, r| l.as_long_array() == Some(r.as_slice());
    &str: |l, r| l.as_bstr().is_some_and(|l| l == r.as_bytes());
    String: |l, r| l.as_bstr().is_some_and(|l| l == r.as_bytes());
    BString: |l, r| l.as_bstr().is_some_and(|l| l == r.as_slice());
    Compound: |l, r| l.as_compound() == Some(r);
    List: |l, r| l.as_list() == Some(r);
}

macro_rules! impl_list_eq {
    ($($ty:ty),+ $(,)?) => {$(
        impl_eq! {
            &[$ty]: |l, r| l.as_list().is_some_and(|l| l == r);
            Vec<$ty>: |l, r| l.as_list().is_some_and(|l| l == r);
        }
    )+};
}

impl_list_eq!(i8, i16, i32, i64, f32, f64);

pub(crate) fn drop_iterative(mut stack: Vec<Value>) {
    while let Some(value) = stack.pop() {
        match value {
            Value::Compound(map) => {
                stack.extend(map.into_iter().map(|(_, v)| v).filter(holds_containers));
            }
            Value::List(List::List(lists)) => {
                stack.extend(lists.into_iter().map(Value::List).filter(holds_containers));
            }
            Value::List(List::Compound(maps)) => {
                stack.extend(maps.into_iter().map(Value::Compound));
            }
            _ => {}
        }
    }
}

pub(crate) fn discard(value: Value) {
    if holds_containers(&value) {
        drop_iterative(vec![value]);
    }
}

fn holds_containers(value: &Value) -> bool {
    match value {
        Value::Compound(map) => !map.is_empty(),
        Value::List(List::List(items)) => !items.is_empty(),
        Value::List(List::Compound(items)) => !items.is_empty(),
        _ => false,
    }
}
