#![no_main]

use std::borrow::Cow;
use std::collections::BTreeMap;

use libfuzzer_sys::fuzz_target;
use nbt::{ByteArray, Compound, DecodeOptions, Encoding, IntArray, List, LongArray, Value};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
enum Mode {
    A,
    B(i32),
    C { x: i16 },
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Inner<'a> {
    #[serde(borrow)]
    s: Option<Cow<'a, str>>,
    a: Option<i32>,
    #[serde(borrow)]
    v: Option<Vec<Inner<'a>>>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Typed<'a> {
    b: Option<bool>,
    n: Option<u16>,
    f: Option<f32>,
    #[serde(borrow)]
    text: Option<Cow<'a, str>>,
    raw: Option<&'a [u8]>,
    bytes: Option<Vec<u8>>,
    ints: Option<Vec<i32>>,
    signed: Option<Vec<i8>>,
    byte_array: Option<ByteArray>,
    int_array: Option<IntArray>,
    longs: Option<Vec<LongArray>>,
    #[serde(alias = "l")]
    list: Option<Vec<String>>,
    #[serde(borrow)]
    map: Option<BTreeMap<Cow<'a, str>, i64>>,
    pos: Option<[f64; 3]>,
    #[serde(borrow)]
    inner: Option<Box<Inner<'a>>>,
    mode: Option<Mode>,
    rest: Option<Compound>,
    any: Option<Value>,
    lists: Option<List>,
}

#[derive(Deserialize, Debug)]
#[allow(dead_code)]
struct Flat {
    #[serde(alias = "s")]
    set: Option<std::collections::BTreeSet<String>>,
    #[serde(flatten)]
    rest: BTreeMap<String, Value>,
}

#[derive(Deserialize, Debug)]
#[serde(untagged)]
#[allow(dead_code)]
enum Untagged {
    Num(i64),
    Text(String),
    Map(BTreeMap<String, Untagged>),
    Seq(Vec<Untagged>),
}

fuzz_target!(|data: &[u8]| {
    let allow = DecodeOptions::new().with_allow_duplicate_keys(true);
    for encoding in [
        Encoding::BigEndian,
        Encoding::LittleEndian,
        Encoding::NetworkLittleEndian,
        Encoding::NetworkBigEndian,
    ] {
        let _ = nbt::serde::from_slice::<Flat>(data, encoding);
        let _ = nbt::serde::from_slice::<Untagged>(data, encoding);
        let _ = nbt::serde::from_slice_with::<Typed>(data, encoding, &allow);
        let _ = nbt::serde::from_reader::<Untagged>(data, encoding);
        if let Ok(typed) = nbt::serde::from_slice::<Typed>(data, encoding) {
            let encoded = nbt::serde::to_vec(&typed, encoding).expect("decoded value must encode");
            let again: Typed =
                nbt::serde::from_slice(&encoded, encoding).expect("encoded value must decode");
            assert_eq!(
                nbt::serde::to_value(&again).ok(),
                nbt::serde::to_value(&typed).ok()
            );
        }

        let serde_depth = DecodeOptions::new().with_max_depth(nbt::serde::RECURSION_LIMIT);
        let core = nbt::from_slice_with::<Value>(data, encoding, &serde_depth);
        let serde = nbt::serde::from_slice::<Value>(data, encoding);
        assert_eq!(
            core.as_ref().map_err(ToString::to_string),
            serde.as_ref().map_err(ToString::to_string)
        );
        let allow_serde_depth = DecodeOptions::new()
            .with_allow_duplicate_keys(true)
            .with_max_depth(nbt::serde::RECURSION_LIMIT);
        assert_eq!(
            nbt::from_slice_with::<Value>(data, encoding, &allow_serde_depth)
                .map_err(|e| e.to_string()),
            nbt::serde::from_slice_with::<Value>(data, encoding, &allow).map_err(|e| e.to_string())
        );
        let Ok(value) = core else {
            continue;
        };
        let encoded = nbt::to_vec(&value, encoding).expect("decoded value must encode");
        assert_eq!(
            nbt::serde::to_vec(&value, encoding).ok().as_ref(),
            Some(&encoded)
        );
        assert_eq!(nbt::serde::to_value(&value).ok().as_ref(), Some(&value));
        assert_eq!(
            nbt::serde::from_value::<Value>(value.clone()).ok().as_ref(),
            Some(&value)
        );
        assert_eq!(
            nbt::serde::from_value_ref::<Value>(&value).ok().as_ref(),
            Some(&value)
        );
        let _ = nbt::serde::from_value_ref::<Typed>(&value);
        let _ = nbt::serde::from_value_ref::<Flat>(&value);
        assert_eq!(
            nbt::serde::from_value_ref::<Untagged>(&value)
                .map(|v| format!("{v:?}"))
                .map_err(|e| e.to_string()),
            nbt::serde::from_value::<Untagged>(value)
                .map(|v| format!("{v:?}"))
                .map_err(|e| e.to_string())
        );
    }
});
