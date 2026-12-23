use std::hash::{BuildHasher, RandomState};

use nbt::{BString, Value};

#[test]
fn values_of_different_tags_with_equal_payloads_hash_differently() {
    let state = RandomState::new();
    let pairs = [
        (
            Value::ByteArray(Vec::new()),
            Value::String(BString::default()),
        ),
        (Value::IntArray(Vec::new()), Value::LongArray(Vec::new())),
        (Value::Byte(0), Value::ByteArray(Vec::new())),
    ];
    for (a, b) in pairs {
        assert_ne!(state.hash_one(&a), state.hash_one(&b), "{a:?} / {b:?}");
    }
}
