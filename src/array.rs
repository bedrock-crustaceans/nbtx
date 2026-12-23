use std::ops::{Deref, DerefMut};

use crate::Value;

macro_rules! typed_array {
    ($(#[$doc:meta])* $name:ident($elem:ty) => $tag:literal) => {
        $(#[$doc])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[cfg_attr(feature = "facet", derive(facet::Facet))]
        pub struct $name(pub Vec<$elem>);

        impl $name {
            #[doc = concat!("Creates an empty `", $tag, "`.")]
            #[must_use]
            pub const fn new() -> Self {
                $name(Vec::new())
            }

            /// Returns the inner elements of the array.
            #[must_use]
            pub fn into_inner(self) -> Vec<$elem> {
                self.0
            }
        }

        impl Deref for $name {
            type Target = Vec<$elem>;

            fn deref(&self) -> &Vec<$elem> {
                &self.0
            }
        }

        impl DerefMut for $name {
            fn deref_mut(&mut self) -> &mut Vec<$elem> {
                &mut self.0
            }
        }

        impl AsRef<[$elem]> for $name {
            fn as_ref(&self) -> &[$elem] {
                &self.0
            }
        }

        impl AsMut<[$elem]> for $name {
            fn as_mut(&mut self) -> &mut [$elem] {
                &mut self.0
            }
        }

        impl AsRef<Vec<$elem>> for $name {
            fn as_ref(&self) -> &Vec<$elem> {
                &self.0
            }
        }

        impl AsMut<Vec<$elem>> for $name {
            fn as_mut(&mut self) -> &mut Vec<$elem> {
                &mut self.0
            }
        }

        impl From<Vec<$elem>> for $name {
            fn from(items: Vec<$elem>) -> Self {
                $name(items)
            }
        }

        impl From<&[$elem]> for $name {
            fn from(items: &[$elem]) -> Self {
                $name(items.to_vec())
            }
        }

        impl<const N: usize> From<[$elem; N]> for $name {
            fn from(items: [$elem; N]) -> Self {
                $name(items.to_vec())
            }
        }

        impl From<$name> for Vec<$elem> {
            fn from(array: $name) -> Self {
                array.0
            }
        }

        impl From<$name> for Value {
            fn from(array: $name) -> Self {
                Value::$name(array.0)
            }
        }

        impl FromIterator<$elem> for $name {
            fn from_iter<I: IntoIterator<Item = $elem>>(iter: I) -> Self {
                $name(iter.into_iter().collect())
            }
        }

        impl Extend<$elem> for $name {
            fn extend<I: IntoIterator<Item = $elem>>(&mut self, iter: I) {
                self.0.extend(iter);
            }
        }

        impl IntoIterator for $name {
            type Item = $elem;
            type IntoIter = std::vec::IntoIter<$elem>;

            fn into_iter(self) -> Self::IntoIter {
                self.0.into_iter()
            }
        }

        impl<'a> IntoIterator for &'a $name {
            type Item = &'a $elem;
            type IntoIter = std::slice::Iter<'a, $elem>;

            fn into_iter(self) -> Self::IntoIter {
                self.0.iter()
            }
        }

        impl<'a> IntoIterator for &'a mut $name {
            type Item = &'a mut $elem;
            type IntoIter = std::slice::IterMut<'a, $elem>;

            fn into_iter(self) -> Self::IntoIter {
                self.0.iter_mut()
            }
        }
    };
}

typed_array! {
    /// A `Vec<u8>` that is always written as an NBT `ByteArray`, and only decodes from one.
    ///
    /// A plain `Vec<u8>` is already a `ByteArray`, as the only `Vec` that does not map to a
    /// `List`, but this wrapper makes the tag explicit the same way [`IntArray`] and
    /// [`LongArray`] do. A `Vec<i8>` is a `List` of `Byte` instead.
    ///
    /// ```
    /// use nbt::{ByteArray, List, Value};
    ///
    /// assert_eq!(Value::from(ByteArray(vec![1, 2])), Value::ByteArray(vec![1, 2]));
    /// assert_eq!(Value::from(vec![1u8, 2]), Value::ByteArray(vec![1, 2]));
    /// assert_eq!(Value::from(vec![1i8, 2]), Value::List(List::Byte(vec![1, 2])));
    /// ```
    ByteArray(u8) => "ByteArray"
}

typed_array! {
    /// A `Vec<i32>` that is written as an NBT `IntArray` instead of a `List` of `Int`, and
    /// only decodes from one.
    ///
    /// It is meant for fields holding an `IntArray`, such as a Java Edition UUID. A plain
    /// `Vec<i32>` only decodes from a `List`, keeping the original tag either way when data
    /// is read and written back. The `nbt::facet` docs have a struct example.
    ///
    /// ```
    /// use nbt::{IntArray, Value};
    ///
    /// let uuid = IntArray(vec![1, 2, 3, 4]);
    /// assert_eq!(Value::from(uuid), Value::IntArray(vec![1, 2, 3, 4]));
    /// ```
    IntArray(i32) => "IntArray"
}

typed_array! {
    /// A `Vec<i64>` that is written as an NBT `LongArray` instead of a `List` of `Long`, and
    /// only decodes from one.
    ///
    /// A plain `Vec<i64>` only decodes from a `List`, the same as with [`IntArray`].
    ///
    /// ```
    /// # #[cfg(feature = "little-endian")]
    /// # {
    /// let heights = nbt::LongArray::from([1, 2, 3]);
    /// let bytes = nbt::to_vec(&nbt::Value::from(heights), nbt::Encoding::LittleEndian)?;
    /// let value: nbt::Value = nbt::from_slice(&bytes, nbt::Encoding::LittleEndian)?;
    /// assert_eq!(value, nbt::Value::LongArray(vec![1, 2, 3]));
    /// # }
    /// # Ok::<(), nbt::Error>(())
    /// ```
    LongArray(i64) => "LongArray"
}
