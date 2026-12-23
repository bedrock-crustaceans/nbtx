use bstr::BString;
#[cfg(feature = "facet")]
use facet::Facet;
#[cfg(feature = "facet")]
use nbt::Named;
use nbt::{
    Compound, DecodeOptions, Encoding, ErrorKind, List, Value, from_reader, to_vec, to_writer,
};

const ENCODINGS: [Encoding; 3] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
];

fn comp(entries: &[(&str, Value)]) -> Value {
    Value::Compound(
        entries
            .iter()
            .map(|(k, v)| (BString::from(*k), v.clone()))
            .collect::<Compound>(),
    )
}

#[test]
fn to_writer_matches_to_vec() {
    let doc = comp(&[("a", Value::Int(1)), ("s", Value::String("hi".into()))]);

    let mut be = Vec::new();
    to_writer(&mut be, &doc, Encoding::BigEndian).unwrap();
    assert_eq!(be, to_vec(&doc, Encoding::BigEndian).unwrap());

    let mut le = Vec::new();
    to_writer(&mut le, &doc, Encoding::LittleEndian).unwrap();
    assert_eq!(le, nbt::to_vec(&doc, Encoding::LittleEndian).unwrap());

    let mut var = Vec::new();
    to_writer(&mut var, &doc, Encoding::NetworkLittleEndian).unwrap();
    assert_eq!(var, to_vec(&doc, Encoding::NetworkLittleEndian).unwrap());
}

#[test]
fn to_writer_appends_to_an_existing_buffer() {
    let mut buf = b"HEADER".to_vec();
    to_writer(&mut buf, &Value::Int(1), Encoding::BigEndian).unwrap();
    to_writer(&mut buf, &Value::Int(2), Encoding::BigEndian).unwrap();

    assert!(buf.starts_with(b"HEADER"));
    let mut rest = &buf[6..];
    assert_eq!(
        from_reader::<Value>(&mut rest, Encoding::BigEndian).unwrap(),
        Value::Int(1)
    );
    assert_eq!(
        from_reader::<Value>(&mut rest, Encoding::BigEndian).unwrap(),
        Value::Int(2)
    );
    assert!(rest.is_empty(), "both documents must have been consumed");
}

#[test]
fn a_reader_is_left_positioned_after_the_document_it_decoded() {
    let mut stream = Vec::new();
    to_writer(
        &mut stream,
        &comp(&[("first", Value::Byte(1))]),
        Encoding::BigEndian,
    )
    .unwrap();
    to_writer(
        &mut stream,
        &Value::String("second".into()),
        Encoding::BigEndian,
    )
    .unwrap();
    to_writer(
        &mut stream,
        &Value::List(List::Long(vec![3])),
        Encoding::BigEndian,
    )
    .unwrap();
    stream.extend_from_slice(b"trailing bytes that are not NBT");

    let mut cursor = stream.as_slice();
    assert_eq!(
        from_reader::<Value>(&mut cursor, Encoding::BigEndian).unwrap(),
        comp(&[("first", Value::Byte(1))])
    );
    assert_eq!(
        from_reader::<Value>(&mut cursor, Encoding::BigEndian).unwrap(),
        Value::String("second".into())
    );
    assert_eq!(
        from_reader::<Value>(&mut cursor, Encoding::BigEndian).unwrap(),
        Value::List(List::Long(vec![3]))
    );
    assert_eq!(
        cursor, b"trailing bytes that are not NBT",
        "trailing data must be left untouched for the caller"
    );
}

#[test]
fn consecutive_varint_documents_decode_from_one_reader() {
    let mut stream = Vec::new();
    for n in [0i32, 1, -1, i32::MAX, i32::MIN] {
        to_writer(&mut stream, &Value::Int(n), Encoding::NetworkLittleEndian).unwrap();
    }
    let mut cursor = stream.as_slice();
    for n in [0i32, 1, -1, i32::MAX, i32::MIN] {
        assert_eq!(
            nbt::from_reader::<Value>(&mut cursor, Encoding::NetworkLittleEndian).unwrap(),
            Value::Int(n)
        );
    }
    assert!(cursor.is_empty());
}

#[cfg(feature = "facet")]
#[test]
fn a_failed_encode_writes_nothing() {
    let doc = comp(&[
        ("ok", Value::Int(1)),
        (
            "bad",
            Value::String(bstr::BString::from(vec![b'x'; usize::from(u16::MAX) + 1])),
        ),
    ]);
    let mut buf = Vec::new();
    let err = to_writer(&mut buf, &doc, Encoding::BigEndian).expect_err("must fail");
    assert!(matches!(err.kind(), ErrorKind::StringTooLong { .. }));
    assert!(buf.is_empty());

    #[derive(Facet)]
    struct Doc {
        ok: i32,
        bad: Vec<Value>,
    }
    let mixed = Doc {
        ok: 1,
        bad: vec![Value::Byte(1), Value::Short(2)],
    };
    let err = nbt::facet::to_writer(&mut buf, &mixed, Encoding::BigEndian)
        .expect_err("a mixed Vec<Value> must be refused");
    assert!(
        matches!(
            err.kind(),
            ErrorKind::HeterogeneousList {
                expected: nbt::Tag::Byte,
                found: nbt::Tag::Short,
                ..
            }
        ),
        "got {err:?}"
    );
    assert!(buf.is_empty());
}

#[cfg(feature = "facet")]
#[test]
fn the_entry_points_accept_unsized_values() {
    let bytes = nbt::facet::to_vec("hello", Encoding::BigEndian).unwrap();
    assert_eq!(
        nbt::facet::from_reader::<String>(&mut bytes.as_slice(), Encoding::BigEndian).unwrap(),
        "hello"
    );

    let slice: &[i32] = &[1, 2, 3];
    let bytes = nbt::facet::to_vec(slice, Encoding::BigEndian).unwrap();
    assert_eq!(
        from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian).unwrap(),
        Value::List(nbt::List::Int(vec![1, 2, 3]))
    );
}

#[test]
fn decoding_works_from_any_io_read() {
    let bytes = to_vec(&comp(&[("a", Value::Int(1))]), Encoding::BigEndian).unwrap();
    let mut cursor = std::io::Cursor::new(bytes.clone());
    assert_eq!(
        from_reader::<Value>(&mut cursor, Encoding::BigEndian).unwrap(),
        comp(&[("a", Value::Int(1))])
    );

    struct Trickle<'a>(&'a [u8]);
    impl std::io::Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() || buf.is_empty() {
                return Ok(0);
            }
            buf[0] = self.0[0];
            self.0 = &self.0[1..];
            Ok(1)
        }
    }
    let mut trickle = Trickle(&bytes);
    assert_eq!(
        from_reader::<Value>(&mut trickle, Encoding::BigEndian).unwrap(),
        comp(&[("a", Value::Int(1))])
    );
}

#[test]
fn a_trickling_reader_still_fills_arrays_and_strings() {
    struct Trickle<'a>(&'a [u8]);
    impl std::io::Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.len().min(buf.len()).min(3);
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }
    let doc = comp(&[
        (
            "bytes",
            Value::ByteArray((0..500).map(|i| i as u8).collect()),
        ),
        ("text", Value::String(BString::from("x".repeat(500)))),
        ("ints", Value::IntArray((0..200).collect())),
    ]);
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let mut trickle = Trickle(&bytes);
    assert_eq!(
        from_reader::<Value>(&mut trickle, Encoding::BigEndian).unwrap(),
        doc
    );
}

#[cfg(feature = "facet")]
#[test]
fn named_new_and_into_inner() {
    let named = Named::new("root", Value::Int(7));
    assert_eq!(named.name, "root");
    assert_eq!(named.value, Value::Int(7));
    assert_eq!(named.into_inner(), Value::Int(7));

    let raw = Named::new(BString::from(vec![0xffu8, 0xfe]), 1i32);
    let bytes = nbt::facet::to_vec(&raw, Encoding::BigEndian).unwrap();
    let back: Named<i32> =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, raw);
}

#[cfg(feature = "facet")]
#[test]
fn a_named_field_is_an_ordinary_compound() {
    #[derive(Facet, Debug, PartialEq)]
    struct Holder {
        inner: Named<i32>,
    }
    let h = Holder {
        inner: Named::new("not a root name", 5),
    };
    let bytes = nbt::facet::to_vec(&h, Encoding::BigEndian).unwrap();
    let as_value: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    let inner = as_value.as_compound().unwrap()[&BString::from("inner")]
        .as_compound()
        .unwrap();
    assert_eq!(inner.len(), 2, "name and value are ordinary keys here");
    assert_eq!(
        inner.get("name"),
        Some(&Value::String("not a root name".into()))
    );

    let back: Holder = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, h);
}

#[test]
fn the_default_depth_limit_is_512() {
    assert_eq!(nbt::DecodeOptions::DEFAULT_MAX_DEPTH, 512);
}

#[test]
fn from_slice_rejects_trailing_data_with_its_offset() {
    for encoding in ENCODINGS {
        let mut bytes = to_vec(&Value::Int(7), encoding).unwrap();
        let end = bytes.len() as u64;
        bytes.push(0);
        let err = nbt::from_slice::<Value>(&bytes, encoding).expect_err("trailing byte");
        assert!(matches!(err.kind(), ErrorKind::TrailingData), "{err}");
        assert_eq!(err.offset(), Some(end));

        let exact = to_vec(&Value::Int(7), encoding).unwrap();
        assert_eq!(
            nbt::from_slice::<Value>(&exact, encoding).unwrap(),
            Value::Int(7)
        );
    }
}

#[test]
fn from_reader_does_not_check_for_trailing_data() {
    for encoding in ENCODINGS {
        let mut bytes = to_vec(&Value::Int(7), encoding).unwrap();
        let end = bytes.len();
        bytes.extend_from_slice(&[1, 2, 3]);
        let mut cursor = bytes.as_slice();
        assert_eq!(
            from_reader::<Value>(&mut cursor, encoding).unwrap(),
            Value::Int(7)
        );
        assert_eq!(cursor, &bytes[end..]);
    }
}

#[test]
fn the_with_variants_apply_the_options() {
    let doc = comp(&[("a", Value::Int(1))]);
    let tight = DecodeOptions::new().with_max_bytes(4);
    for encoding in ENCODINGS {
        let bytes = to_vec(&doc, encoding).unwrap();
        let err = nbt::from_slice_with::<Value>(&bytes, encoding, &tight).expect_err("too big");
        assert!(
            matches!(err.kind(), ErrorKind::MaxBytesExceeded { max: 4, .. }),
            "{err}"
        );
        let err = nbt::from_reader_with::<Value>(bytes.as_slice(), encoding, &tight)
            .expect_err("too big");
        assert!(
            matches!(err.kind(), ErrorKind::MaxBytesExceeded { max: 4, .. }),
            "{err}"
        );

        let roomy = DecodeOptions::new().with_max_bytes(bytes.len());
        assert_eq!(
            nbt::from_slice_with::<Value>(&bytes, encoding, &roomy).unwrap(),
            doc
        );
        assert_eq!(
            nbt::from_reader_with::<Value>(bytes.as_slice(), encoding, &roomy).unwrap(),
            doc
        );
    }
}

#[test]
fn a_lone_tag_end_decodes_as_none_for_an_option_root() {
    for encoding in ENCODINGS {
        assert_eq!(
            nbt::from_slice::<Option<Value>>(&[0x00], encoding).unwrap(),
            None
        );
        assert_eq!(
            nbt::from_slice::<Option<Compound>>(&[0x00], encoding).unwrap(),
            None
        );
        let mut cursor: &[u8] = &[0x00, 0xAA];
        assert_eq!(
            from_reader::<Option<Value>>(&mut cursor, encoding).unwrap(),
            None
        );
        assert_eq!(cursor, &[0xAA]);
    }
}

#[test]
fn none_encodes_as_a_lone_tag_end_and_some_roundtrips() {
    for encoding in ENCODINGS {
        assert_eq!(to_vec(&None::<Value>, encoding).unwrap(), [0x00]);
        let mut buf = Vec::new();
        to_writer(&mut buf, &None::<Compound>, encoding).unwrap();
        assert_eq!(buf, [0x00]);

        let doc = Some(comp(&[("a", Value::Int(1))]));
        let bytes = to_vec(&doc, encoding).unwrap();
        assert_eq!(bytes, to_vec(doc.as_ref().unwrap(), encoding).unwrap());
        assert_eq!(
            nbt::from_slice::<Option<Value>>(&bytes, encoding).unwrap(),
            doc
        );
    }
}

#[cfg(feature = "facet")]
#[test]
fn a_non_option_root_rejects_a_lone_tag_end() {
    for encoding in ENCODINGS {
        let err = nbt::from_slice::<Value>(&[0x00], encoding).expect_err("lone TAG_End");
        assert!(matches!(err.kind(), ErrorKind::UnexpectedEndTag), "{err}");
        let err = nbt::from_slice::<Compound>(&[0x00], encoding).expect_err("lone TAG_End");
        assert!(matches!(err.kind(), ErrorKind::UnexpectedEndTag), "{err}");
        let err = nbt::facet::from_reader::<i32>(&[0x00][..], encoding).expect_err("lone TAG_End");
        assert!(matches!(err.kind(), ErrorKind::UnexpectedEndTag), "{err}");
    }
}

#[test]
fn every_encoding_roundtrips_a_document_through_every_entry_point() {
    let doc = comp(&[("a", Value::Int(300)), ("s", Value::String("hi".into()))]);
    for encoding in ENCODINGS {
        let bytes = to_vec(&doc, encoding).unwrap();
        assert_eq!(nbt::from_slice::<Value>(&bytes, encoding).unwrap(), doc);
        assert_eq!(
            from_reader::<Value>(bytes.as_slice(), encoding).unwrap(),
            doc
        );
        assert_eq!(
            nbt::from_slice_with::<Value>(&bytes, encoding, &DecodeOptions::new()).unwrap(),
            doc
        );
    }
}

#[test]
fn truncated_readers_report_the_same_offset_as_slices() {
    for doc in [
        nbt::compound! { "text" => "some text" },
        nbt::compound! { "bytes" => Value::ByteArray(vec![1; 9]) },
        nbt::compound! { "ints" => Value::IntArray(vec![1; 9]) },
    ] {
        for encoding in [Encoding::BigEndian, Encoding::LittleEndian] {
            let bytes = nbt::to_vec(&doc, encoding).unwrap();
            for end in 0..bytes.len() {
                let slice = nbt::from_slice::<Value>(&bytes[..end], encoding).unwrap_err();
                let reader = nbt::from_reader::<Value>(&bytes[..end], encoding).unwrap_err();
                assert!(
                    matches!(reader.kind(), ErrorKind::UnexpectedEof),
                    "{reader}"
                );
                assert_eq!(reader.offset(), slice.offset(), "{encoding:?} {end}");
            }
        }
    }
}
