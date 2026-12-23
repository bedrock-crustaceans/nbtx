use std::collections::{BTreeMap, HashMap};

use nbt::{Compound, DecodeOptions, Encoding, ErrorKind, Value};
use serde::Deserialize;

use crate::ENCODINGS;

fn repeated(encoding: Encoding) -> Vec<u8> {
    let first = nbt::to_vec(&nbt::compound! { "a" => 1, "b" => 2 }, encoding).unwrap();
    let extra = nbt::to_vec(&nbt::compound! { "a" => 3 }, encoding).unwrap();
    let header = if encoding == Encoding::NetworkBigEndian {
        1
    } else if encoding == Encoding::NetworkLittleEndian {
        2
    } else {
        3
    };
    let mut bytes = first[..first.len() - 1].to_vec();
    bytes.extend_from_slice(&extra[header..]);
    bytes
}

#[derive(Deserialize, Debug, PartialEq)]
struct Ab {
    a: i32,
    b: i32,
}

#[derive(Deserialize, Debug, PartialEq)]
struct Aliased {
    #[serde(alias = "b")]
    a: i32,
}

#[test]
fn repeated_keys_are_errors_by_default() {
    for encoding in ENCODINGS {
        let bytes = repeated(encoding);
        let core = nbt::from_slice::<Value>(&bytes, encoding).unwrap_err();
        for err in [
            nbt::serde::from_slice::<Ab>(&bytes, encoding).unwrap_err(),
            nbt::serde::from_slice::<HashMap<String, i32>>(&bytes, encoding).unwrap_err(),
            nbt::serde::from_slice::<Value>(&bytes, encoding).unwrap_err(),
            nbt::serde::from_slice::<Compound>(&bytes, encoding).unwrap_err(),
        ] {
            assert!(
                matches!(err.kind(), ErrorKind::DuplicateKey { key, .. } if key == "a"),
                "{err}"
            );
            assert_eq!(err.offset(), core.offset(), "{encoding:?}");
        }
    }
}

#[test]
fn allowed_repeated_keys_keep_the_last_value() {
    let options = DecodeOptions::new().with_allow_duplicate_keys(true);
    for encoding in ENCODINGS {
        let bytes = repeated(encoding);
        let ab: Ab = nbt::serde::from_slice_with(&bytes, encoding, &options).unwrap();
        assert_eq!(ab, Ab { a: 3, b: 2 });
        let map: BTreeMap<String, i32> =
            nbt::serde::from_slice_with(&bytes, encoding, &options).unwrap();
        assert_eq!(map["a"], 3);
        let value: Value = nbt::serde::from_slice_with(&bytes, encoding, &options).unwrap();
        assert_eq!(
            value,
            nbt::from_slice_with::<Value>(&bytes, encoding, &options).unwrap()
        );
        let read: Ab = nbt::serde::from_reader_with(bytes.as_slice(), encoding, &options).unwrap();
        assert_eq!(read, Ab { a: 3, b: 2 });
    }
}

#[test]
fn a_name_and_its_alias_are_a_duplicate() {
    let doc = nbt::compound! { "a" => 1, "b" => 2 };
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        for options in [
            DecodeOptions::new(),
            DecodeOptions::new().with_allow_duplicate_keys(true),
        ] {
            let err =
                nbt::serde::from_slice_with::<Aliased>(&bytes, encoding, &options).unwrap_err();
            assert!(
                matches!(err.kind(), ErrorKind::DuplicateKey { .. }),
                "{err}"
            );
        }
    }
    let err = crate::from_value::<Aliased>(doc.into()).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::DuplicateKey { .. }),
        "{err}"
    );
}

#[test]
fn flattened_keys_written_twice_are_a_duplicate() {
    #[derive(serde::Serialize)]
    struct Flat {
        a: i32,
        #[serde(flatten)]
        rest: BTreeMap<String, i32>,
    }
    let flat = Flat {
        a: 1,
        rest: BTreeMap::from([("a".into(), 2)]),
    };
    for err in [
        nbt::serde::to_value(&flat).unwrap_err(),
        nbt::serde::to_vec(&flat, Encoding::BigEndian).unwrap_err(),
    ] {
        assert!(
            matches!(err.kind(), ErrorKind::DuplicateKey { key, .. } if key == "a"),
            "{err}"
        );
    }
}

fn be_compound(entries: &[(&str, i32)]) -> Vec<u8> {
    let mut out = vec![10, 0, 0];
    for (name, v) in entries {
        out.extend([3, 0, name.len() as u8]);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.push(0);
    out
}

#[test]
fn allowed_repeats_keep_the_last_value_in_every_compound_form() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct WithFlatten {
        a: i32,
        #[serde(flatten)]
        rest: BTreeMap<String, Value>,
    }
    #[derive(Deserialize, Debug, PartialEq)]
    enum Mode {
        A(i32),
    }
    #[derive(Deserialize, Debug, PartialEq)]
    struct Pair(i32, i32);
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(untagged)]
    enum Untagged {
        Ab { a: i32, b: i32 },
    }

    let allow = DecodeOptions::new().with_allow_duplicate_keys(true);
    let decode = |bytes: &[u8]| -> Value {
        nbt::from_slice_with(bytes, Encoding::BigEndian, &allow).unwrap()
    };

    let bytes = be_compound(&[("a", 1), ("b", 2), ("a", 3)]);
    let flat: WithFlatten =
        nbt::serde::from_slice_with(&bytes, Encoding::BigEndian, &allow).unwrap();
    assert_eq!((flat.a, flat.rest.get("b")), (3, Some(&Value::Int(2))));
    let untagged: Untagged =
        nbt::serde::from_slice_with(&bytes, Encoding::BigEndian, &allow).unwrap();
    assert_eq!(untagged, Untagged::Ab { a: 3, b: 2 });
    let map: HashMap<String, i32> =
        nbt::serde::from_slice_with(&bytes, Encoding::BigEndian, &allow).unwrap();
    assert_eq!(map["a"], 3);

    let bytes = be_compound(&[("A", 1), ("A", 2)]);
    let direct: Mode = nbt::serde::from_slice_with(&bytes, Encoding::BigEndian, &allow).unwrap();
    assert_eq!(direct, Mode::A(2));
    assert_eq!(
        crate::from_value::<Mode>(decode(&bytes)).unwrap(),
        Mode::A(2)
    );

    let bytes = be_compound(&[("0", 1), ("0", 2), ("1", 3)]);
    let direct: Pair = nbt::serde::from_slice_with(&bytes, Encoding::BigEndian, &allow).unwrap();
    assert_eq!(direct, Pair(2, 3));
    assert_eq!(
        crate::from_value::<Pair>(decode(&bytes)).unwrap(),
        Pair(2, 3)
    );

    for bytes in [
        be_compound(&[("a", 1), ("b", 2), ("a", 3)]),
        be_compound(&[("A", 1), ("A", 2)]),
        be_compound(&[("0", 1), ("0", 2), ("1", 3)]),
    ] {
        let err = nbt::serde::from_slice::<Pair>(&bytes, Encoding::BigEndian).unwrap_err();
        assert!(!matches!(err.kind(), ErrorKind::Custom(_)), "{err}");
        let err = nbt::serde::from_slice::<WithFlatten>(&bytes, Encoding::BigEndian);
        assert!(err.is_err());
    }
}

#[test]
fn errors_of_last_wins_compounds_point_at_the_compound() {
    #[derive(Deserialize, Debug)]
    #[allow(dead_code)]
    struct Outer {
        x: i32,
        inner: Inner,
    }
    #[derive(Deserialize, Debug)]
    #[allow(dead_code)]
    struct Inner {
        a: String,
    }
    let mut bytes = vec![10, 0, 0, 3, 0, 1, b'x', 0, 0, 0, 1, 10, 0, 5];
    bytes.extend_from_slice(b"inner");
    let inner_at = bytes.len() as u64;
    bytes.extend(&be_compound(&[("a", 1)])[3..]);
    bytes.push(0);
    let err = nbt::serde::from_slice::<Outer>(&bytes, Encoding::BigEndian).unwrap_err();
    assert_eq!(err.offset(), Some(inner_at + 4));
    let allow = DecodeOptions::new().with_allow_duplicate_keys(true);
    let err =
        nbt::serde::from_slice_with::<Outer>(&bytes, Encoding::BigEndian, &allow).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
        "{err}"
    );
    assert_eq!(err.offset(), Some(3));
}

#[test]
fn serializers_reject_a_key_written_twice() {
    use serde::ser::{SerializeMap, Serializer};

    #[derive(serde::Serialize)]
    struct RenamedTwice {
        a: i32,
        #[serde(rename = "a")]
        b: i32,
    }
    #[derive(serde::Serialize)]
    enum Variant {
        S {
            a: i32,
            #[serde(rename = "a")]
            b: Option<i32>,
        },
    }
    struct NoneThenSome;
    impl serde::Serialize for NoneThenSome {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let mut m = s.serialize_map(None)?;
            m.serialize_entry("k", &None::<i32>)?;
            m.serialize_entry("k", &Some(1))?;
            m.end()
        }
    }
    let duplicate = |kind: &ErrorKind| matches!(kind, ErrorKind::DuplicateKey { key, .. } if key == "a" || key == "k");
    let check = |result: Result<(), nbt::Error>| {
        let err = result.expect_err("accepted");
        assert!(duplicate(err.kind()), "{err}");
    };
    for encoding in ENCODINGS {
        check(nbt::serde::to_vec(&RenamedTwice { a: 1, b: 2 }, encoding).map(drop));
        check(nbt::serde::to_vec(&Variant::S { a: 1, b: None }, encoding).map(drop));
        check(nbt::serde::to_vec(&NoneThenSome, encoding).map(drop));
    }
    check(nbt::serde::to_value(&RenamedTwice { a: 1, b: 2 }).map(drop));
    check(nbt::serde::to_value(&Variant::S { a: 1, b: None }).map(drop));
    check(nbt::serde::to_value(&NoneThenSome).map(drop));
}

#[test]
fn nested_structs_reject_a_field_name_written_twice() {
    #[derive(serde::Serialize)]
    struct RenamedTwice {
        a: i32,
        #[serde(rename = "a")]
        b: i32,
    }
    #[derive(serde::Serialize)]
    struct Holder {
        inner: RenamedTwice,
    }
    let holder = Holder {
        inner: RenamedTwice { a: 1, b: 2 },
    };
    for encoding in ENCODINGS {
        let err = nbt::serde::to_vec(&holder, encoding).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::DuplicateKey { .. }),
            "{err}"
        );
    }
}

#[test]
fn a_skipped_unknown_field_is_not_inspected_for_repeats() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Plain {
        a: i32,
    }
    let mut bytes = be_compound(&[("a", 1)]);
    bytes.pop();
    bytes.extend([10, 0, 5]);
    bytes.extend_from_slice(b"extra");
    bytes.extend(&be_compound(&[("k", 1), ("k", 2)])[3..]);
    bytes.push(0);
    let err = nbt::from_slice::<Value>(&bytes, Encoding::BigEndian).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::DuplicateKey { .. }));
    let plain: Plain = nbt::serde::from_slice(&bytes, Encoding::BigEndian).unwrap();
    assert_eq!(plain, Plain { a: 1 });
}
