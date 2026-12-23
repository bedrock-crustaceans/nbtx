#[cfg(feature = "facet")]
use nbt::{Compound, Named};
use nbt::{Encoding, Value, compound, from_slice, to_vec};

#[cfg(feature = "facet")]
const ENCODINGS: [Encoding; 3] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
];

#[cfg(feature = "facet")]
#[test]
fn an_optional_named_root_round_trips() {
    for encoding in ENCODINGS {
        let some = Some(Named::new("root", compound! { "a" => 1 }));
        let bytes = to_vec(&some, encoding).unwrap();
        assert_eq!(
            from_slice::<Option<Named<Compound>>>(&bytes, encoding).unwrap(),
            some
        );
        assert_eq!(
            from_slice::<Named<Compound>>(&bytes, encoding).unwrap(),
            some.clone().unwrap()
        );

        let scalar = Some(Named::new("x", 5i32));
        let bytes = nbt::facet::to_vec(&scalar, encoding).unwrap();
        assert_eq!(
            nbt::facet::from_slice::<Option<Named<i32>>>(&bytes, encoding).unwrap(),
            scalar
        );

        let none: Option<Named<Value>> = None;
        let bytes = to_vec(&none, encoding).unwrap();
        assert_eq!(
            from_slice::<Option<Named<Value>>>(&bytes, encoding).unwrap(),
            None
        );
    }
}

#[test]
fn big_endian_strings_with_nul_are_written_as_modified_utf8() {
    let bytes = to_vec(&Value::from("a\0b"), Encoding::BigEndian).unwrap();
    assert_eq!(bytes, [8, 0, 0, 0, 4, b'a', 0xC0, 0x80, b'b']);
    let canonical = [8, 0, 0, 0, 4, b'a', 0xC0, 0x80, b'b'];
    let value: Value = from_slice(&canonical, Encoding::BigEndian).unwrap();
    assert_eq!(value, Value::from("a\0b"));
    assert_eq!(to_vec(&value, Encoding::BigEndian).unwrap(), canonical);

    let le = to_vec(&Value::from("a\0b"), Encoding::LittleEndian).unwrap();
    assert_eq!(le, [8, 0, 0, 3, 0, b'a', 0, b'b']);
}

#[test]
fn raw_bytes_that_form_modified_utf8_read_back_as_utf8() {
    let raw = Value::String(nbt::BString::from(&b"\xC0\x80"[..]));
    let bytes = to_vec(&raw, Encoding::BigEndian).unwrap();
    assert_eq!(bytes, [8, 0, 0, 0, 2, 0xC0, 0x80]);
    let back: Value = from_slice(&bytes, Encoding::BigEndian).unwrap();
    assert_eq!(back, Value::from("\0"));
    for encoding in [Encoding::LittleEndian, Encoding::NetworkLittleEndian] {
        let bytes = to_vec(&raw, encoding).unwrap();
        assert_eq!(from_slice::<Value>(&bytes, encoding).unwrap(), raw);
    }
}

#[cfg(feature = "facet")]
#[derive(facet::Facet, Debug, PartialEq)]
struct Deep {
    a: Option<Box<Deep>>,
    b: Option<Vec<u8>>,
    c: Option<nbt::IntArray>,
}

#[cfg(feature = "facet")]
fn deep(levels: usize) -> Deep {
    let mut node = Deep {
        a: None,
        b: Some(vec![1]),
        c: Some(nbt::IntArray(vec![2])),
    };
    for _ in 1..levels {
        node = Deep {
            a: Some(Box::new(node)),
            b: None,
            c: None,
        };
    }
    node
}

#[cfg(feature = "facet")]
fn on_big_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

#[cfg(feature = "facet")]
#[test]
fn typed_arrays_do_not_count_as_a_nesting_level() {
    on_big_stack(typed_arrays_at_max_depth);
}

#[cfg(feature = "facet")]
fn typed_arrays_at_max_depth() {
    let max = nbt::DecodeOptions::DEFAULT_MAX_DEPTH;
    let value = deep(max);
    let tree = nbt::facet::to_value(&value).unwrap();
    assert_eq!(nbt::facet::from_value::<Deep>(tree.clone()).unwrap(), value);
    for encoding in ENCODINGS {
        let bytes = nbt::facet::to_vec(&value, encoding).unwrap();
        assert_eq!(to_vec(&tree, encoding).unwrap(), bytes);
        assert_eq!(from_slice::<Value>(&bytes, encoding).unwrap(), tree);
        assert_eq!(
            nbt::facet::from_slice::<Deep>(&bytes, encoding).unwrap(),
            value
        );
    }
    assert!(nbt::facet::to_vec(&deep(max + 1), Encoding::BigEndian).is_err());
}

#[cfg(feature = "facet")]
#[derive(facet::Facet, Debug, PartialEq, Default)]
struct Inner {
    a: Option<i32>,
    b: Option<i32>,
}

#[cfg(feature = "facet")]
fn entry(out: &mut Vec<u8>, encoding: Encoding, key: &str, value: &Value) {
    let doc = to_vec(&Named::new(key, value.clone()), encoding).unwrap();
    out.extend_from_slice(&doc);
}

#[cfg(feature = "facet")]
#[derive(facet::Facet, Debug)]
struct RepeatedStruct {
    t: Inner,
}

#[cfg(feature = "facet")]
#[derive(facet::Facet, Debug)]
struct RepeatedArray {
    a: [i32; 2],
}

#[cfg(feature = "facet")]
#[test]
fn a_repeated_key_of_a_struct_or_array_field_is_an_error() {
    for encoding in ENCODINGS {
        let mut doc = to_vec(&Compound::new(), encoding).unwrap();
        doc.pop();
        entry(&mut doc, encoding, "t", &compound! { "a" => 1 }.into());
        entry(&mut doc, encoding, "t", &compound! { "b" => 2 }.into());
        doc.push(0);
        let err = nbt::facet::from_slice::<RepeatedStruct>(&doc, encoding).unwrap_err();
        assert!(matches!(err.kind(), nbt::ErrorKind::DuplicateKey { key, .. } if key == "t"));

        let mut doc = to_vec(&Compound::new(), encoding).unwrap();
        doc.pop();
        entry(&mut doc, encoding, "a", &nbt::List::from(vec![1, 2]).into());
        entry(&mut doc, encoding, "a", &nbt::List::from(vec![3, 4]).into());
        doc.push(0);
        let err = nbt::facet::from_slice::<RepeatedArray>(&doc, encoding).unwrap_err();
        assert!(matches!(err.kind(), nbt::ErrorKind::DuplicateKey { key, .. } if key == "a"));
    }
}

#[test]
fn network_strings_may_exceed_65535_bytes() {
    let long = Value::String(nbt::BString::from(vec![b'a'; 70_000]));
    let doc: Value = compound! { "s" => long.clone() }.into();
    let bytes = to_vec(&doc, Encoding::NetworkLittleEndian).unwrap();
    assert_eq!(
        from_slice::<Value>(&bytes, Encoding::NetworkLittleEndian).unwrap(),
        doc
    );
    for (encoding, limit) in [
        (Encoding::BigEndian, 65_535),
        (Encoding::LittleEndian, 32_767),
    ] {
        let err = to_vec(&doc, encoding).unwrap_err();
        assert!(matches!(
            err.kind(),
            nbt::ErrorKind::StringTooLong { len: 70_000, max, .. } if *max == limit
        ));
    }
    let tight = nbt::DecodeOptions::new().with_max_memory(60_000);
    let err =
        nbt::from_slice_with::<Value>(&bytes, Encoding::NetworkLittleEndian, &tight).unwrap_err();
    assert!(matches!(
        err.kind(),
        nbt::ErrorKind::MaxMemoryExceeded { .. }
    ));
}
