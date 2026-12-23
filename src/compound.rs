//! The [`Compound`] type, along with its iterators and entry API.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::iter::FusedIterator;
use std::ops::{Index, IndexMut};
use std::{slice, vec};

use bstr::BStr;
use indexmap::IndexMap;

use crate::value::hash_bytes;
use crate::{Key, List, Value};

#[cfg(not(feature = "sip-hash"))]
pub(crate) type KeyHasher = foldhash::fast::RandomState;
#[cfg(feature = "sip-hash")]
pub(crate) type KeyHasher = std::hash::RandomState;

pub(crate) const SMALL_MAX: usize = 16;

type Map = IndexMap<Key, Value, KeyHasher>;

/// An NBT compound, mapping [`Key`]s to [`Value`]s in insertion order.
///
/// Methods taking a key accept anything implementing `AsRef<[u8]>`, such as `&str`,
/// `&[u8]` or [`Key`]. Inserting an existing key replaces its value without moving it,
/// and removing a key keeps the remaining entries in their original order.
///
/// Lookups are linear for up to 16 entries and hashed beyond that.
///
/// ```
/// use nbt::{Compound, Value};
///
/// let mut c = Compound::new();
/// c.insert("id", "minecraft:stone");
/// c.insert("Count", 1i8);
/// assert_eq!(c.get_byte("Count"), Some(1));
/// assert_eq!(c["id"], "minecraft:stone");
/// assert_eq!(c.keys().collect::<Vec<_>>(), ["id", "Count"]);
/// ```
#[derive(Default)]
#[cfg_attr(feature = "facet", derive(facet::Facet))]
pub struct Compound(#[cfg_attr(feature = "facet", facet(opaque))] Entries);

#[derive(Clone)]
enum Entries {
    Small(Vec<(Key, Value)>),
    Large(Box<Map>),
}

impl Default for Entries {
    fn default() -> Self {
        Entries::Small(Vec::new())
    }
}

fn large(entries: impl ExactSizeIterator<Item = (Key, Value)>, capacity: usize) -> Entries {
    let mut map = Map::with_capacity_and_hasher(capacity, KeyHasher::default());
    map.extend(entries);
    Entries::Large(Box::new(map))
}

macro_rules! typed_getters {
    ($($get:ident => $as:ident: $ty:ty;)+) => {$(
        #[doc = concat!("Returns the value for `key` through [`Value::", stringify!($as), "`], if present.")]
        #[must_use]
        pub fn $get(&self, key: impl AsRef<[u8]>) -> Option<$ty> {
            self.get(key)?.$as()
        }
    )+};
}

impl Compound {
    /// Drops the compound without recursion, avoiding a stack overflow on deeply nested
    /// values.
    ///
    /// See [Deep values](crate::Value#deep-values).
    pub fn drop_iterative(self) {
        crate::value::drop_iterative(vec![Value::Compound(self)]);
    }

    #[must_use]
    pub fn new() -> Self {
        Compound::default()
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Compound(if capacity > SMALL_MAX {
            large(std::iter::empty(), capacity)
        } else {
            Entries::Small(Vec::with_capacity(capacity))
        })
    }

    #[cfg(binary)]
    pub(crate) fn from_small(entries: Vec<(Key, Value)>) -> Self {
        debug_assert!(entries.len() <= SMALL_MAX);
        Compound(Entries::Small(entries))
    }

    #[cfg(binary)]
    pub(crate) fn spill(entries: impl ExactSizeIterator<Item = (Key, Value)>) -> Self {
        let capacity = 2 * entries.len();
        Compound(large(entries, capacity))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        match &self.0 {
            Entries::Small(v) => v.len(),
            Entries::Large(m) => m.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&mut self) {
        match &mut self.0 {
            Entries::Small(v) => v.clear(),
            Entries::Large(m) => m.clear(),
        }
    }

    pub(crate) fn index_of(&self, key: &[u8]) -> Option<usize> {
        match &self.0 {
            Entries::Small(v) => v.iter().position(|(k, _)| k.is(key)),
            Entries::Large(m) => m.get_index_of(key),
        }
    }

    fn entry_at(&self, i: usize) -> (&Key, &Value) {
        match &self.0 {
            Entries::Small(v) => (&v[i].0, &v[i].1),
            Entries::Large(m) => m.get_index(i).expect("an index from `index_of`"),
        }
    }

    pub(crate) fn value_at_mut(&mut self, i: usize) -> &mut Value {
        match &mut self.0 {
            Entries::Small(v) => &mut v[i].1,
            Entries::Large(m) => &mut m[i],
        }
    }

    #[must_use]
    pub fn get(&self, key: impl AsRef<[u8]>) -> Option<&Value> {
        self.get_key_value(key).map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, key: impl AsRef<[u8]>) -> Option<&mut Value> {
        let i = self.index_of(key.as_ref())?;
        Some(self.value_at_mut(i))
    }

    /// Returns the stored key and value for `key`.
    #[must_use]
    pub fn get_key_value(&self, key: impl AsRef<[u8]>) -> Option<(&Key, &Value)> {
        let key = key.as_ref();
        match &self.0 {
            Entries::Small(v) => v.iter().find(|(k, _)| k.is(key)).map(|(k, v)| (k, v)),
            Entries::Large(m) => m.get_key_value(key),
        }
    }

    /// Returns the position of `key` in the order of the entries.
    #[must_use]
    pub fn get_index_of(&self, key: impl AsRef<[u8]>) -> Option<usize> {
        self.index_of(key.as_ref())
    }

    #[must_use]
    pub fn contains_key(&self, key: impl AsRef<[u8]>) -> bool {
        self.index_of(key.as_ref()).is_some()
    }

    /// Inserts `value` under `key`, returning the previous value if there was one.
    ///
    /// A new key is added at the end, while an existing key keeps its position.
    pub fn insert(&mut self, key: impl Into<Key>, value: impl Into<Value>) -> Option<Value> {
        let key = key.into();
        let value = value.into();
        if let Entries::Large(m) = &mut self.0 {
            return m.insert(key, value);
        }
        if let Some(i) = self.index_of(&key) {
            return Some(std::mem::replace(self.value_at_mut(i), value));
        }
        self.push_unique(key, value);
        None
    }

    pub(crate) fn push_unique(&mut self, key: Key, value: Value) -> usize {
        match &mut self.0 {
            Entries::Small(v) if v.len() < SMALL_MAX => {
                v.push((key, value));
                v.len() - 1
            }
            Entries::Small(v) => {
                let len = v.len();
                self.0 = large(std::mem::take(v).into_iter(), 2 * (len + 1));
                self.push_unique(key, value)
            }
            Entries::Large(m) => m.insert_full(key, value).0,
        }
    }

    /// Removes `key` and returns its value, keeping the remaining entries in order.
    pub fn remove(&mut self, key: impl AsRef<[u8]>) -> Option<Value> {
        self.remove_entry(key).map(|(_, v)| v)
    }

    /// Removes `key` and returns the stored key and value, keeping the remaining entries in
    /// order.
    pub fn remove_entry(&mut self, key: impl AsRef<[u8]>) -> Option<(Key, Value)> {
        let i = self.index_of(key.as_ref())?;
        Some(self.remove_at(i))
    }

    fn remove_at(&mut self, i: usize) -> (Key, Value) {
        match &mut self.0 {
            Entries::Small(v) => v.remove(i),
            Entries::Large(m) => m.shift_remove_index(i).expect("an index from `index_of`"),
        }
    }

    /// Returns the entry for `key`, for inserting or updating it in place.
    pub fn entry(&mut self, key: impl Into<Key>) -> Entry<'_> {
        let key = key.into();
        match self.index_of(&key) {
            Some(index) => Entry::Occupied(OccupiedEntry { map: self, index }),
            None => Entry::Vacant(VacantEntry { map: self, key }),
        }
    }

    /// Keeps only the entries for which `keep` returns `true`, preserving their order.
    pub fn retain(&mut self, mut keep: impl FnMut(&Key, &mut Value) -> bool) {
        match &mut self.0 {
            Entries::Small(v) => v.retain_mut(|(k, v)| keep(k, v)),
            Entries::Large(m) => m.retain(|k, v| keep(k, v)),
        }
    }

    pub fn sort_keys(&mut self) {
        match &mut self.0 {
            Entries::Small(v) => v.sort_unstable_by(|a, b| a.0.cmp(&b.0)),
            Entries::Large(m) => m.sort_unstable_keys(),
        }
    }

    pub fn iter(&self) -> Iter<'_> {
        Iter(match &self.0 {
            Entries::Small(v) => Either::Small(v.iter()),
            Entries::Large(m) => Either::Large(m.iter()),
        })
    }

    pub fn iter_mut(&mut self) -> IterMut<'_> {
        IterMut(match &mut self.0 {
            Entries::Small(v) => Either::Small(v.iter_mut()),
            Entries::Large(m) => Either::Large(m.iter_mut()),
        })
    }

    pub fn keys(&self) -> Keys<'_> {
        Keys(self.iter())
    }

    pub fn values(&self) -> Values<'_> {
        Values(self.iter())
    }

    pub fn values_mut(&mut self) -> ValuesMut<'_> {
        ValuesMut(self.iter_mut())
    }

    typed_getters! {
        get_byte => as_byte: i8;
        get_short => as_short: i16;
        get_int => as_int: i32;
        get_long => as_long: i64;
        get_float => as_float: f32;
        get_double => as_double: f64;
        get_bool => as_bool: bool;
        get_i64 => as_i64: i64;
        get_f64 => as_f64: f64;
        get_str => as_str: &str;
        get_bstr => as_bstr: &BStr;
        get_byte_array => as_byte_array: &[u8];
        get_int_array => as_int_array: &[i32];
        get_long_array => as_long_array: &[i64];
        get_list => as_list: &List;
        get_compound => as_compound: &Compound;
    }

    pub fn get_list_mut(&mut self, key: impl AsRef<[u8]>) -> Option<&mut List> {
        self.get_mut(key)?.as_list_mut()
    }

    pub fn get_compound_mut(&mut self, key: impl AsRef<[u8]>) -> Option<&mut Compound> {
        self.get_mut(key)?.as_compound_mut()
    }
}

impl Compound {
    pub(crate) fn clone_leaves(&self) -> Compound {
        Compound(self.0.clone())
    }
}

impl fmt::Debug for Compound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

/// Compares entries regardless of their order.
impl PartialEq for Compound {
    fn eq(&self, other: &Compound) -> bool {
        if self.len() != other.len() {
            return false;
        }
        let mut theirs = other.iter();
        let mut mine = self.iter();
        for (k, v) in mine.by_ref() {
            match theirs.next() {
                Some((ok, ov)) if ok == k => {
                    if ov != v {
                        return false;
                    }
                }
                _ => return other.get(k) == Some(v) && mine.all(|(k, v)| other.get(k) == Some(v)),
            }
        }
        true
    }
}

impl Eq for Compound {}

/// Hashes entries regardless of their order, consistent with `==`.
impl Hash for Compound {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_usize(self.len());
        let mut combined = 0_u64;
        for (k, v) in self {
            let mut entry = std::hash::DefaultHasher::new();
            hash_bytes(k, &mut entry);
            v.hash(&mut entry);
            combined = combined.wrapping_add(entry.finish());
        }
        state.write_u64(combined);
    }
}

/// Panics if `key` is not present.
impl<K: AsRef<[u8]>> Index<K> for Compound {
    type Output = Value;

    fn index(&self, key: K) -> &Value {
        let key = key.as_ref();
        self.get(key)
            .unwrap_or_else(|| panic!("no entry for key {:?}", BStr::new(key)))
    }
}

/// Panics if `key` is not present.
impl<K: AsRef<[u8]>> IndexMut<K> for Compound {
    fn index_mut(&mut self, key: K) -> &mut Value {
        let key = key.as_ref();
        match self.index_of(key) {
            Some(i) => self.value_at_mut(i),
            None => panic!("no entry for key {:?}", BStr::new(key)),
        }
    }
}

impl<K: Into<Key>, V: Into<Value>> FromIterator<(K, V)> for Compound {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut out = Compound::new();
        out.extend(iter);
        out
    }
}

impl<K: Into<Key>, V: Into<Value>> Extend<(K, V)> for Compound {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        for (k, v) in iter {
            self.insert(k, v);
        }
    }
}

impl<K: Into<Key>, V: Into<Value>, const N: usize> From<[(K, V); N]> for Compound {
    fn from(entries: [(K, V); N]) -> Self {
        entries.into_iter().collect()
    }
}

impl IntoIterator for Compound {
    type Item = (Key, Value);
    type IntoIter = IntoIter;

    fn into_iter(self) -> IntoIter {
        IntoIter(match self.0 {
            Entries::Small(v) => Either::Small(v.into_iter()),
            Entries::Large(m) => Either::Large(m.into_iter()),
        })
    }
}

impl<'a> IntoIterator for &'a Compound {
    type Item = (&'a Key, &'a Value);
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut Compound {
    type Item = (&'a Key, &'a mut Value);
    type IntoIter = IterMut<'a>;

    fn into_iter(self) -> IterMut<'a> {
        self.iter_mut()
    }
}

#[derive(Clone, Debug)]
enum Either<S, L> {
    Small(S),
    Large(L),
}

macro_rules! iterator {
    ($(#[$doc:meta] $name:ident$(<$lt:lifetime>)?($inner:ty) -> $item:ty = $small:expr, $large:expr;)+) => {$(
        #[$doc]
        #[derive(Debug)]
        pub struct $name$(<$lt>)?($inner);

        impl$(<$lt>)? Iterator for $name$(<$lt>)? {
            type Item = $item;

            #[inline]
            fn next(&mut self) -> Option<Self::Item> {
                match &mut self.0 {
                    Either::Small(it) => it.next().map($small),
                    Either::Large(it) => it.next().map($large),
                }
            }

            #[inline]
            fn size_hint(&self) -> (usize, Option<usize>) {
                match &self.0 {
                    Either::Small(it) => it.size_hint(),
                    Either::Large(it) => it.size_hint(),
                }
            }
        }

        impl$(<$lt>)? DoubleEndedIterator for $name$(<$lt>)? {
            #[inline]
            fn next_back(&mut self) -> Option<Self::Item> {
                match &mut self.0 {
                    Either::Small(it) => it.next_back().map($small),
                    Either::Large(it) => it.next_back().map($large),
                }
            }
        }

        impl$(<$lt>)? ExactSizeIterator for $name$(<$lt>)? {}

        impl$(<$lt>)? FusedIterator for $name$(<$lt>)? {}
    )+};
}

type SmallIter<'a> = slice::Iter<'a, (Key, Value)>;
type SmallIterMut<'a> = slice::IterMut<'a, (Key, Value)>;

iterator! {
    /// An iterator over the entries of a [`Compound`].
    Iter<'a>(Either<SmallIter<'a>, indexmap::map::Iter<'a, Key, Value>>) -> (&'a Key, &'a Value)
        = |(k, v)| (k, v), |entry| entry;
    /// A mutable iterator over the entries of a [`Compound`].
    IterMut<'a>(Either<SmallIterMut<'a>, indexmap::map::IterMut<'a, Key, Value>>) -> (&'a Key, &'a mut Value)
        = |(k, v)| (&*k, v), |entry| entry;
    /// An owning iterator over the entries of a [`Compound`].
    IntoIter(Either<vec::IntoIter<(Key, Value)>, indexmap::map::IntoIter<Key, Value>>) -> (Key, Value)
        = |entry| entry, |entry| entry;
}

impl Clone for Iter<'_> {
    fn clone(&self) -> Self {
        Iter(self.0.clone())
    }
}

macro_rules! projection {
    ($(#[$doc:meta] $name:ident($inner:ident) -> $item:ty = $map:expr;)+) => {$(
        #[$doc]
        #[derive(Debug)]
        pub struct $name<'a>($inner<'a>);

        impl<'a> Iterator for $name<'a> {
            type Item = $item;

            #[inline]
            fn next(&mut self) -> Option<Self::Item> {
                self.0.next().map($map)
            }

            #[inline]
            fn size_hint(&self) -> (usize, Option<usize>) {
                self.0.size_hint()
            }
        }

        impl DoubleEndedIterator for $name<'_> {
            #[inline]
            fn next_back(&mut self) -> Option<Self::Item> {
                self.0.next_back().map($map)
            }
        }

        impl ExactSizeIterator for $name<'_> {}

        impl FusedIterator for $name<'_> {}
    )+};
}

projection! {
    /// An iterator over the keys of a [`Compound`].
    Keys(Iter) -> &'a Key = |(k, _)| k;
    /// An iterator over the values of a [`Compound`].
    Values(Iter) -> &'a Value = |(_, v)| v;
    /// A mutable iterator over the values of a [`Compound`].
    ValuesMut(IterMut) -> &'a mut Value = |(_, v)| v;
}

impl Clone for Keys<'_> {
    fn clone(&self) -> Self {
        Keys(self.0.clone())
    }
}

impl Clone for Values<'_> {
    fn clone(&self) -> Self {
        Values(self.0.clone())
    }
}

/// An entry of a [`Compound`], from [`Compound::entry`].
#[derive(Debug)]
pub enum Entry<'a> {
    /// The key is present.
    Occupied(OccupiedEntry<'a>),
    /// The key is not present.
    Vacant(VacantEntry<'a>),
}

/// An entry of a [`Compound`] whose key is present.
#[derive(Debug)]
pub struct OccupiedEntry<'a> {
    map: &'a mut Compound,
    index: usize,
}

/// An entry of a [`Compound`] whose key is not present.
#[derive(Debug)]
pub struct VacantEntry<'a> {
    map: &'a mut Compound,
    key: Key,
}

impl<'a> Entry<'a> {
    #[must_use]
    pub fn key(&self) -> &Key {
        match self {
            Entry::Occupied(e) => e.key(),
            Entry::Vacant(e) => e.key(),
        }
    }

    /// Returns the value, inserting `default` first if the key is not present.
    pub fn or_insert(self, default: impl Into<Value>) -> &'a mut Value {
        match self {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(default),
        }
    }

    /// Returns the value, inserting the result of `default` first if the key is not present.
    pub fn or_insert_with<V: Into<Value>>(self, default: impl FnOnce() -> V) -> &'a mut Value {
        match self {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(default()),
        }
    }

    /// Calls `f` on the value if the key is present.
    #[must_use]
    pub fn and_modify(mut self, f: impl FnOnce(&mut Value)) -> Self {
        if let Entry::Occupied(e) = &mut self {
            f(e.get_mut());
        }
        self
    }
}

impl<'a> OccupiedEntry<'a> {
    #[must_use]
    pub fn key(&self) -> &Key {
        self.map.entry_at(self.index).0
    }

    #[must_use]
    pub fn get(&self) -> &Value {
        self.map.entry_at(self.index).1
    }

    pub fn get_mut(&mut self) -> &mut Value {
        self.map.value_at_mut(self.index)
    }

    #[must_use]
    pub fn into_mut(self) -> &'a mut Value {
        self.map.value_at_mut(self.index)
    }

    /// Replaces the value, returning the old one.
    pub fn insert(&mut self, value: impl Into<Value>) -> Value {
        std::mem::replace(self.get_mut(), value.into())
    }

    /// Removes the entry and returns its value, keeping the remaining entries in order.
    pub fn remove(self) -> Value {
        self.map.remove_at(self.index).1
    }
}

impl<'a> VacantEntry<'a> {
    #[must_use]
    pub fn key(&self) -> &Key {
        &self.key
    }

    #[must_use]
    pub fn into_key(self) -> Key {
        self.key
    }

    /// Inserts `value` at the end, returning a mutable reference to it.
    pub fn insert(self, value: impl Into<Value>) -> &'a mut Value {
        let index = self.map.push_unique(self.key, value.into());
        self.map.value_at_mut(index)
    }
}

/// Builds a [`Compound`] from `key => value` pairs, converting each with `Into`.
///
/// ```
/// let c = nbt::compound! {
///     "id" => "minecraft:stone",
///     "Count" => 1i8,
///     "tag" => nbt::compound! { "Damage" => 0 },
/// };
/// assert_eq!(c.len(), 3);
/// assert_eq!(c.get_compound("tag").and_then(|t| t.get_int("Damage")), Some(0));
/// ```
#[macro_export]
macro_rules! compound {
    () => {
        $crate::Compound::new()
    };
    ($($key:expr => $value:expr),+ $(,)?) => {{
        let mut compound = $crate::Compound::new();
        $(compound.insert($key, $value);)+
        compound
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_consistent(map: &Compound, model: &[(String, i32)]) {
        assert_eq!(map.len(), model.len());
        if map.len() > SMALL_MAX {
            assert!(matches!(map.0, Entries::Large(_)));
        }
        assert!(map.keys().eq(model.iter().map(|(k, _)| k)));
        for (k, v) in model {
            assert_eq!(map.get_int(k), Some(*v));
        }
        assert!(map.get("absent").is_none());
    }

    #[test]
    fn lookups_follow_every_mutation() {
        let mut map = Compound::new();
        let mut model: Vec<(String, i32)> = Vec::new();
        let mut seed = 0x2545_f491_u32;
        let mut next = |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        for step in 0..4000_i32 {
            let key = format!("k{}", next(48));
            let value = step;
            match next(6) {
                0..=2 => {
                    map.insert(key.as_str(), value);
                    match model.iter_mut().find(|(k, _)| *k == key) {
                        Some(entry) => entry.1 = value,
                        None => model.push((key, value)),
                    }
                }
                3 => {
                    let removed = map.remove(&key);
                    let at = model.iter().position(|(k, _)| *k == key);
                    assert_eq!(removed.is_some(), at.is_some());
                    if let Some(at) = at {
                        model.remove(at);
                    }
                }
                4 => {
                    let cut = next(48);
                    map.retain(|k, _| k.len() % 2 == 0 || cut % 2 == 0);
                    model.retain(|(k, _)| k.len() % 2 == 0 || cut % 2 == 0);
                }
                _ => match map.entry(key.as_str()) {
                    Entry::Occupied(e) if value % 2 == 0 => {
                        e.remove();
                        model.retain(|(k, _)| *k != key);
                    }
                    Entry::Occupied(mut e) => {
                        e.insert(value);
                        model.iter_mut().find(|(k, _)| *k == key).unwrap().1 = value;
                    }
                    Entry::Vacant(e) => {
                        e.insert(value);
                        model.push((key, value));
                    }
                },
            }
            assert_consistent(&map, &model);
        }
        map.sort_keys();
        model.sort();
        assert_consistent(&map, &model);
        let cloned = map.clone();
        assert_consistent(&cloned, &model);
        assert_eq!(cloned, map);
    }

    #[test]
    fn equality_ignores_order() {
        let a: Compound = (0..40).map(|i| (format!("k{i}"), i)).collect();
        let b: Compound = (0..40).rev().map(|i| (format!("k{i}"), i)).collect();
        assert_eq!(a, b);
        let mut c = b.clone();
        c.insert("k3", 0);
        assert_ne!(a, c);
    }
}
