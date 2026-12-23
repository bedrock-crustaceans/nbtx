use crate::support::hex;
use bstr::BString;
use nbt::{Compound, DecodeOptions, Encoding, Error, ErrorKind, Tag, Value, from_reader, to_vec};

const MAX_STRING_LEN: usize = u16::MAX as usize;

fn comp(entries: &[(&str, Value)]) -> Value {
    Value::Compound(
        entries
            .iter()
            .map(|(k, v)| (BString::from(*k), v.clone()))
            .collect::<Compound>(),
    )
}

#[test]
fn invalid_tag_carries_the_offending_tag_byte() {
    let bytes = hex(concat!("0a0000", "0d", "000178", "00"));
    let err = from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian)
        .expect_err("tag 13 must be rejected");
    match err.kind() {
        ErrorKind::InvalidTag { found, .. } => assert_eq!(*found, 0x0d),
        other => panic!("expected InvalidTag, got {other:?}"),
    }
    assert_eq!(err.offset(), Some(3), "the offset points at the bad byte");
}

#[test]
fn invalid_tag_applies_to_the_root_tag_too() {
    let err = from_reader::<Value>(&mut [0xffu8, 0, 0].as_slice(), Encoding::BigEndian)
        .expect_err("must reject");
    assert!(
        matches!(err.kind(), ErrorKind::InvalidTag { found: 0xff, .. }),
        "{err:?}"
    );
    assert_eq!(err.offset(), Some(0));
}

#[test]
fn unexpected_end_for_a_tag_end_root() {
    let err = from_reader::<Value>(&mut [0u8, 0, 0].as_slice(), Encoding::BigEndian)
        .expect_err("must reject");
    assert!(matches!(err.kind(), ErrorKind::UnexpectedEndTag), "{err:?}");
}

#[test]
fn unexpected_end_for_a_non_empty_list_of_tag_end() {
    let bytes = hex(concat!("0a0000", "09", "00016c", "00", "00000002", "00"));
    let err =
        from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian).expect_err("must reject");
    assert!(matches!(err.kind(), ErrorKind::UnexpectedEndTag), "{err:?}");
}

#[cfg(feature = "facet")]
#[test]
fn unknown_field_names_the_key_and_the_container() {
    #[derive(facet::Facet, Debug)]
    #[facet(deny_unknown_fields)]
    struct Player {
        health: i32,
    }
    let doc = comp(&[("health", Value::Int(20)), ("mana", Value::Int(5))]);
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let err = nbt::facet::from_reader::<Player>(&mut bytes.as_slice(), Encoding::BigEndian)
        .expect_err("must reject `mana`");
    match err.kind() {
        ErrorKind::UnknownField {
            field, container, ..
        } => {
            assert_eq!(field, "mana");
            assert_eq!(*container, Some("Player"));
        }
        other => panic!("expected UnknownField, got {other:?}"),
    }
    let msg = err.to_string();
    assert!(msg.contains("mana") && msg.contains("Player"), "{msg}");
    assert!(err.offset().is_some());
}

#[test]
fn string_too_long_reports_the_length_and_the_limit() {
    let doc = comp(&[(
        "s",
        Value::String(BString::from(vec![b'a'; MAX_STRING_LEN + 1])),
    )]);
    let err = to_vec(&doc, Encoding::BigEndian).expect_err("must reject");
    match err.kind() {
        ErrorKind::StringTooLong { len, max, .. } => {
            assert_eq!(*len, MAX_STRING_LEN + 1);
            assert_eq!(*max, MAX_STRING_LEN);
        }
        other => panic!("expected StringTooLong, got {other:?}"),
    }
}

#[test]
fn a_varint_string_length_is_bounded_by_the_input_not_by_u16() {
    let bytes = hex(concat!("0a00", "0801", "61", "808004"));
    let err = from_reader::<Value>(&mut bytes.as_slice(), Encoding::NetworkLittleEndian)
        .expect_err("must reject");
    assert!(matches!(err.kind(), ErrorKind::UnexpectedEof), "{err:?}");
    assert!(err.offset().is_some());
}

#[test]
fn invalid_varint_reports_the_width_it_was_bounded_to() {
    let int = hex(concat!("0a00", "0301", "61", "ffffffffff7f", "00"));
    let err = from_reader::<Value>(&mut int.as_slice(), Encoding::NetworkLittleEndian)
        .expect_err("must reject");
    match err.kind() {
        ErrorKind::InvalidVarint { max_len, .. } => {
            assert_eq!(*max_len, 5, "a varint32 is capped at 5 bytes")
        }
        other => panic!("expected InvalidVarint, got {other:?}"),
    }

    let long = hex(concat!(
        "0a00",
        "0401",
        "61",
        "ffffffffffffffffffff7f",
        "00"
    ));
    let err = from_reader::<Value>(&mut long.as_slice(), Encoding::NetworkLittleEndian)
        .expect_err("must reject");
    match err.kind() {
        ErrorKind::InvalidVarint { max_len, .. } => {
            assert_eq!(*max_len, 10, "a varint64 is capped at 10 bytes")
        }
        other => panic!("expected InvalidVarint, got {other:?}"),
    }
}

#[test]
fn max_depth_exceeded_reports_the_limit_it_hit() {
    let mut bytes = hex("0a0000");
    for _ in 0..DecodeOptions::DEFAULT_MAX_DEPTH + 5 {
        bytes.extend(hex("0a010061"));
    }
    bytes.extend(std::iter::repeat_n(
        0x00u8,
        DecodeOptions::DEFAULT_MAX_DEPTH + 6,
    ));
    let err = from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian)
        .expect_err("must reject");
    match err.kind() {
        ErrorKind::MaxDepthExceeded { max, .. } => {
            assert_eq!(*max, DecodeOptions::DEFAULT_MAX_DEPTH)
        }
        other => panic!("expected MaxDepthExceeded, got {other:?}"),
    }
}

#[test]
fn unexpected_eof_for_a_stream_that_stops_mid_value() {
    let bytes = hex(concat!("0a0000", "03", "000161", "0000"));
    let err =
        from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian).expect_err("must reject");
    assert!(matches!(err.kind(), ErrorKind::UnexpectedEof), "{err:?}");
}

#[test]
fn unexpected_eof_for_an_array_longer_than_its_data() {
    let mut bytes = hex(concat!("0a0000", "07", "000161"));
    bytes.extend_from_slice(&0x0010_0000i32.to_be_bytes());
    bytes.extend_from_slice(&[1, 2, 3]);
    let err =
        from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian).expect_err("must reject");
    assert!(matches!(err.kind(), ErrorKind::UnexpectedEof), "{err:?}");
}

#[cfg(feature = "facet")]
#[test]
fn unexpected_type_reports_both_the_expected_and_the_found_tag() {
    #[derive(facet::Facet, Debug)]
    struct S {
        a: i32,
    }
    let doc = comp(&[("a", Value::Long(1))]);
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let err = nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::BigEndian)
        .expect_err("must reject");
    match err.kind() {
        ErrorKind::UnexpectedType {
            expected, found, ..
        } => {
            assert_eq!(*expected, Tag::Int);
            assert_eq!(*found, Tag::Long);
        }
        other => panic!("expected UnexpectedType, got {other:?}"),
    }
}

#[cfg(feature = "facet")]
#[test]
fn unexpected_type_at_the_root_names_the_container_tag() {
    #[derive(facet::Facet, Debug)]
    struct S {
        a: i32,
    }
    let scalar = to_vec(&Value::Int(1), Encoding::BigEndian).unwrap();
    let err = nbt::facet::from_reader::<S>(&mut scalar.as_slice(), Encoding::BigEndian)
        .expect_err("must reject");
    match err.kind() {
        ErrorKind::UnexpectedType {
            expected, found, ..
        } => {
            assert_eq!(*expected, Tag::Compound);
            assert_eq!(*found, Tag::Int);
        }
        other => panic!("expected UnexpectedType, got {other:?}"),
    }

    let compound = to_vec(&comp(&[("a", Value::Int(1))]), Encoding::BigEndian).unwrap();
    let err = nbt::facet::from_reader::<i32>(&mut compound.as_slice(), Encoding::BigEndian)
        .expect_err("must reject");
    match err.kind() {
        ErrorKind::UnexpectedType {
            expected, found, ..
        } => {
            assert_eq!(*expected, Tag::Int);
            assert_eq!(*found, Tag::Compound);
        }
        other => panic!("expected UnexpectedType, got {other:?}"),
    }
}

#[test]
fn heterogeneous_list_names_the_expected_and_offending_tags() {
    let mixed = vec![Value::Byte(1), Value::Byte(2), Value::Int(3)];
    let err = nbt::List::try_from(mixed).expect_err("must reject");
    match err.kind() {
        ErrorKind::HeterogeneousList {
            expected, found, ..
        } => {
            assert_eq!(*expected, Tag::Byte);
            assert_eq!(*found, Tag::Int);
        }
        other => panic!("expected HeterogeneousList, got {other:?}"),
    }
}

#[cfg(feature = "facet")]
#[test]
fn unsupported_describes_the_operation_it_refused() {
    #[derive(facet::Facet, Debug)]
    #[facet(nbt::variant_as(str))]
    #[repr(u8)]
    #[allow(dead_code)]
    enum WithData {
        A(i32),
        B,
    }
    let err = nbt::facet::to_vec(&WithData::A(1), Encoding::BigEndian)
        .expect_err("an enum with data must be refused");
    assert!(
        matches!(err.kind(), ErrorKind::Unsupported { .. }),
        "{err:?}"
    );

    let map: std::collections::BTreeMap<i32, i32> = [(1, 2)].into_iter().collect();
    let err = nbt::facet::to_vec(&map, Encoding::BigEndian)
        .expect_err("a non-string map key must be refused");
    assert!(
        matches!(err.kind(), ErrorKind::Unsupported { .. }),
        "{err:?}"
    );
}

#[cfg(feature = "facet")]
#[test]
fn unsupported_for_a_scalar_with_no_nbt_tag() {
    #[derive(facet::Facet, Debug)]
    struct S {
        a: char,
    }
    let err =
        nbt::facet::to_vec(&S { a: 'x' }, Encoding::BigEndian).expect_err("char has no NBT tag");
    assert!(
        matches!(err.kind(), ErrorKind::Unsupported { .. }),
        "{err:?}"
    );
}

#[cfg(feature = "facet")]
#[test]
fn invalid_utf8_for_a_string_field_with_raw_bytes() {
    #[derive(facet::Facet, Debug)]
    struct S {
        a: String,
    }
    let doc = comp(&[("a", Value::String(BString::from(vec![0xffu8, 0xfe])))]);
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let err = nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::BigEndian)
        .expect_err("must reject");
    assert!(matches!(err.kind(), ErrorKind::InvalidUtf8(_)), "{err:?}");
    assert!(std::error::Error::source(&err).is_some());
}

#[cfg(feature = "facet")]
#[test]
fn a_missing_field_is_reported_by_name() {
    #[derive(facet::Facet, Debug)]
    struct T {
        a: i32,
        b: i32,
    }
    let partial = to_vec(&comp(&[("a", Value::Int(1))]), Encoding::BigEndian).unwrap();
    let err = nbt::facet::from_reader::<T>(&mut partial.as_slice(), Encoding::BigEndian)
        .expect_err("must reject");
    match err.kind() {
        ErrorKind::MissingField {
            field, container, ..
        } => {
            assert_eq!((*field, *container), ("b", Some("T")));
        }
        other => panic!("expected MissingField, got {other:?}"),
    }
    assert_eq!(err.to_string(), "missing field `b` in `T` at offset 12");
}

#[cfg(feature = "facet")]
#[test]
fn the_utf8_failure_has_a_bstring_escape_hatch() {
    #[derive(facet::Facet, Debug)]
    struct S {
        a: BString,
    }
    let raw = BString::from(vec![0xffu8, 0xfe]);
    let doc = comp(&[("a", Value::String(raw.clone()))]);
    let bytes = to_vec(&doc, Encoding::LittleEndian).unwrap();
    let s: S = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::LittleEndian)
        .expect("a BString field takes raw bytes");
    assert_eq!(s.a, raw);
}

#[test]
fn trailing_data_after_the_document() {
    let mut bytes = to_vec(&Value::Int(1), Encoding::BigEndian).unwrap();
    bytes.push(0);
    let err = nbt::from_slice::<Value>(&bytes, Encoding::BigEndian).expect_err("must reject");
    assert!(matches!(err.kind(), ErrorKind::TrailingData), "{err:?}");
    assert_eq!(err.offset(), Some(bytes.len() as u64 - 1));
}

#[test]
fn decode_budgets_report_their_limits() {
    let bytes = to_vec(
        &comp(&[("a", Value::Int(1)), ("b", Value::Int(2))]),
        Encoding::BigEndian,
    )
    .unwrap();

    let options = DecodeOptions::new().with_max_bytes(4);
    let err = nbt::from_slice_with::<Value>(&bytes, Encoding::BigEndian, &options)
        .expect_err("must reject");
    assert!(
        matches!(err.kind(), ErrorKind::MaxBytesExceeded { max: 4, .. }),
        "{err:?}"
    );

    let options = DecodeOptions::new().with_max_memory(1);
    let err = nbt::from_slice_with::<Value>(&bytes, Encoding::BigEndian, &options)
        .expect_err("must reject");
    assert!(
        matches!(err.kind(), ErrorKind::MaxMemoryExceeded { max: 1, .. }),
        "{err:?}"
    );
}

#[test]
fn io_errors_chain_through_source() {
    struct Failing;
    impl std::io::Write for Failing {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("disk full"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let err = nbt::to_writer(Failing, &Value::Int(1), Encoding::BigEndian).expect_err("must fail");
    assert!(matches!(err.kind(), ErrorKind::Io(_)), "{err:?}");
    assert!(std::error::Error::source(&err).is_some());
}

#[cfg(feature = "snbt")]
#[test]
fn unexpected_char_reports_what_it_found_and_wanted() {
    let err = nbt::snbt::from_str::<Value>("{a 1}").expect_err("a missing colon must be rejected");
    match err.kind() {
        ErrorKind::UnexpectedChar {
            found, expected, ..
        } => {
            assert_eq!(*found, '1');
            assert_eq!(*expected, "`:`");
        }
        other => panic!("expected UnexpectedChar, got {other:?}"),
    }
    assert_eq!(err.offset(), Some(3));

    let err =
        nbt::snbt::from_str::<Value>("{a:1 2}").expect_err("a missing separator must be rejected");
    match err.kind() {
        ErrorKind::UnexpectedChar { expected, .. } => assert_eq!(*expected, "`,` or `}`"),
        other => panic!("expected UnexpectedChar, got {other:?}"),
    }
}

#[cfg(feature = "snbt")]
#[test]
fn invalid_number_names_the_literal_and_reason() {
    for (input, literal, reason) in [
        ("{a:128b}", "128b", "out of range for Byte"),
        ("{a:1.5b}", "1.5b", "integer suffix on a fractional number"),
        ("{a:1.2.3f}", "1.2.3f", "unknown suffix"),
    ] {
        let err = nbt::snbt::from_str::<Value>(input).expect_err("must reject");
        match err.kind() {
            ErrorKind::InvalidNumber {
                literal: l,
                reason: r,
                ..
            } => assert_eq!((l.as_str(), *r), (literal, reason)),
            other => panic!("expected InvalidNumber, got {other:?}"),
        }
        assert_eq!(err.offset(), Some(3));
    }
}

#[cfg(feature = "snbt")]
#[test]
fn invalid_escape_carries_the_sequence() {
    let err = nbt::snbt::from_str::<Value>(r#"{a:"x\q"}"#).expect_err("must reject");
    match err.kind() {
        ErrorKind::InvalidEscape { escape, .. } => assert_eq!(escape, r"\q"),
        other => panic!("expected InvalidEscape, got {other:?}"),
    }
    assert_eq!(err.offset(), Some(5));
}

#[cfg(feature = "snbt")]
#[test]
fn unexpected_eof_for_truncated_snbt() {
    for input in ["{a:", "{", "\"unterminated", "[1,"] {
        let err = nbt::snbt::from_str::<Value>(input).expect_err("must reject");
        assert!(
            matches!(err.kind(), ErrorKind::UnexpectedEof),
            "{input:?}: {err:?}"
        );
    }
}

#[cfg(feature = "snbt")]
#[test]
fn trailing_data_after_snbt_value() {
    let err = nbt::snbt::from_str::<Value>("{a:1} x").expect_err("must reject");
    assert!(matches!(err.kind(), ErrorKind::TrailingData), "{err:?}");
    assert!(nbt::snbt::from_str::<Value>("{a:1}  \n").is_ok());
}

#[cfg(feature = "snbt")]
#[test]
fn max_depth_exceeded_is_the_same_kind_in_snbt() {
    let input = format!("{}1{}", "{a:".repeat(1000), "}".repeat(1000));
    let err = nbt::snbt::from_str::<Value>(&input).expect_err("must reject");
    match err.kind() {
        ErrorKind::MaxDepthExceeded { max, .. } => {
            assert_eq!(*max, DecodeOptions::DEFAULT_MAX_DEPTH)
        }
        other => panic!("expected MaxDepthExceeded, got {other:?}"),
    }
}

#[cfg(feature = "facet")]
#[test]
fn missing_variant_as_names_the_enum_and_the_attribute() {
    #[derive(facet::Facet, Debug)]
    #[repr(u8)]
    enum Undeclared {
        Survival,
    }
    let err = nbt::facet::to_value(&Undeclared::Survival)
        .expect_err("an undeclared enum must be refused");
    match err.kind() {
        ErrorKind::MissingVariantAs { container, .. } => assert_eq!(*container, "Undeclared"),
        other => panic!("expected MissingVariantAs, got {other:?}"),
    }
    let msg = err.to_string();
    assert!(msg.contains("variant_as"), "{msg}");
}

#[cfg(feature = "facet")]
#[test]
fn discriminant_out_of_range_reports_the_variant_and_the_width() {
    #[derive(facet::Facet, Debug)]
    #[facet(nbt::variant_as(i8))]
    #[repr(i16)]
    enum TooWide {
        Big = 1000,
    }
    let err = nbt::facet::to_value(&TooWide::Big)
        .expect_err("a discriminant that does not fit is refused");
    match err.kind() {
        ErrorKind::DiscriminantOutOfRange {
            container,
            variant,
            discriminant,
            mode,
            ..
        } => {
            assert_eq!(*container, "TooWide");
            assert_eq!(*variant, "Big");
            assert_eq!(*discriminant, 1000);
            assert_eq!(*mode, "i8");
        }
        other => panic!("expected DiscriminantOutOfRange, got {other:?}"),
    }
}

fn mixed_list(first: Value, second: Value) -> Error {
    nbt::List::try_from(vec![first, second]).unwrap_err()
}

#[test]
fn errors_display_and_implement_the_std_error_trait() {
    let errors: Vec<Error> = vec![
        ErrorKind::TrailingData.into(),
        mixed_list(Value::Byte(1), Value::Int(1)),
    ];
    for e in errors {
        assert!(!e.to_string().is_empty());
        assert!(!format!("{e:?}").is_empty());
        let dynamic: &dyn std::error::Error = &e;
        assert!(!dynamic.to_string().is_empty());
    }
}

#[test]
fn error_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<Error>();
}

#[test]
fn heterogeneous_list_message_names_both_tags() {
    let e = mixed_list(Value::ByteArray(vec![1]), Value::LongArray(vec![1]));
    assert!(
        matches!(e.kind(), ErrorKind::HeterogeneousList { .. }),
        "{e}"
    );
    let msg = e.to_string();
    assert!(msg.contains("byte array"), "{msg}");
    assert!(msg.contains("long array"), "{msg}");
}

#[test]
fn the_result_alias_composes_with_the_question_mark_operator() {
    fn roundtrip(v: &Value) -> nbt::Result<Value> {
        let bytes = to_vec(v, Encoding::BigEndian)?;
        from_reader(&mut bytes.as_slice(), Encoding::BigEndian)
    }
    assert_eq!(roundtrip(&Value::Int(1)).unwrap(), Value::Int(1));
    assert!(roundtrip(&Value::String(BString::from("x"))).is_ok());
    assert!(roundtrip(&Value::String(BString::from(vec![b'x'; 70_000]))).is_err());
}
