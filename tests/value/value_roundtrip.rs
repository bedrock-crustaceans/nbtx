use bstr::BString;
use nbt::{Compound, Encoding, ErrorKind, List, Value, from_reader, to_vec};

const ENCODINGS: [Encoding; 3] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
];

#[test]
fn value_every_tag_byte_identical() {
    let value = Value::Compound(Compound::from([
        ("byte", Value::Byte(-5)),
        ("short", Value::Short(1234)),
        ("int", Value::Int(70_000)),
        ("long", Value::Long(5_000_000_000)),
        ("float", Value::Float(1.5)),
        ("double", Value::Double(2.5)),
        ("byte_array", Value::ByteArray(vec![0, 0x7f, 0x80, 0xff])),
        ("int_array", Value::IntArray(vec![1, -2, 3])),
        ("long_array", Value::LongArray(vec![100, -200])),
        ("string", Value::String("Hello, World!".into())),
        ("list", Value::List(List::Int(vec![1, 2, 3]))),
        (
            "compound",
            Value::Compound(Compound::from([("k", Value::Byte(1))])),
        ),
    ]));

    for enc in ENCODINGS {
        let bytes = to_vec(&value, enc).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, value);
        let re = to_vec(&back, enc).unwrap();
        assert_eq!(re, bytes, "byte-identical re-encode");

        let c = back.as_compound().unwrap();
        assert!(c["byte_array"].is_byte_array());
        assert!(c["int_array"].is_int_array());
        assert!(c["long_array"].is_long_array());
        assert!(c["list"].is_list());
        assert!(c["compound"].is_compound());
    }
}

#[test]
fn value_empty_containers_keep_tags() {
    let value = Value::Compound(Compound::from([
        ("byte_array", Value::ByteArray(Vec::new())),
        ("int_array", Value::IntArray(Vec::new())),
        ("long_array", Value::LongArray(Vec::new())),
        ("list", Value::List(List::End)),
        ("compound", Value::Compound(Compound::new())),
    ]));

    for enc in ENCODINGS {
        let bytes = to_vec(&value, enc).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, value);
        assert_eq!(to_vec(&back, enc).unwrap(), bytes);

        let c = back.as_compound().unwrap();
        assert!(c["byte_array"].as_byte_array().unwrap().is_empty());
        assert!(c["int_array"].is_int_array());
        assert!(c["long_array"].is_long_array());
        assert!(c["list"].as_list().unwrap().is_empty());
        assert!(c["compound"].as_compound().unwrap().is_empty());
    }
}

#[test]
fn value_non_utf8_roundtrip() {
    let raw_value: BString = BString::from(vec![0x68, 0x69, 0xff, 0xfe, 0x00, 0x80, 0x21]);
    let raw_key: BString = BString::from(vec![0x6b, 0xff, 0xfe, 0x79]);
    assert!(std::str::from_utf8(raw_value.as_ref()).is_err());
    assert!(std::str::from_utf8(raw_key.as_ref()).is_err());

    let value = Value::Compound(Compound::from([
        (
            BString::from("plain"),
            Value::String("Hello, World!".into()),
        ),
        (raw_key.clone(), Value::String(raw_value.clone())),
        (
            BString::from("nested"),
            Value::Compound(Compound::from([(
                raw_key.clone(),
                Value::List(List::String(vec![raw_value.clone(), "mixed".into()])),
            )])),
        ),
    ]));

    for enc in ENCODINGS {
        let bytes = to_vec(&value, enc).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, value);
        assert_eq!(to_vec(&back, enc).unwrap(), bytes);

        let c = back.as_compound().unwrap();
        assert_eq!(c.get(&raw_key).unwrap().as_bstr().unwrap(), &raw_value);
    }
}

#[test]
fn value_mixed_arrays_no_cross_contamination() {
    let value = Value::Compound(Compound::from([
        ("ba", Value::ByteArray(vec![1, 2, 3])),
        ("ia", Value::IntArray(vec![1, 2, 3])),
        ("la", Value::LongArray(vec![1, 2, 3])),
        ("li", Value::List(List::Byte(vec![1, 2, 3]))),
    ]));

    for enc in ENCODINGS {
        let bytes = to_vec(&value, enc).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, value);

        let c = back.as_compound().unwrap();
        assert!(c["ba"].is_byte_array());
        assert!(c["ia"].is_int_array());
        assert!(c["la"].is_long_array());
        assert!(c["li"].is_list());
    }
}

#[test]
fn heterogeneous_list_errors_without_dropping_keys() {
    let err = List::try_from(vec![Value::Byte(1), Value::Int(300)]);
    assert!(
        matches!(&err, Err(e) if matches!(e.kind(), ErrorKind::HeterogeneousList { .. })),
        "expected HeterogeneousList error, got {err:?}"
    );

    let value = Value::Compound(Compound::from([
        ("good", Value::List(List::Byte(vec![1]))),
        ("trailing", Value::Int(7)),
    ]));
    for enc in ENCODINGS {
        let bytes = to_vec(&value, enc).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, value);
    }
}

#[test]
fn varint_boundary_values() {
    let value = Value::Compound(Compound::from([
        ("i_min", Value::Int(i32::MIN)),
        ("i_max", Value::Int(i32::MAX)),
        ("l_min", Value::Long(i64::MIN)),
        ("l_max", Value::Long(i64::MAX)),
    ]));

    let bytes = to_vec(&value, Encoding::NetworkLittleEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::NetworkLittleEndian).unwrap();
    assert_eq!(back, value);
}

#[test]
fn deeply_nested_and_large_array_roundtrip() {
    let mut deep = Value::Byte(1);
    for _ in 0..nbt::DecodeOptions::DEFAULT_MAX_DEPTH - 2 {
        deep = Value::Compound(Compound::from([("n", deep)]));
    }
    let large = Value::IntArray((0..50_000).collect());
    let root = Value::Compound(Compound::from([("deep", deep), ("large", large)]));

    for enc in ENCODINGS {
        let bytes = to_vec(&root, enc).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, root);
    }
}

#[test]
fn malformed_nbt_returns_err_not_panic() {
    let value = Value::Compound(Compound::from([
        ("s", Value::String("hello".into())),
        ("a", Value::IntArray(vec![1, 2, 3, 4])),
    ]));
    let bytes = to_vec(&value, Encoding::BigEndian).unwrap();
    for cut in 0..bytes.len() {
        let res: Result<Value, _> = from_reader(&mut &bytes[..cut], Encoding::BigEndian);
        let _ = res;
    }

    let res: Result<Value, _> = from_reader(&mut [99u8, 0, 0].as_slice(), Encoding::BigEndian);
    assert!(matches!(
        res.unwrap_err().kind(),
        ErrorKind::InvalidTag { found: 99, .. }
    ));

    let mut malicious = Vec::new();
    malicious.push(10u8);
    malicious.extend_from_slice(&0u16.to_be_bytes());
    malicious.push(7u8);
    malicious.extend_from_slice(&1u16.to_be_bytes());
    malicious.push(b'x');
    malicious.extend_from_slice(&0x7fff_ffffi32.to_be_bytes());
    let res: Result<Value, _> = from_reader(&mut malicious.as_slice(), Encoding::BigEndian);
    assert!(res.is_err());
}
