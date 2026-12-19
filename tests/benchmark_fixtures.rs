//! Keep benchmark interoperability checks in the regular test suite as well.
#![cfg(feature = "nbt")]

#[path = "../benches/support/mod.rs"]
mod support;

use nbtx::{BigEndian, EndiannessImpl, LittleEndian, Value, VarintEndian};
use quartz_nbt::io::{Flavor, read_nbt, write_nbt};

fn check_variant<E: EndiannessImpl>(value: &Value) -> usize {
    let bytes = nbtx::to_bytes::<E>(value).unwrap();
    let mut reader = bytes.as_slice();
    let decoded: Value = nbtx::from_bytes::<E, Value>(&mut reader).unwrap();
    assert_eq!(&decoded, value);
    assert!(reader.is_empty());
    bytes.len()
}

#[test]
fn synthetic_fixtures_roundtrip_in_every_variant_and_comparison_library() {
    let mut previous_size = 0;
    for fixture in support::fixtures() {
        let size = check_variant::<BigEndian>(&fixture.value);
        assert!(size > previous_size, "{} should be larger", fixture.name);
        previous_size = size;
        check_variant::<LittleEndian>(&fixture.value);
        check_variant::<VarintEndian>(&fixture.value);

        let bytes = nbtx::to_be_bytes(&fixture.value).unwrap();
        let fast: fastnbt::Value = fastnbt::from_bytes(&bytes).unwrap();
        let (quartz, name) = read_nbt(&mut bytes.as_slice(), Flavor::Uncompressed).unwrap();
        assert!(name.is_empty());
        let fast_bytes = fastnbt::to_bytes(&fast).unwrap();
        let mut quartz_bytes = Vec::new();
        write_nbt(&mut quartz_bytes, None, &quartz, Flavor::Uncompressed).unwrap();
        for encoded in [&fast_bytes, &quartz_bytes] {
            let mut reader = encoded.as_slice();
            let decoded: Value = nbtx::from_be_bytes(&mut reader).unwrap();
            assert_eq!(decoded, fixture.value, "{} changed", fixture.name);
            assert!(reader.is_empty());
            assert_eq!(encoded.len(), bytes.len());
        }
    }
}
