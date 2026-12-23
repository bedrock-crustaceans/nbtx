use std::hash::BuildHasher;
use std::ops::Range;

use hashbrown::HashTable;
use hashbrown::hash_table::Entry;

use crate::compound::KeyHasher;

const INDEX_FROM: usize = 16;

#[derive(Default)]
pub(crate) struct Keys {
    bytes: Vec<u8>,
    ends: Vec<usize>,
    hasher: Option<KeyHasher>,
}

pub(crate) struct KeySet {
    first: usize,
    len: usize,
    index: Option<Box<HashTable<usize>>>,
}

impl Keys {
    pub(crate) fn open(&mut self) -> KeySet {
        KeySet {
            first: self.ends.len(),
            len: 0,
            index: None,
        }
    }

    pub(crate) fn close(&mut self, set: &KeySet) {
        self.truncate(set.first);
    }

    pub(crate) fn insert(&mut self, set: &mut KeySet, key: &[u8]) -> bool {
        let keys = set.first..set.first + set.len;
        self.truncate(keys.end);
        let fresh = if set.len < INDEX_FROM {
            !self.contains(keys, key)
        } else {
            let hasher = self.hasher.get_or_insert_with(KeyHasher::default).clone();
            let hash_of = |i: &usize| hasher.hash_one(self.key(*i));
            let index = set.index.get_or_insert_with(|| {
                let mut index = HashTable::with_capacity(keys.len() * 2);
                for i in keys.clone() {
                    index.insert_unique(hash_of(&i), i, hash_of);
                }
                Box::new(index)
            });
            match index.entry(hasher.hash_one(key), |&i| self.key(i) == key, hash_of) {
                Entry::Occupied(_) => false,
                Entry::Vacant(slot) => {
                    slot.insert(keys.end);
                    true
                }
            }
        };
        if fresh {
            self.bytes.extend_from_slice(key);
            self.ends.push(self.bytes.len());
            set.len += 1;
        }
        fresh
    }

    fn key(&self, i: usize) -> &[u8] {
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        &self.bytes[start..self.ends[i]]
    }

    fn contains(&self, mut keys: Range<usize>, key: &[u8]) -> bool {
        keys.any(|i| self.key(i) == key)
    }

    fn truncate(&mut self, len: usize) {
        if len < self.ends.len() {
            self.ends.truncate(len);
            self.bytes
                .truncate(if len == 0 { 0 } else { self.ends[len - 1] });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(i: usize) -> Vec<u8> {
        format!("key{i}").into_bytes()
    }

    #[test]
    fn finds_repeats_below_and_above_the_scan_limit() {
        let mut keys = Keys::default();
        let mut set = keys.open();
        for i in 0..INDEX_FROM * 4 {
            assert!(keys.insert(&mut set, &key(i)));
            assert!(!keys.insert(&mut set, &key(i / 2)));
        }
        assert!(set.index.is_some());
    }

    #[test]
    fn nested_sets_see_only_their_own_keys() {
        let mut keys = Keys::default();
        let mut outer = keys.open();
        assert!(keys.insert(&mut outer, b"a"));
        let mut inner = keys.open();
        assert!(keys.insert(&mut inner, b"a"));
        assert!(keys.insert(&mut inner, b"b"));
        assert!(!keys.insert(&mut inner, b"b"));
        keys.close(&inner);
        let mut sibling = keys.open();
        assert!(keys.insert(&mut sibling, b"b"));
        assert!(keys.insert(&mut outer, b"b"));
        assert!(!keys.insert(&mut outer, b"a"));
    }

    #[test]
    fn an_unclosed_child_does_not_leak_into_its_parent() {
        let mut keys = Keys::default();
        let mut outer = keys.open();
        let mut inner = keys.open();
        assert!(keys.insert(&mut inner, b"x"));
        assert!(keys.insert(&mut outer, b"x"));
        assert_eq!(keys.ends.len(), 1);
    }
}
