#![cfg(binary)]

use nbt::{Encoding, Value, compound, from_slice, to_vec};

fn sample() -> Value {
    Value::Compound(compound! { "name" => "Steve\0", "level" => 300, "xp" => 1.5f32 })
}

fn assert_roundtrip(encoding: Encoding) {
    let bytes = to_vec(&sample(), encoding).unwrap();
    assert_eq!(from_slice::<Value>(&bytes, encoding).unwrap(), sample());
}

#[cfg(feature = "big-endian")]
#[test]
fn big_endian_roundtrips() {
    assert_roundtrip(Encoding::BigEndian);
}

#[cfg(feature = "big-endian")]
#[test]
fn big_endian_writes_modified_utf8() {
    let bytes = to_vec(&Value::String("\0".into()), Encoding::BigEndian).unwrap();
    assert_eq!(bytes, [8, 0, 0, 0, 2, 0xC0, 0x80]);
}

#[cfg(feature = "little-endian")]
#[test]
fn little_endian_roundtrips() {
    assert_roundtrip(Encoding::LittleEndian);
}

#[cfg(feature = "little-endian")]
#[test]
fn little_endian_writes_plain_utf8() {
    let bytes = to_vec(&Value::String("\0".into()), Encoding::LittleEndian).unwrap();
    assert_eq!(bytes, [8, 0, 0, 1, 0, 0]);
}

#[cfg(feature = "network-little-endian")]
#[test]
fn network_little_endian_roundtrips() {
    assert_roundtrip(Encoding::NetworkLittleEndian);
}

#[cfg(feature = "network-little-endian")]
#[test]
fn network_little_endian_writes_varints() {
    let bytes = to_vec(&Value::Int(300), Encoding::NetworkLittleEndian).unwrap();
    assert_eq!(bytes, [3, 0, 0xD8, 0x04]);
}

#[cfg(feature = "network-big-endian")]
#[test]
fn network_big_endian_roundtrips() {
    assert_roundtrip(Encoding::NetworkBigEndian);
}

#[cfg(feature = "network-big-endian")]
#[test]
fn network_big_endian_has_no_root_name() {
    let bytes = to_vec(&Value::Byte(7), Encoding::NetworkBigEndian).unwrap();
    assert_eq!(bytes, [1, 7]);
}
