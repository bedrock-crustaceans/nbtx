use nbt::{Encoding, ErrorKind, Tag, Value, compound};
use serde::{Deserialize, Serialize};

use crate::ENCODINGS;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Level(i8);

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Flags(u8);

fn is_list_expected(kind: &ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::UnexpectedType {
            expected: Tag::List,
            found: Tag::ByteArray,
            ..
        }
    )
}

#[test]
fn sequences_of_byte_values_round_trip() {
    let values = vec![Value::Byte(1), Value::Byte(-2)];
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(&values, encoding).unwrap();
        assert_eq!(
            nbt::from_slice::<Value>(&bytes, encoding).unwrap(),
            Value::List(nbt::List::Byte(vec![1, -2]))
        );
        let back: Vec<Value> = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back, values);
    }
    let tree = nbt::serde::to_value(&values).unwrap();
    assert_eq!(crate::from_value::<Vec<Value>>(tree).unwrap(), values);
}

#[test]
fn sequences_of_byte_newtypes_round_trip() {
    let levels = vec![Level(1), Level(-3)];
    let flags = vec![Flags(0), Flags(200)];
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(&levels, encoding).unwrap();
        assert_eq!(
            nbt::serde::from_slice::<Vec<Level>>(&bytes, encoding).unwrap(),
            levels
        );
        let bytes = nbt::serde::to_vec(&flags, encoding).unwrap();
        assert_eq!(
            nbt::serde::from_slice::<Vec<Flags>>(&bytes, encoding).unwrap(),
            flags
        );
    }
    let tree = nbt::serde::to_value(&levels).unwrap();
    assert_eq!(crate::from_value::<Vec<Level>>(tree).unwrap(), levels);
    let tree = nbt::serde::to_value(&flags).unwrap();
    assert_eq!(crate::from_value::<Vec<Flags>>(tree).unwrap(), flags);
}

#[test]
fn byte_arrays_fill_only_byte_sequences() {
    let bytes = nbt::to_vec(&Value::ByteArray(vec![1]), Encoding::BigEndian).unwrap();
    let tree = Value::ByteArray(vec![1]);
    macro_rules! rejects {
        ($($t:ty),*) => {$(
            let err = nbt::serde::from_slice::<$t>(&bytes, Encoding::BigEndian).unwrap_err();
            assert!(is_list_expected(err.kind()), "{}: {err}", stringify!($t));
            let err = crate::from_value::<$t>(tree.clone()).unwrap_err();
            assert!(is_list_expected(err.kind()), "{}: {err}", stringify!($t));
        )*};
    }
    rejects!(
        Vec<String>,
        Vec<i32>,
        Vec<bool>,
        Vec<Vec<u8>>,
        Vec<nbt::Compound>,
        Vec<nbt::List>,
        Vec<nbt::IntArray>,
        Vec<std::collections::BTreeMap<String, i8>>
    );
    assert_eq!(
        nbt::serde::from_slice::<Vec<Option<u8>>>(&bytes, Encoding::BigEndian).unwrap(),
        [Some(1)]
    );
}

#[test]
fn an_empty_byte_array_fills_any_sequence() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Names {
        v: Vec<String>,
    }
    let doc = compound! { "v" => Value::ByteArray(Vec::new()) };
    let bytes = nbt::to_vec(&doc, Encoding::BigEndian).unwrap();
    assert_eq!(
        nbt::serde::from_slice::<Names>(&bytes, Encoding::BigEndian).unwrap(),
        Names { v: Vec::new() }
    );
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Payload {
    data: Vec<u8>,
    #[serde(with = "nbt::serde::buffered")]
    small: u8,
    #[serde(with = "nbt::serde::buffered")]
    wide: u64,
}

fn payload() -> Payload {
    Payload {
        data: vec![0, 1, 200, 255],
        small: 200,
        wide: u64::MAX,
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Flattened {
    id: i32,
    #[serde(flatten)]
    payload: Payload,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(tag = "t")]
enum Tagged {
    A { data: Vec<u8> },
    B(Payload),
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(untagged)]
enum Untagged {
    Text(String),
    Payload(Payload),
}

fn round_trip<T>(value: &T)
where
    T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(value, encoding).unwrap();
        assert_eq!(
            &nbt::serde::from_slice::<T>(&bytes, encoding).unwrap(),
            value
        );
    }
    let tree = nbt::serde::to_value(value).unwrap();
    assert_eq!(&crate::from_value::<T>(tree).unwrap(), value);
}

#[test]
fn buffered_content_reads_byte_arrays_and_unsigned_fields() {
    round_trip(&Flattened {
        id: 1,
        payload: payload(),
    });
    round_trip(&Tagged::A {
        data: vec![1, 2, 255],
    });
    round_trip(&Tagged::B(payload()));
    round_trip(&Untagged::Payload(payload()));
    round_trip(&Untagged::Text("x".into()));
}

#[test]
fn plain_unsigned_fields_with_the_top_bit_set_fail_when_buffered() {
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Inner {
        x: u8,
    }
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Outer {
        #[serde(flatten)]
        inner: Inner,
    }
    for x in [0, 127] {
        round_trip(&Outer { inner: Inner { x } });
    }
    let bytes = nbt::serde::to_vec(
        &Outer {
            inner: Inner { x: 200 },
        },
        Encoding::BigEndian,
    )
    .unwrap();
    assert!(nbt::serde::from_slice::<Outer>(&bytes, Encoding::BigEndian).is_err());
    round_trip(&Inner { x: 200 });
}

#[test]
fn unsigned_fields_reject_out_of_range_values() {
    #[derive(Deserialize, Debug)]
    struct Small {
        #[serde(with = "nbt::serde::buffered")]
        #[allow(dead_code)]
        v: u8,
    }
    for (value, ok) in [
        (Value::Byte(-1), true),
        (Value::Short(255), true),
        (Value::Short(256), false),
        (Value::Short(-129), false),
    ] {
        let tree = Value::from(compound! { "v" => value.clone() });
        let typed = crate::from_value::<Small>(tree.clone());
        assert_eq!(typed.is_ok(), matches!(value, Value::Byte(_)), "{value:?}");
        #[derive(Deserialize, Debug)]
        struct Flat {
            #[serde(flatten)]
            #[allow(dead_code)]
            small: Small,
        }
        assert_eq!(crate::from_value::<Flat>(tree).is_ok(), ok, "{value:?}");
    }
}

#[test]
fn values_keep_byte_arrays_through_buffered_content() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Rest {
        a: i32,
        #[serde(flatten)]
        rest: std::collections::BTreeMap<String, Value>,
    }
    let doc = compound! {
        "a" => 1,
        "bytes" => Value::ByteArray(vec![0, 200]),
        "list" => nbt::List::Byte(vec![1, -1]),
        "nested" => nbt::List::ByteArray(vec![vec![1], vec![2, 3]]),
        "empty" => Value::ByteArray(Vec::new()),
    };
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        let rest = nbt::serde::from_slice::<Rest>(&bytes, encoding)
            .unwrap()
            .rest;
        assert_eq!(rest["bytes"], Value::ByteArray(vec![0, 200]));
        assert_eq!(rest["list"], Value::List(nbt::List::Byte(vec![1, -1])));
        assert_eq!(
            rest["nested"],
            Value::List(nbt::List::ByteArray(vec![vec![1], vec![2, 3]]))
        );
        assert_eq!(rest["empty"], Value::List(nbt::List::End));
    }
    let json = serde_json::to_value(
        crate::from_value::<serde_json::Value>(Value::ByteArray(vec![1, 255])).unwrap(),
    )
    .unwrap();
    assert_eq!(json, serde_json::json!([1, 255]));
}

#[test]
fn the_byte_array_wrapper_reads_only_a_byte_array() {
    let array = nbt::ByteArray(vec![1, 255]);
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(&array, encoding).unwrap();
        assert_eq!(
            nbt::from_slice::<Value>(&bytes, encoding).unwrap(),
            Value::ByteArray(vec![1, 255])
        );
        assert_eq!(
            nbt::serde::from_slice::<nbt::ByteArray>(&bytes, encoding).unwrap(),
            array
        );
    }
    let tree = Value::ByteArray(vec![1, 255]);
    assert_eq!(nbt::serde::to_value(&array).unwrap(), tree);
    assert_eq!(
        crate::from_value::<nbt::ByteArray>(tree.clone()).unwrap(),
        array
    );
    assert_eq!(
        nbt::serde::from_value_ref::<nbt::ByteArray>(&tree).unwrap(),
        array
    );
    let json = serde_json::to_string(&array).unwrap();
    assert_eq!(
        serde_json::from_str::<nbt::ByteArray>(&json).unwrap(),
        array
    );

    for other in [
        Value::List(nbt::List::Byte(vec![1])),
        Value::List(nbt::List::End),
        Value::String("a".into()),
        Value::IntArray(vec![1]),
    ] {
        let expected_mismatch = |err: &nbt::Error| {
            matches!(
                err.kind(),
                ErrorKind::UnexpectedType {
                    expected: Tag::ByteArray,
                    ..
                }
            )
        };
        let err = crate::from_value::<nbt::ByteArray>(other.clone()).unwrap_err();
        assert!(expected_mismatch(&err), "{other:?}: {err}");
        let err = nbt::serde::from_value_ref::<nbt::ByteArray>(&other).unwrap_err();
        assert!(expected_mismatch(&err), "{other:?}: {err}");
        let bytes = nbt::to_vec(&other, Encoding::BigEndian).unwrap();
        let err =
            nbt::serde::from_slice::<nbt::ByteArray>(&bytes, Encoding::BigEndian).unwrap_err();
        assert!(expected_mismatch(&err), "{other:?}: {err}");
    }
}

#[test]
fn signed_bytes_are_a_list_and_unsigned_bytes_an_array() {
    let signed = vec![1i8, -1];
    let unsigned = vec![1u8, 255];
    assert_eq!(
        nbt::serde::to_value(&signed).unwrap(),
        Value::List(nbt::List::Byte(vec![1, -1]))
    );
    assert_eq!(
        nbt::serde::to_value(&unsigned).unwrap(),
        Value::ByteArray(vec![1, 255])
    );
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(&signed, encoding).unwrap();
        assert_eq!(
            nbt::from_slice::<Value>(&bytes, encoding).unwrap(),
            Value::List(nbt::List::Byte(vec![1, -1]))
        );
        let bytes = nbt::serde::to_vec(&unsigned, encoding).unwrap();
        assert_eq!(
            nbt::from_slice::<Value>(&bytes, encoding).unwrap(),
            Value::ByteArray(vec![1, 255])
        );
    }
    assert_eq!(
        nbt::serde::to_value(&(1u8, -1i8)).unwrap(),
        Value::ByteArray(vec![1, 255])
    );
    assert_eq!(
        nbt::serde::to_value(&(-1i8, 1u8)).unwrap(),
        Value::List(nbt::List::Byte(vec![-1, 1]))
    );
}
