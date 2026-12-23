use crate::support::hex;
use bstr::BString;
use nbt::{Compound, Encoding, Value, from_reader, to_vec};

fn compound(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Compound(
        entries
            .into_iter()
            .map(|(k, v)| (BString::from(k), v))
            .collect::<Compound>(),
    )
}

fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.as_compound().unwrap().get(key).unwrap()
}

mod be {
    pub fn str_payload(out: &mut Vec<u8>, s: &[u8]) {
        out.extend_from_slice(&(s.len() as u16).to_be_bytes());
        out.extend_from_slice(s);
    }
    pub fn root_compound() -> Vec<u8> {
        let mut v = vec![10u8];
        str_payload(&mut v, b"");
        v
    }
    pub fn entry_header(out: &mut Vec<u8>, tag: u8, key: &[u8]) {
        out.push(tag);
        str_payload(out, key);
    }
    pub fn end(out: &mut Vec<u8>) {
        out.push(0);
    }
}

#[test]
fn overlong_varint32_is_rejected() {
    let bytes = hex(concat!("0a00", "0301", "61", "ffffffffff7f", "00"));
    assert!(
        from_reader::<Value>(&mut bytes.as_slice(), Encoding::NetworkLittleEndian).is_err(),
        "a varint32 that does not terminate within 5 bytes must be rejected"
    );
}

#[test]
fn overlong_varint64_is_rejected() {
    let bytes = hex(concat!(
        "0a00",
        "0401",
        "61",
        "ffffffffffffffffffff7f",
        "00"
    ));
    assert!(
        from_reader::<Value>(&mut bytes.as_slice(), Encoding::NetworkLittleEndian).is_err(),
        "a varint64 that does not terminate within 10 bytes must be rejected"
    );
}

#[test]
fn overlong_varints_report_invalid_varint_on_every_path() {
    let cases: [(&str, &str); 4] = [
        ("Int", concat!("0a00", "0301", "61", "ffffffffff7f", "00")),
        (
            "Long",
            concat!("0a00", "0401", "61", "ffffffffffffffffffff7f", "00"),
        ),
        (
            "String length",
            concat!("0a00", "0801", "61", "ffffffffff7f"),
        ),
        (
            "ByteArray length",
            concat!("0a00", "0701", "61", "ffffffffff7f"),
        ),
    ];
    for (label, h) in cases {
        let bytes = hex(h);
        let err = from_reader::<Value>(&mut bytes.as_slice(), Encoding::NetworkLittleEndian)
            .expect_err(&format!("{label}: an overlong varint must be rejected"));
        assert!(
            matches!(err.kind(), nbt::ErrorKind::InvalidVarint { .. }),
            "{label}: expected InvalidVarint, got {err}"
        );
    }
}

#[test]
fn maximum_width_varints_are_accepted() {
    for v in [
        Value::Int(i32::MIN),
        Value::Int(i32::MAX),
        Value::Long(i64::MIN),
        Value::Long(i64::MAX),
    ] {
        let doc = compound([("a", v.clone())]);
        let bytes = to_vec(&doc, Encoding::NetworkLittleEndian).unwrap();
        assert_eq!(
            from_reader::<Value>(&mut bytes.as_slice(), Encoding::NetworkLittleEndian).unwrap(),
            doc
        );
    }
    assert_eq!(
        to_vec(&Value::Int(i32::MIN), Encoding::NetworkLittleEndian)
            .unwrap()
            .len(),
        2 + 5
    );
    assert_eq!(
        to_vec(&Value::Long(i64::MIN), Encoding::NetworkLittleEndian)
            .unwrap()
            .len(),
        2 + 10
    );
}

#[test]
fn varint_string_length_is_checked_against_the_input_before_allocating() {
    let bytes = hex(concat!("0a00", "0801", "61", "ffffffff0f"));
    let err = from_reader::<Value>(&mut bytes.as_slice(), Encoding::NetworkLittleEndian)
        .expect_err("must reject a length the input cannot hold");
    assert!(
        matches!(
            err.kind(),
            nbt::ErrorKind::UnexpectedEof
                | nbt::ErrorKind::MaxMemoryExceeded { .. }
                | nbt::ErrorKind::MaxBytesExceeded { .. }
        ),
        "{err}"
    );
    let full = {
        let mut v = hex(concat!("0a00", "0801", "61", "808004"));
        v.extend(std::iter::repeat_n(b'x', 65536));
        v.push(0x00);
        v
    };
    assert!(from_reader::<Value>(&mut full.as_slice(), Encoding::NetworkLittleEndian).is_ok());
}

#[test]
fn string_one_byte_over_max_len_is_rejected_on_write() {
    let doc = compound([("s", Value::String(BString::from(vec![b'a'; 65536])))]);
    assert!(
        to_vec(&doc, Encoding::BigEndian).is_err(),
        "a 65536-byte string exceeds MAX_STRING_LEN and must be refused"
    );
}

#[test]
fn string_far_over_max_len_is_rejected_on_write() {
    let value = compound([("s", Value::String(BString::from(vec![b'a'; 70_000])))]);
    assert!(
        to_vec(&value, Encoding::BigEndian).is_err(),
        "a 70000-byte string exceeds MAX_STRING_LEN and must be refused"
    );
}

#[test]
fn string_over_max_len_is_rejected_little_endian() {
    let v = compound([("a", Value::String(vec![b'x'; 70000].into()))]);
    assert!(to_vec(&v, Encoding::LittleEndian).is_err());
}

#[test]
fn string_length_at_the_u16_wrap_point_does_not_corrupt() {
    let s = vec![b'x'; 65536];
    let v = compound([("a", Value::String(s.into()))]);
    match to_vec(&v, Encoding::LittleEndian) {
        Err(_) => {}
        Ok(bytes) => {
            let back: Result<Value, _> = from_reader(&mut bytes.as_slice(), Encoding::LittleEndian);
            let ok = matches!(&back, Ok(rt) if rt == &v);
            assert!(
                ok,
                "encoding a 65536-byte string must either error or round-trip"
            );
        }
    }
}

#[test]
fn oversized_string_never_silently_corrupts_the_stream() {
    let original = BString::from(vec![b'a'; 70_000]);
    let doc = compound([("s", Value::String(original.clone()))]);
    let Ok(bytes) = to_vec(&doc, Encoding::BigEndian) else {
        return;
    };
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian)
        .expect("encoded output must be decodable");
    assert_eq!(
        get(&back, "s"),
        &Value::String(original),
        "70000-byte string must round-trip, not corrupt the stream"
    );
}

#[test]
fn oversized_string_is_refused_and_max_len_still_encodes() {
    let value = compound([("s", Value::String(BString::from(vec![b'a'; 70_000])))]);
    let err = to_vec(&value, Encoding::BigEndian).expect_err("a 70000-byte string must be refused");
    assert!(
        matches!(err.kind(), nbt::ErrorKind::StringTooLong { .. }),
        "got {err}"
    );

    let ok = BString::from(vec![b'a'; u16::MAX as usize]);
    let value = compound([("s", Value::String(ok.clone()))]);
    let bytes = to_vec(&value, Encoding::BigEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(get(&back, "s"), &Value::String(ok));
}

#[test]
fn compound_key_one_byte_over_max_len_is_rejected() {
    let key = BString::from(vec![b'k'; 65536]);
    let doc = Value::Compound(Compound::from([(key, Value::Int(1))]));
    assert!(
        to_vec(&doc, Encoding::BigEndian).is_err(),
        "a 65536-byte compound key exceeds MAX_STRING_LEN and must be refused"
    );
}

#[test]
fn compound_key_far_over_max_len_is_rejected() {
    let value = Value::Compound(Compound::from([(
        BString::from("a".repeat(70_000)),
        Value::Int(1),
    )]));
    assert!(
        to_vec(&value, Encoding::BigEndian).is_err(),
        "a 70000-byte key must error"
    );
}

#[test]
fn deep_nesting_is_rejected_on_decode() {
    let mut bytes = hex("0a0000");
    for _ in 0..2000 {
        bytes.extend(hex("0a010061"));
    }
    bytes.extend(std::iter::repeat_n(0x00u8, 2001));

    let err = from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian)
        .expect_err("2000 nested compounds must be refused");
    assert!(
        matches!(err.kind(), nbt::ErrorKind::MaxDepthExceeded { .. }),
        "expected MaxDepthExceeded, got {err}"
    );
}

#[test]
fn deep_compound_nesting_is_rejected() {
    let depth = 700usize;
    let mut buf = vec![10u8];
    be::str_payload(&mut buf, b"");
    for _ in 0..depth {
        buf.push(10);
        be::str_payload(&mut buf, b"n");
    }
    buf.push(1);
    be::str_payload(&mut buf, b"leaf");
    buf.push(7);
    for _ in 0..=depth {
        be::end(&mut buf);
    }
    let err = from_reader::<Value>(&mut buf.as_slice(), Encoding::BigEndian)
        .expect_err("a depth-bounded reader must reject 700-deep nesting");
    assert!(
        matches!(err.kind(), nbt::ErrorKind::MaxDepthExceeded { .. }),
        "got {err}"
    );
}

#[test]
fn deep_list_nesting_is_rejected_rather_than_overflowing_the_stack() {
    let mut buf = be::root_compound();
    be::entry_header(&mut buf, 9, b"l");
    for _ in 0..50_000 {
        buf.push(9);
        buf.extend_from_slice(&1i32.to_be_bytes());
    }
    buf.push(0);
    buf.extend_from_slice(&0i32.to_be_bytes());
    be::end(&mut buf);

    let err = from_reader::<Value>(&mut buf.as_slice(), Encoding::BigEndian)
        .expect_err("50000 nested lists must be refused");
    assert!(
        matches!(err.kind(), nbt::ErrorKind::MaxDepthExceeded { .. }),
        "expected MaxDepthExceeded, got {err}"
    );
}

#[test]
fn depth_limit_boundary_is_exactly_max_depth() {
    fn nested_lists(depth: usize) -> Vec<u8> {
        let mut buf = be::root_compound();
        be::entry_header(&mut buf, 9, b"l");
        for _ in 0..depth - 2 {
            buf.push(9);
            buf.extend_from_slice(&1i32.to_be_bytes());
        }
        buf.push(0);
        buf.extend_from_slice(&0i32.to_be_bytes());
        be::end(&mut buf);
        buf
    }

    assert!(
        from_reader::<Value>(
            &mut nested_lists(nbt::DecodeOptions::DEFAULT_MAX_DEPTH).as_slice(),
            Encoding::BigEndian
        )
        .is_ok(),
        "a document exactly at DecodeOptions::DEFAULT_MAX_DEPTH must still decode"
    );
    assert!(
        from_reader::<Value>(
            &mut nested_lists(nbt::DecodeOptions::DEFAULT_MAX_DEPTH + 1).as_slice(),
            Encoding::BigEndian
        )
        .is_err(),
        "one container past DecodeOptions::DEFAULT_MAX_DEPTH must be rejected"
    );
}

fn nested_huge_lists(levels: usize, tail: &[u8]) -> Vec<u8> {
    let mut buf = vec![9u8];
    be::str_payload(&mut buf, b"");
    for _ in 0..levels {
        buf.push(9);
        buf.extend_from_slice(&i32::MAX.to_be_bytes());
    }
    buf.extend_from_slice(tail);
    buf
}

#[test]
fn deeply_nested_huge_list_lengths_are_refused_without_panicking() {
    let bytes = nested_huge_lists(511, &[0, 0, 0, 0, 0]);
    assert_eq!(bytes.len(), 2563, "the attack document stays tiny");

    let err = from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian)
        .expect_err("511 nested lists each promising i32::MAX elements must be refused");
    assert!(
        matches!(
            err.kind(),
            nbt::ErrorKind::UnexpectedEof
                | nbt::ErrorKind::MaxDepthExceeded { .. }
                | nbt::ErrorKind::MaxMemoryExceeded { .. }
                | nbt::ErrorKind::MaxBytesExceeded { .. }
        ),
        "expected a limit error or UnexpectedEof, got {err}"
    );
}

#[test]
fn deeply_nested_huge_list_of_compounds_is_refused_without_panicking() {
    let mut bytes = nested_huge_lists(510, &[]);
    bytes.push(10);
    bytes.extend_from_slice(&i32::MAX.to_be_bytes());

    let err = from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian)
        .expect_err("a nested list-of-compound chain promising i32::MAX elements must be refused");
    assert!(
        matches!(
            err.kind(),
            nbt::ErrorKind::UnexpectedEof
                | nbt::ErrorKind::MaxDepthExceeded { .. }
                | nbt::ErrorKind::MaxMemoryExceeded { .. }
                | nbt::ErrorKind::MaxBytesExceeded { .. }
        ),
        "expected a limit error or UnexpectedEof, got {err}"
    );
}

#[test]
fn deep_nesting_is_rejected_on_encode() {
    let mut v = Value::Int(1);
    for _ in 0..2000 {
        v = Value::List(nbt::List::try_from(vec![v]).expect("a singleton"));
    }
    let err =
        to_vec(&v, Encoding::LittleEndian).expect_err("encoding a 2000-deep list must be refused");
    assert!(
        matches!(err.kind(), nbt::ErrorKind::MaxDepthExceeded { .. }),
        "expected MaxDepthExceeded, got {err}"
    );
}

#[cfg(feature = "facet")]
#[test]
fn deep_nesting_is_rejected_for_derived_structs() {
    #[derive(facet::Facet, Debug)]
    struct Nest {
        #[facet(rename = "a")]
        a: Vec<Nest>,
    }

    let mut bytes = hex("0a0000");
    for _ in 0..600 {
        bytes.extend(hex("09010061" /* List "a" */));
        bytes.extend(hex("0a" /* elem type Compound */));
        bytes.extend(hex("01000000" /* one element */));
    }
    bytes.extend(hex("09010061000000000000"));
    bytes.extend(std::iter::repeat_n(0x00u8, 600));

    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let err =
                nbt::facet::from_reader::<Nest>(&mut bytes.as_slice(), Encoding::LittleEndian)
                    .expect_err(
                        "a deeply nested derived struct must error, not overflow the stack",
                    );
            assert!(
                matches!(err.kind(), nbt::ErrorKind::MaxDepthExceeded { .. }),
                "expected MaxDepthExceeded, got {err}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn decode_errors_carry_an_offset() {
    let mut deep = hex("0a0000");
    for _ in 0..2000 {
        deep.extend(hex("0a010061"));
    }
    let truncated = hex("0a0000 0301 61 0000");
    let bad_tag = hex("0a0000 63 0161");
    let overlong_varint = hex(concat!("0a00", "0301", "61", "ffffffffff7f", "00"));

    let cases: [(&str, &[u8], Encoding); 4] = [
        ("depth", &deep, Encoding::LittleEndian),
        ("truncated", &truncated, Encoding::LittleEndian),
        ("invalid tag", &bad_tag, Encoding::LittleEndian),
        ("varint", &overlong_varint, Encoding::NetworkLittleEndian),
    ];
    for (label, bytes, encoding) in cases {
        let err = from_reader::<Value>(&mut &*bytes, encoding).expect_err(label);
        let offset = err
            .offset()
            .unwrap_or_else(|| panic!("{label}: no offset in {err}"));
        assert!(
            offset <= bytes.len() as u64,
            "{label}: offset {offset} past the input"
        );
    }
}

#[test]
fn varints_with_overflowing_final_bytes_are_invalid() {
    for h in [
        concat!("0a00", "0301", "61", "ffffffff1f", "00"),
        concat!("0a00", "0401", "61", "ffffffffffffffffff02", "00"),
    ] {
        let bytes = hex(h);
        let err = nbt::from_slice::<Value>(&bytes, Encoding::NetworkLittleEndian).unwrap_err();
        assert!(
            matches!(err.kind(), nbt::ErrorKind::InvalidVarint { .. }),
            "{h}: {err}"
        );
    }
}

#[test]
fn negative_lengths_are_reported_as_such() {
    let cases = [
        (
            Encoding::BigEndian,
            concat!("0a0000", "070001", "61", "ffffffff", "00"),
        ),
        (
            Encoding::LittleEndian,
            concat!("0a0000", "070100", "61", "ffffffff", "00"),
        ),
        (
            Encoding::NetworkLittleEndian,
            concat!("0a00", "0701", "61", "01", "00"),
        ),
        (
            Encoding::BigEndian,
            concat!("0a0000", "090001", "61", "03", "ffffff00", "00"),
        ),
    ];
    for (encoding, h) in cases {
        let err = nbt::from_slice::<Value>(&hex(h), encoding).unwrap_err();
        assert!(
            matches!(err.kind(), nbt::ErrorKind::NegativeLength { .. }),
            "{encoding:?} {h}: {err}"
        );
    }
}

#[test]
fn reader_errors_keep_their_kind() {
    struct Reset;
    impl std::io::Read for Reset {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::ConnectionReset.into())
        }
    }
    let err = from_reader::<Value>(&mut Reset, Encoding::BigEndian).unwrap_err();
    match err.kind() {
        nbt::ErrorKind::Io(e) => assert_eq!(e.kind(), std::io::ErrorKind::ConnectionReset),
        other => panic!("{other:?}"),
    }
}
