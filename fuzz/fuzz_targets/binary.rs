#![no_main]

use std::collections::BTreeMap;

use facet::Facet;
use libfuzzer_sys::fuzz_target;
use nbt::{Compound, Encoding, Value};

#[derive(Facet, Debug)]
#[facet(nbt::variant_as(u8), nbt::lenient_width(i32))]
#[repr(u8)]
enum Mode {
    A = 0,
    B = 200,
}

#[derive(Facet, Debug)]
struct Inner {
    a: Option<i32>,
    s: Option<String>,
    v: Option<Vec<Inner>>,
}

#[derive(Facet, Debug)]
struct Typed {
    b: Option<bool>,
    n: Option<u16>,
    #[facet(nbt::lenient_width(i8, i64))]
    f: Option<f32>,
    text: Option<nbt::BString>,
    bytes: Option<Vec<u8>>,
    ints: Option<Vec<i32>>,
    signed: Option<Vec<i8>>,
    byte_array: Option<nbt::ByteArray>,
    int_array: Option<nbt::IntArray>,
    longs: Option<Vec<nbt::LongArray>>,
    #[facet(alias = "l")]
    list: Option<Vec<String>>,
    map: Option<BTreeMap<String, i64>>,
    pos: Option<[f64; 3]>,
    inner: Option<Box<Inner>>,
    inners: Vec<Inner>,
    mode: Option<Mode>,
    rest: Option<Compound>,
    any: Option<Value>,
    #[facet(default)]
    shorts: Box<[i16]>,
}

#[derive(Facet, Debug)]
struct Nested {
    #[facet(alias = "o")]
    opt: Option<Vec<i32>>,
    #[facet(flatten)]
    inner: Inner,
}

#[derive(Facet, Debug)]
struct Flat {
    #[facet(alias = "s")]
    set: Option<std::collections::BTreeSet<String>>,
    #[facet(flatten)]
    nested: Option<Nested>,
    #[facet(flatten)]
    rest: BTreeMap<String, Value>,
}

fn round_trip<T: Facet<'static> + std::fmt::Debug>(data: &[u8], encoding: Encoding) {
    let Ok(value) = nbt::facet::from_slice::<T>(data, encoding) else {
        return;
    };
    let encoded = nbt::facet::to_vec(&value, encoding).expect("decoded struct must encode");
    let again =
        nbt::facet::from_slice::<T>(&encoded, encoding).expect("encoded struct must decode");
    assert_eq!(format!("{value:?}"), format!("{again:?}"));
}

fuzz_target!(|data: &[u8]| {
    for encoding in [
        Encoding::BigEndian,
        Encoding::LittleEndian,
        Encoding::NetworkLittleEndian,
        Encoding::NetworkBigEndian,
    ] {
        round_trip::<Typed>(data, encoding);
        round_trip::<Flat>(data, encoding);
        let allow = nbt::DecodeOptions::new().with_allow_duplicate_keys(true);
        let _ = nbt::facet::from_slice_with::<Typed>(data, encoding, &allow);
        let _ = nbt::facet::from_slice_with::<Flat>(data, encoding, &allow);
        let _ = nbt::from_slice_with::<Value>(data, encoding, &allow);
        let typed = nbt::facet::from_slice::<Value>(data, encoding);
        let Ok(value) = nbt::from_slice::<Value>(data, encoding) else {
            assert!(typed.is_err());
            continue;
        };
        assert_eq!(typed.ok().as_ref(), Some(&value));
        let encoded = nbt::to_vec(&value, encoding).expect("decoded value must encode");
        assert_eq!(
            nbt::facet::to_vec(&value, encoding).ok().as_ref(),
            Some(&encoded)
        );
        let decoded: Value =
            nbt::from_slice(&encoded, encoding).expect("encoded value must decode");
        assert_eq!(value, decoded);
        let _ = nbt::facet::from_value::<Typed>(value.clone());
        let _ = nbt::facet::from_value::<Flat>(value);
    }
});
