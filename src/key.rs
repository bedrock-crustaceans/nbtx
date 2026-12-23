use std::borrow::{Borrow, Cow};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;

use bstr::{BStr, BString};
use smallvec::SmallVec;

const INLINE: usize = 16;

/// A [`Compound`](crate::Compound) key, stored as bytes that are usually but not always
/// valid UTF-8.
///
/// Keys of up to 16 bytes are stored without a heap allocation. A `Key` dereferences to
/// [`BStr`], and compares equal to any `&str`, `&[u8]`, [`String`] or [`BString`] holding
/// the same bytes.
///
/// ```
/// use nbt::Key;
///
/// let key = Key::from("Health");
/// assert_eq!(key, "Health");
/// assert_eq!(key.as_bytes(), b"Health");
/// assert_eq!(key.to_str(), Ok("Health"));
/// assert_eq!(key.to_string(), "Health");
/// ```
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key(SmallVec<[u8; INLINE]>);

impl Key {
    #[must_use]
    pub fn new() -> Self {
        Key::default()
    }

    #[inline]
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    #[cfg(feature = "serde")]
    pub(crate) fn spilled(&self) -> bool {
        self.0.spilled()
    }

    #[inline]
    pub(crate) fn is(&self, key: &[u8]) -> bool {
        let bytes = self.as_bytes();
        bytes.len() == key.len() && bytes.last() == key.last() && bytes == key
    }

    #[inline]
    #[must_use]
    pub fn as_bstr(&self) -> &BStr {
        BStr::new(self.as_bytes())
    }

    /// Returns the key as a `&str`.
    ///
    /// # Errors
    ///
    /// Fails if the key is not valid UTF-8.
    pub fn to_str(&self) -> Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(self.as_bytes())
    }

    #[must_use]
    pub fn into_vec(self) -> Vec<u8> {
        self.0.into_vec()
    }

    #[must_use]
    pub fn into_bstring(self) -> BString {
        BString::from(self.into_vec())
    }
}

impl Deref for Key {
    type Target = BStr;

    #[inline]
    fn deref(&self) -> &BStr {
        self.as_bstr()
    }
}

impl AsRef<[u8]> for Key {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl AsRef<BStr> for Key {
    #[inline]
    fn as_ref(&self) -> &BStr {
        self.as_bstr()
    }
}

impl Borrow<[u8]> for Key {
    #[inline]
    fn borrow(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_bytes().hash(state);
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_bstr(), f)
    }
}

/// Formats the key as text, replacing invalid UTF-8 with U+FFFD.
impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_bstr(), f)
    }
}

impl From<&[u8]> for Key {
    #[inline]
    fn from(bytes: &[u8]) -> Self {
        Key(SmallVec::from_slice(bytes))
    }
}

impl From<Vec<u8>> for Key {
    #[inline]
    fn from(bytes: Vec<u8>) -> Self {
        if bytes.len() <= INLINE {
            Key(SmallVec::from_slice(&bytes))
        } else {
            Key(SmallVec::from_vec(bytes))
        }
    }
}

macro_rules! from_bytes {
    ($($ty:ty => |$v:ident| $bytes:expr;)+) => {$(
        impl From<$ty> for Key {
            #[inline]
            fn from($v: $ty) -> Self {
                $bytes
            }
        }
    )+};
}

from_bytes! {
    &str => |s| Key::from(s.as_bytes());
    &String => |s| Key::from(s.as_bytes());
    &BStr => |s| Key::from(<BStr as AsRef<[u8]>>::as_ref(s));
    &BString => |s| Key::from(s.as_slice());
    &Key => |k| k.clone();
    String => |s| Key::from(s.into_bytes());
    BString => |s| Key::from(Vec::from(s));
    Box<str> => |s| Key::from(s.into_string());
    Cow<'_, str> => |s| match s {
        Cow::Borrowed(s) => Key::from(s),
        Cow::Owned(s) => Key::from(s),
    };
    Cow<'_, [u8]> => |s| match s {
        Cow::Borrowed(s) => Key::from(s),
        Cow::Owned(s) => Key::from(s),
    };
}

impl<const N: usize> From<&[u8; N]> for Key {
    #[inline]
    fn from(bytes: &[u8; N]) -> Self {
        Key::from(&bytes[..])
    }
}

impl From<Key> for BString {
    fn from(key: Key) -> Self {
        key.into_bstring()
    }
}

impl From<Key> for Vec<u8> {
    fn from(key: Key) -> Self {
        key.into_vec()
    }
}

macro_rules! eq_bytes {
    ($($ty:ty),+) => {$(
        impl PartialEq<$ty> for Key {
            #[inline]
            fn eq(&self, other: &$ty) -> bool {
                self.as_bytes() == <$ty as AsRef<[u8]>>::as_ref(other)
            }
        }

        impl PartialEq<Key> for $ty {
            #[inline]
            fn eq(&self, other: &Key) -> bool {
                other == self
            }
        }
    )+};
}

eq_bytes!(str, [u8], String, BString, BStr, Vec<u8>);

impl PartialEq<&str> for Key {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl PartialEq<Key> for &str {
    #[inline]
    fn eq(&self, other: &Key) -> bool {
        other == self
    }
}

impl PartialEq<&[u8]> for Key {
    #[inline]
    fn eq(&self, other: &&[u8]) -> bool {
        self.as_bytes() == *other
    }
}

impl PartialEq<Key> for &[u8] {
    #[inline]
    fn eq(&self, other: &Key) -> bool {
        other == self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_keys_are_inline_and_long_ones_round_trip() {
        assert_eq!(size_of::<Key>(), 24);
        assert!(!Key::from("abcdefghijklmnop").0.spilled());
        let mut roomy = Vec::with_capacity(64);
        roomy.extend_from_slice(b"id");
        assert!(!Key::from(roomy).0.spilled());
        let long = Key::from("abcdefghijklmnopq");
        assert!(long.0.spilled());
        assert_eq!(long.into_bstring(), "abcdefghijklmnopq");
    }

    #[test]
    fn compares_with_byte_and_text_strings() {
        let key = Key::from(&b"\xFFid"[..]);
        assert_eq!(key, b"\xFFid"[..]);
        assert_eq!(key, BString::from(&b"\xFFid"[..]));
        assert_ne!(key, "id");
        let key = Key::from(String::from("id"));
        assert_eq!(key, "id");
        assert_eq!("id", key);
        assert_eq!(key, String::from("id"));
        let (a, b) = (Key::from("a"), Key::from("b"));
        assert!(a < b);
        assert_eq!(format!("{key:?}"), "\"id\"");
    }
}

#[cfg(all(test, feature = "serde"))]
mod serde_tests {
    use super::*;

    #[test]
    fn serializes_as_text_and_back() {
        let json = serde_json::to_string(&Key::from("Health")).unwrap();
        assert_eq!(json, "\"Health\"");
        assert_eq!(serde_json::from_str::<Key>(&json).unwrap(), "Health");
    }
}
