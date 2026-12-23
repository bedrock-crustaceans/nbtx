use nbt::{
    Compound, DecodeOptions, Encoding, ErrorKind, List, Named, Tag, Value, compound, from_reader,
    from_slice, from_slice_with, to_vec,
};

const ENCODINGS: [Encoding; 4] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
    Encoding::NetworkBigEndian,
];

fn sample() -> Compound {
    compound! {
        "name" => "Steve",
        "pos" => List::from(vec![1i32, 64, -3]),
        "inv" => List::from(vec![compound! { "id" => "a" }, compound! { "id" => "b" }]),
    }
}

#[test]
fn every_root_type_roundtrips_in_every_encoding() {
    for encoding in ENCODINGS {
        let compound = sample();
        let bytes = to_vec(&compound, encoding).unwrap();
        assert_eq!(from_slice::<Compound>(&bytes, encoding).unwrap(), compound);
        assert_eq!(
            from_slice::<Value>(&bytes, encoding).unwrap(),
            Value::Compound(compound.clone())
        );
        assert_eq!(to_vec(&Value::Compound(compound), encoding).unwrap(), bytes);

        let list = List::from(vec![1i64, 2, 3]);
        let bytes = to_vec(&list, encoding).unwrap();
        assert_eq!(from_slice::<List>(&bytes, encoding).unwrap(), list);

        let leaf = Value::Short(-7);
        let bytes = to_vec(&leaf, encoding).unwrap();
        assert_eq!(from_slice::<Value>(&bytes, encoding).unwrap(), leaf);
    }
}

#[test]
fn named_roots_keep_their_name_except_in_network_big_endian() {
    for encoding in ENCODINGS {
        let doc = Named::new("Schematic", sample());
        let bytes = to_vec(&doc, encoding).unwrap();
        let back: Named<Compound> = from_slice(&bytes, encoding).unwrap();
        let expected = if encoding == Encoding::NetworkBigEndian {
            ""
        } else {
            "Schematic"
        };
        assert_eq!(back.name, expected, "{encoding:?}");
        assert_eq!(back.value, doc.value);

        let plain: Compound = from_slice(&bytes, encoding).unwrap();
        assert_eq!(plain, doc.value);
    }
}

#[test]
fn a_named_root_writes_its_name_after_the_tag() {
    let doc = Named::new("hi", Value::Byte(1));
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    assert_eq!(bytes, [1, 0, 2, b'h', b'i', 1]);
    let bytes = to_vec(&doc, Encoding::NetworkBigEndian).unwrap();
    assert_eq!(bytes, [1, 1]);
}

#[test]
fn option_roots_map_none_to_a_lone_tag_end() {
    for encoding in ENCODINGS {
        assert_eq!(to_vec(&None::<Value>, encoding).unwrap(), [0]);
        assert_eq!(to_vec(&None::<Named<Compound>>, encoding).unwrap(), [0]);
        assert_eq!(from_slice::<Option<Value>>(&[0], encoding).unwrap(), None);
        assert_eq!(from_slice::<Option<List>>(&[0], encoding).unwrap(), None);
        assert_eq!(
            from_slice::<Option<Named<Compound>>>(&[0], encoding).unwrap(),
            None
        );

        let some = Some(Named::new("n", sample()));
        let bytes = to_vec(&some, encoding).unwrap();
        assert_eq!(to_vec(some.as_ref().unwrap(), encoding).unwrap(), bytes);
        let back = from_slice::<Option<Named<Compound>>>(&bytes, encoding).unwrap();
        assert_eq!(back.map(Named::into_inner), some.map(Named::into_inner));
    }
}

#[test]
fn a_lone_tag_end_is_an_error_without_option() {
    for encoding in ENCODINGS {
        let err = from_slice::<Value>(&[0], encoding).unwrap_err();
        assert!(matches!(err.kind(), ErrorKind::UnexpectedEndTag), "{err}");
        assert_eq!(err.offset(), Some(1));
        let err = from_slice::<Named<Compound>>(&[0], encoding).unwrap_err();
        assert!(matches!(err.kind(), ErrorKind::UnexpectedEndTag), "{err}");
    }
}

#[test]
fn a_root_of_the_wrong_tag_is_rejected_before_its_payload() {
    let bytes = to_vec(&Value::Int(1), Encoding::BigEndian).unwrap();
    let err = from_slice::<Compound>(&bytes, Encoding::BigEndian).unwrap_err();
    assert!(matches!(
        err.kind(),
        ErrorKind::UnexpectedType {
            expected: Tag::Compound,
            found: Tag::Int,
            ..
        }
    ));
    assert_eq!(err.offset(), Some(3));

    let err = from_slice::<Option<List>>(&bytes, Encoding::BigEndian).unwrap_err();
    assert!(matches!(
        err.kind(),
        ErrorKind::UnexpectedType {
            expected: Tag::List,
            found: Tag::Int,
            ..
        }
    ));
}

#[test]
fn trailing_bytes_are_rejected_by_from_slice_only() {
    let mut bytes = to_vec(&sample(), Encoding::LittleEndian).unwrap();
    let len = bytes.len();
    bytes.push(0);
    let err = from_slice::<Compound>(&bytes, Encoding::LittleEndian).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::TrailingData));
    assert_eq!(err.offset(), Some(len as u64));

    let mut rest = bytes.as_slice();
    let read: Compound = from_reader(&mut rest, Encoding::LittleEndian).unwrap();
    assert_eq!(read, sample());
    assert_eq!(rest, [0]);
}

#[test]
fn decode_options_apply_to_every_root_type() {
    let bytes = to_vec(&sample(), Encoding::LittleEndian).unwrap();
    let tight = DecodeOptions::new().with_max_bytes(4);
    for err in [
        from_slice_with::<Value>(&bytes, Encoding::LittleEndian, &tight).unwrap_err(),
        from_slice_with::<Named<Compound>>(&bytes, Encoding::LittleEndian, &tight).unwrap_err(),
        from_slice_with::<Option<Compound>>(&bytes, Encoding::LittleEndian, &tight).unwrap_err(),
    ] {
        assert!(
            matches!(err.kind(), ErrorKind::MaxBytesExceeded { max: 4, .. }),
            "{err}"
        );
    }
}
