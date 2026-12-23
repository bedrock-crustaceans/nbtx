use std::borrow::Cow;

use nbt::{Encoding, Value, compound};
use serde::Deserialize;

use crate::ENCODINGS;

#[derive(Deserialize)]
struct Borrowed<'a> {
    id: &'a str,
    raw: &'a [u8],
    text_bytes: &'a [u8],
    #[serde(borrow)]
    name: Cow<'a, str>,
    keys: std::collections::BTreeMap<&'a str, i32>,
}

fn inside(bytes: &[u8], ptr: *const u8) -> bool {
    bytes.as_ptr_range().contains(&ptr)
}

#[test]
fn strings_and_bytes_borrow_from_the_input() {
    let doc = Value::from(compound! {
        "id" => "minecraft:stone",
        "raw" => Value::ByteArray(vec![1, 2, 3]),
        "text_bytes" => "abc",
        "name" => "plain é",
        "keys" => compound! { "k" => 1 },
    });
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        let b: Borrowed = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert_eq!(b.id, "minecraft:stone");
        assert!(inside(&bytes, b.id.as_ptr()), "{encoding:?}");
        assert_eq!(b.raw, [1, 2, 3]);
        assert!(inside(&bytes, b.raw.as_ptr()));
        assert_eq!(b.text_bytes, b"abc");
        assert!(inside(&bytes, b.text_bytes.as_ptr()));
        assert!(matches!(b.name, Cow::Borrowed(_)), "{encoding:?}");
        assert_eq!(b.name, "plain é");
        let (key, _) = b.keys.iter().next().unwrap();
        assert!(inside(&bytes, key.as_ptr()));
    }
}

#[test]
fn empty_byte_slices_round_trip() {
    #[derive(serde::Serialize, Deserialize, Debug, PartialEq)]
    struct Raw<'a> {
        raw: &'a [u8],
    }
    #[derive(Deserialize)]
    struct CowRaw<'a> {
        #[serde(borrow)]
        raw: Cow<'a, [u8]>,
    }
    let raw = Raw { raw: &[] };
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(&raw, encoding).unwrap();
        assert_eq!(
            nbt::serde::from_slice::<Raw>(&bytes, encoding).unwrap(),
            raw
        );
        let value = nbt::from_slice::<Value>(&bytes, encoding).unwrap();
        assert_eq!(nbt::serde::from_value_ref::<Raw>(&value).unwrap(), raw);
        let owned = CowRaw::deserialize(value).unwrap();
        assert!(owned.raw.is_empty());
    }
}

#[test]
fn modified_utf8_falls_back_to_owned() {
    #[derive(Deserialize)]
    struct Text<'a> {
        #[serde(borrow)]
        a: Cow<'a, str>,
        #[serde(borrow)]
        b: Cow<'a, str>,
    }
    let doc = Value::from(compound! { "a" => "nul\0here", "b" => "emoji \u{1F600}" });
    for encoding in [Encoding::BigEndian, Encoding::NetworkBigEndian] {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        let t: Text = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert!(matches!(t.a, Cow::Owned(_)));
        assert!(matches!(t.b, Cow::Owned(_)));
        assert_eq!(t.a, "nul\0here");
        assert_eq!(t.b, "emoji \u{1F600}");
        #[derive(Deserialize)]
        #[allow(dead_code)]
        struct Strict<'a> {
            a: &'a str,
        }
        assert!(nbt::serde::from_slice::<Strict>(&bytes, encoding).is_err());
    }
    for encoding in [Encoding::LittleEndian, Encoding::NetworkLittleEndian] {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        let t: Text = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert!(matches!(t.a, Cow::Borrowed(_)));
        assert!(matches!(t.b, Cow::Borrowed(_)));
    }
}

#[test]
fn a_converted_big_endian_string_fills_only_owning_byte_fields() {
    #[derive(Deserialize, Debug)]
    struct Borrowed<'a> {
        #[allow(dead_code)]
        s: &'a [u8],
    }
    #[derive(Deserialize, Debug)]
    struct Owning<'a> {
        #[serde(borrow)]
        s: Cow<'a, [u8]>,
    }
    let encoding = Encoding::BigEndian;
    let converted = nbt::to_vec(&compound! { "s" => "a\0b" }, encoding).unwrap();
    assert!(nbt::serde::from_slice::<Borrowed>(&converted, encoding).is_err());
    let owning = nbt::serde::from_slice::<Owning>(&converted, encoding).unwrap();
    assert!(matches!(owning.s, Cow::Owned(_)));
    assert_eq!(&*owning.s, b"a\0b");
    let plain = nbt::to_vec(&compound! { "s" => "ab" }, encoding).unwrap();
    let borrowed = nbt::serde::from_slice::<Borrowed>(&plain, encoding).unwrap();
    assert!(plain.as_ptr_range().contains(&borrowed.s.as_ptr()));
}
