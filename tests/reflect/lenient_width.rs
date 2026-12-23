use facet::Facet;
use nbt::Encoding;
use nbt::facet::{from_value, to_value};
use nbt::{Compound, Error, ErrorKind, List, Value};

#[derive(Facet, Debug, PartialEq)]
struct ItemRotation {
    #[facet(nbt::lenient_width(i8))]
    rotation: f32,
}

#[derive(Facet, Debug, PartialEq)]
struct Count {
    #[facet(nbt::lenient_width(i8))]
    count: i32,
}

#[derive(Facet, Debug, PartialEq)]
struct Narrow {
    #[facet(nbt::lenient_width(i32))]
    level: i8,
}

#[derive(Facet, Debug, PartialEq)]
struct Wide {
    #[facet(nbt::lenient_width(i8, i16, i64, f32, f64))]
    value: f32,
}

#[derive(Facet, Debug, PartialEq)]
struct FromFloat {
    #[facet(nbt::lenient_width(f32, f64))]
    ticks: i32,
}

#[derive(Facet, Debug, PartialEq)]
struct Seqs {
    #[facet(nbt::lenient_width(i8))]
    ids: Vec<i32>,
    #[facet(nbt::lenient_width(i8))]
    fixed: [i32; 2],
    #[facet(nbt::lenient_width(i8))]
    maybe: Option<i32>,
}

#[derive(Facet, Debug, PartialEq)]
struct Narrows {
    #[facet(nbt::lenient_width(i32))]
    levels: Vec<i8>,
}

#[derive(Facet, Debug, PartialEq)]
struct Inner {
    a: i32,
}

#[derive(Facet, Debug, PartialEq)]
struct BadCompound {
    #[facet(nbt::lenient_width(i8))]
    inner: Inner,
}

#[derive(Facet, Debug, PartialEq)]
struct BadVecOfStruct {
    #[facet(nbt::lenient_width(i8))]
    inners: Vec<Inner>,
}

#[derive(Facet, Debug, PartialEq)]
struct BadBool {
    #[facet(nbt::lenient_width(i8))]
    flag: bool,
}

#[derive(Facet, Debug, PartialEq)]
struct BadString {
    #[facet(nbt::lenient_width(i8))]
    name: String,
}

#[derive(Facet, Debug, PartialEq)]
#[facet(nbt::variant_as(i32), nbt::lenient_width(i8))]
#[repr(u8)]
enum Difficulty {
    Peaceful = 0,
    Hard = 3,
}

#[derive(Facet, Debug, PartialEq)]
#[facet(nbt::variant_as(i8), nbt::lenient_width(i32))]
#[repr(u8)]
enum Slot {
    First = 1,
    Second = 2,
}

#[derive(Facet, Debug, PartialEq)]
#[facet(nbt::variant_as(str), nbt::lenient_width(i8))]
#[repr(u8)]
enum BadStrEnum {
    Only,
}

#[derive(Facet, Debug, PartialEq)]
struct Level {
    difficulty: Difficulty,
}

#[derive(Facet, Debug, PartialEq)]
struct WideF64 {
    #[facet(nbt::lenient_width(i8, i16, i32, i64))]
    value: f64,
}

#[derive(Facet, Debug, PartialEq)]
struct FromI32 {
    #[facet(nbt::lenient_width(i32))]
    value: f32,
}

#[derive(Facet, Debug, PartialEq)]
struct BadValue {
    #[facet(nbt::lenient_width(i8))]
    v: Value,
}

#[derive(Facet, Debug, PartialEq)]
struct BadOptionStruct {
    #[facet(nbt::lenient_width(i8))]
    inner: Option<Inner>,
}

#[derive(Facet, Debug, PartialEq)]
struct BadU8 {
    #[facet(nbt::lenient_width(i16))]
    v: u8,
}

#[derive(Facet, Debug, PartialEq)]
struct BadByteArray {
    #[facet(nbt::lenient_width(i32))]
    data: Vec<u8>,
}

#[derive(Facet, Debug, PartialEq)]
struct MultiLenient {
    #[facet(nbt::lenient_width(i8))]
    a: i32,
    #[facet(nbt::lenient_width(f64))]
    b: f32,
}

#[derive(Facet, Debug, PartialEq)]
struct NestedOpt {
    #[facet(nbt::lenient_width(i8))]
    values: Vec<Option<f32>>,
}

#[derive(Facet, Debug, PartialEq)]
#[facet(nbt::variant_as(u8), nbt::lenient_width(i16, i32))]
#[repr(u8)]
enum U8Mode {
    Zero = 0,
    TwoHundred = 200,
}

#[derive(Facet, Debug, PartialEq)]
struct SnbtOnlyF32 {
    #[facet(nbt::lenient_width(f32))]
    ticks: i32,
}

#[derive(Facet, Debug, PartialEq)]
struct SnbtOnlyF64 {
    #[facet(nbt::lenient_width(f64))]
    ticks: i32,
}

fn comp(entries: &[(&str, Value)]) -> Value {
    Value::Compound(
        entries
            .iter()
            .map(|(k, v)| (bstr::BString::from(*k), v.clone()))
            .collect::<Compound>(),
    )
}

#[track_caller]
fn decode<T: Facet<'static> + PartialEq + std::fmt::Debug>(doc: &Value) -> Result<T, Error> {
    let from_tree = from_value::<T>(doc.clone());

    {
        let bytes = nbt::to_vec(doc, Encoding::BigEndian).expect("the fixture itself must encode");
        let from_bytes = nbt::facet::from_reader::<T>(&mut bytes.as_slice(), Encoding::BigEndian);
        match (&from_tree, &from_bytes) {
            (Ok(a), Ok(b)) => assert_eq!(a, b, "from_value and from_be_bytes disagreed"),
            (Err(a), Err(b)) => assert_eq!(
                variant_of(a),
                variant_of(b),
                "from_value and from_be_bytes failed differently: {a} / {b}"
            ),
            (a, b) => panic!("from_value and from_be_bytes disagreed: {a:?} / {b:?}"),
        }
    }

    from_tree
}

fn variant_of(err: &Error) -> &'static str {
    match err.kind() {
        ErrorKind::UnexpectedType { .. } => "UnexpectedType",
        ErrorKind::LenientWidthOutOfRange { .. } => "LenientWidthOutOfRange",
        ErrorKind::InvalidAttribute { .. } => "InvalidAttribute",
        _ => "other",
    }
}

#[track_caller]
fn out_of_range(err: &Error) -> (String, nbt::Tag, &'static str) {
    match err.kind() {
        ErrorKind::LenientWidthOutOfRange {
            value,
            from,
            target,
            ..
        } => (value.clone(), *from, *target),
        other => panic!("expected ErrorKind::LenientWidthOutOfRange, got {other:?}"),
    }
}

#[test]
fn a_byte_widens_into_a_declared_f32() {
    let doc = comp(&[("rotation", Value::Byte(2))]);
    assert_eq!(
        decode::<ItemRotation>(&doc).unwrap(),
        ItemRotation { rotation: 2.0 }
    );
}

#[test]
fn a_byte_widens_into_a_declared_i32() {
    let doc = comp(&[("count", Value::Byte(-3))]);
    assert_eq!(decode::<Count>(&doc).unwrap(), Count { count: -3 });
}

#[test]
fn the_declared_tag_still_decodes() {
    let doc = comp(&[("rotation", Value::Float(0.25))]);
    assert_eq!(
        decode::<ItemRotation>(&doc).unwrap(),
        ItemRotation { rotation: 0.25 }
    );
}

#[test]
fn an_unlisted_tag_is_still_an_unexpected_type() {
    let doc = comp(&[("count", Value::Short(3))]);
    let err = decode::<Count>(&doc).unwrap_err();
    let ErrorKind::UnexpectedType {
        expected, found, ..
    } = err.kind()
    else {
        panic!("expected ErrorKind::UnexpectedType, got {err:?}");
    };
    assert_eq!(*expected, nbt::Tag::Int);
    assert_eq!(*found, nbt::Tag::Short);
}

#[test]
fn every_integer_widens() {
    for v in [i8::MIN, -1, 0, 1, i8::MAX] {
        let doc = comp(&[("count", Value::Byte(v))]);
        assert_eq!(
            decode::<Count>(&doc).unwrap(),
            Count {
                count: i32::from(v)
            }
        );
    }
}

#[test]
fn narrowing_an_integer_is_range_checked() {
    let doc = comp(&[("level", Value::Int(100))]);
    assert_eq!(decode::<Narrow>(&doc).unwrap(), Narrow { level: 100 });

    let doc = comp(&[("level", Value::Int(300))]);
    let err = decode::<Narrow>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err), ("300".to_owned(), nbt::Tag::Int, "i8"));
}

#[test]
fn an_integer_reaches_a_float_only_when_exactly_representable() {
    let doc = comp(&[("value", Value::Long(1 << 24))]);
    assert_eq!(
        decode::<Wide>(&doc).unwrap(),
        Wide {
            value: 16_777_216.0
        }
    );

    let doc = comp(&[("value", Value::Long((1 << 24) + 1))]);
    let err = decode::<Wide>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "f32");

    let doc = comp(&[("value", Value::Long(1 << 62))]);
    assert_eq!(
        decode::<Wide>(&doc).unwrap(),
        Wide {
            value: 4_611_686_018_427_387_904.0
        }
    );
}

#[test]
fn a_float_reaches_an_integer_only_when_whole() {
    let doc = comp(&[("ticks", Value::Float(3.0))]);
    assert_eq!(decode::<FromFloat>(&doc).unwrap(), FromFloat { ticks: 3 });

    let doc = comp(&[("ticks", Value::Float(0.5))]);
    let err = decode::<FromFloat>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "i32");

    let doc = comp(&[("ticks", Value::Double(1e18))]);
    let err = decode::<FromFloat>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "i32");

    let doc = comp(&[("ticks", Value::Double(f64::INFINITY))]);
    let err = decode::<FromFloat>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "i32");
}

#[test]
fn narrowing_a_float_is_precision_checked() {
    let doc = comp(&[("value", Value::Double(0.5))]);
    assert_eq!(decode::<Wide>(&doc).unwrap(), Wide { value: 0.5 });

    let doc = comp(&[("value", Value::Double(0.1))]);
    let err = decode::<Wide>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "f32");
}

#[test]
fn one_declaration_widens_every_element() {
    let doc = comp(&[
        ("ids", Value::List(List::Byte(vec![1, -2]))),
        ("fixed", Value::ByteArray(vec![3, 4])),
        ("maybe", Value::Byte(5)),
    ]);
    assert_eq!(
        decode::<Seqs>(&doc).unwrap(),
        Seqs {
            ids: vec![1, -2],
            fixed: [3, 4],
            maybe: Some(5),
        }
    );
}

#[test]
fn a_missing_option_is_still_none() {
    let doc = comp(&[
        ("ids", Value::IntArray(vec![7])),
        ("fixed", Value::IntArray(vec![8, 9])),
    ]);
    assert_eq!(
        decode::<Seqs>(&doc).unwrap(),
        Seqs {
            ids: vec![7],
            fixed: [8, 9],
            maybe: None,
        }
    );
}

#[test]
fn an_unrepresentable_element_fails_the_sequence() {
    let doc = comp(&[("levels", Value::IntArray(vec![1, 300]))]);
    let err = decode::<Narrows>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).0, "300");
}

#[track_caller]
fn invalid_placement<T: Facet<'static> + PartialEq + std::fmt::Debug>(doc: &Value, field: &str) {
    let err = decode::<T>(doc).unwrap_err();
    let ErrorKind::InvalidAttribute {
        field: got,
        attribute,
        ..
    } = err.kind()
    else {
        panic!("expected ErrorKind::InvalidAttribute, got {err:?}");
    };
    assert_eq!(*attribute, "lenient_width");
    assert_eq!(*got, Some(field));
}

#[test]
fn a_struct_field_cannot_be_widened() {
    let doc = comp(&[("inner", comp(&[("a", Value::Int(1))]))]);
    invalid_placement::<BadCompound>(&doc, "inner");
}

#[test]
fn a_vec_of_structs_cannot_be_widened() {
    let inner = Compound::from_iter([(bstr::BString::from("a"), Value::Int(1))]);
    let doc = comp(&[("inners", Value::List(List::Compound(vec![inner])))]);
    invalid_placement::<BadVecOfStruct>(&doc, "inners");
}

#[test]
fn a_bool_cannot_be_widened() {
    let doc = comp(&[("flag", Value::Byte(1))]);
    invalid_placement::<BadBool>(&doc, "flag");
}

#[test]
fn a_string_cannot_be_widened() {
    let doc = comp(&[("name", Value::String("x".into()))]);
    invalid_placement::<BadString>(&doc, "name");
}

#[test]
fn an_enum_discriminant_widens() {
    let doc = comp(&[("difficulty", Value::Byte(3))]);
    assert_eq!(
        decode::<Level>(&doc).unwrap(),
        Level {
            difficulty: Difficulty::Hard
        }
    );

    let doc = comp(&[("difficulty", Value::Int(0))]);
    assert_eq!(
        decode::<Level>(&doc).unwrap(),
        Level {
            difficulty: Difficulty::Peaceful
        }
    );
}

#[test]
fn an_unlisted_tag_on_an_enum_is_an_unexpected_type() {
    let doc = comp(&[("difficulty", Value::Short(3))]);
    let err = decode::<Level>(&doc).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
        "got {err:?}"
    );
}

#[test]
fn a_widened_discriminant_is_range_checked() {
    assert_eq!(from_value::<Slot>(Value::Int(2)).unwrap(), Slot::Second);

    let err = from_value::<Slot>(Value::Int(300)).unwrap_err();
    assert_eq!(out_of_range(&err).2, "i8");
}

#[test]
fn a_widened_discriminant_must_still_name_a_variant() {
    let err = from_value::<Slot>(Value::Int(9)).unwrap_err();
    assert!(
        !matches!(err.kind(), ErrorKind::LenientWidthOutOfRange { .. }),
        "got {err:?}"
    );
}

#[test]
fn lenient_width_is_refused_on_a_str_mode_enum() {
    let err = from_value::<BadStrEnum>(Value::String("Only".into())).unwrap_err();
    let ErrorKind::InvalidAttribute {
        container, field, ..
    } = err.kind()
    else {
        panic!("expected ErrorKind::InvalidAttribute, got {err:?}");
    };
    assert_eq!(*container, "BadStrEnum");
    assert_eq!(*field, None);
}

#[test]
fn re_encoding_writes_the_fields_own_tag() {
    let doc = comp(&[("rotation", Value::Byte(2))]);
    let decoded = decode::<ItemRotation>(&doc).unwrap();

    let re_encoded = to_value(&decoded).unwrap();
    assert_eq!(re_encoded, comp(&[("rotation", Value::Float(2.0))]));
    assert_ne!(re_encoded, doc, "the narrower tag must not survive");
}

#[test]
fn re_encoded_bytes_match_the_natural_encoding() {
    let lenient = comp(&[("rotation", Value::Byte(2))]);
    let bytes = nbt::to_vec(&lenient, Encoding::BigEndian).unwrap();
    let decoded: ItemRotation =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();

    let natural = comp(&[("rotation", Value::Float(2.0))]);
    assert_eq!(
        nbt::facet::to_vec(&decoded, Encoding::BigEndian).unwrap(),
        nbt::to_vec(&natural, Encoding::BigEndian).unwrap()
    );
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_reports_an_out_of_range_literal_as_a_widening_failure() {
    let err = nbt::facet::snbt::from_str::<Narrow>("{level: 300}").unwrap_err();
    assert_eq!(out_of_range(&err).2, "i8");

    #[derive(Facet, Debug, PartialEq)]
    struct Strict {
        level: i8,
    }
    let err = nbt::facet::snbt::from_str::<Strict>("{level: 300}").unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
        "got {err:?}"
    );
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_widens_a_float_literal_into_an_integer_field() {
    assert_eq!(
        nbt::facet::snbt::from_str::<FromFloat>("{ticks: 3.0}").unwrap(),
        FromFloat { ticks: 3 }
    );
    assert_eq!(
        nbt::facet::snbt::from_str::<FromFloat>("{ticks: 3.0f}").unwrap(),
        FromFloat { ticks: 3 }
    );

    let err = nbt::facet::snbt::from_str::<FromFloat>("{ticks: 3.5}").unwrap_err();
    assert_eq!(out_of_range(&err).2, "i32");
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_refuses_a_misplaced_declaration() {
    let err = nbt::facet::snbt::from_str::<BadCompound>("{inner: {a: 1}}").unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::InvalidAttribute { .. }),
        "got {err:?}"
    );
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_range_checks_a_widened_enum_discriminant() {
    assert_eq!(
        nbt::facet::snbt::from_str::<Slot>("2").unwrap(),
        Slot::Second
    );

    let err = nbt::facet::snbt::from_str::<Slot>("300").unwrap_err();
    assert_eq!(out_of_range(&err).2, "i8");
}

#[test]
fn i32_reaches_f32_only_at_the_24_bit_boundary() {
    let doc = comp(&[("value", Value::Int(1 << 24))]);
    assert_eq!(
        decode::<FromI32>(&doc).unwrap(),
        FromI32 {
            value: 16_777_216.0
        }
    );

    let doc = comp(&[("value", Value::Int((1 << 24) + 1))]);
    let err = decode::<FromI32>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "f32");

    let doc = comp(&[("value", Value::Int(-(1 << 24)))]);
    assert_eq!(
        decode::<FromI32>(&doc).unwrap(),
        FromI32 {
            value: -16_777_216.0
        }
    );

    let doc = comp(&[("value", Value::Int(-((1 << 24) + 1)))]);
    let err = decode::<FromI32>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "f32");
}

#[test]
fn i64_reaches_f32_at_the_negative_24_bit_boundary() {
    let doc = comp(&[("value", Value::Long(-(1 << 24)))]);
    assert_eq!(
        decode::<Wide>(&doc).unwrap(),
        Wide {
            value: -16_777_216.0
        }
    );

    let doc = comp(&[("value", Value::Long(-((1 << 24) + 1)))]);
    let err = decode::<Wide>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "f32");
}

#[test]
fn i32_always_reaches_f64_exactly() {
    for v in [i32::MAX, i32::MIN, (1 << 24) + 1, -((1 << 24) + 1)] {
        let doc = comp(&[("value", Value::Int(v))]);
        assert_eq!(
            decode::<WideF64>(&doc).unwrap(),
            WideF64 {
                value: f64::from(v)
            }
        );
    }
}

#[test]
fn i64_reaches_f64_only_at_the_53_bit_boundary() {
    let doc = comp(&[("value", Value::Long(1i64 << 53))]);
    assert_eq!(
        decode::<WideF64>(&doc).unwrap(),
        WideF64 {
            value: 9_007_199_254_740_992.0
        }
    );

    let doc = comp(&[("value", Value::Long((1i64 << 53) + 1))]);
    let err = decode::<WideF64>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "f64");

    let doc = comp(&[("value", Value::Long(-(1i64 << 53)))]);
    assert_eq!(
        decode::<WideF64>(&doc).unwrap(),
        WideF64 {
            value: -9_007_199_254_740_992.0
        }
    );

    let doc = comp(&[("value", Value::Long(-((1i64 << 53) + 1)))]);
    let err = decode::<WideF64>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "f64");

    let doc = comp(&[("value", Value::Long(1i64 << 62))]);
    assert_eq!(
        decode::<WideF64>(&doc).unwrap(),
        WideF64 {
            value: 4_611_686_018_427_387_904.0
        }
    );
}

#[test]
fn f64_overflowing_f32_magnitude_is_refused() {
    let doc = comp(&[("value", Value::Double(1e300))]);
    let err = decode::<Wide>(&doc).unwrap_err();
    assert_eq!(out_of_range(&err).2, "f32");
}

#[test]
fn f64_nan_survives_narrowing_to_f32() {
    let doc = comp(&[("value", Value::Double(f64::NAN))]);
    let out = from_value::<Wide>(doc.clone()).unwrap();
    assert!(out.value.is_nan());

    {
        let bytes = nbt::to_vec(&doc, Encoding::BigEndian).unwrap();
        let out: Wide =
            nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
        assert!(out.value.is_nan());
    }
}

#[test]
fn non_finite_floats_never_reach_an_integer() {
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let doc = comp(&[("ticks", Value::Double(v))]);
        let err = decode::<FromFloat>(&doc).unwrap_err();
        assert_eq!(out_of_range(&err).2, "i32");
    }
}

#[test]
fn a_widened_unsigned_discriminant_is_read_by_numeric_value() {
    assert_eq!(
        from_value::<U8Mode>(Value::Short(200)).unwrap(),
        U8Mode::TwoHundred
    );
    assert_eq!(
        from_value::<U8Mode>(Value::Int(200)).unwrap(),
        U8Mode::TwoHundred
    );
    let err = from_value::<U8Mode>(Value::Short(-56)).unwrap_err();
    assert_eq!(out_of_range(&err).2, "u8");
    let err = from_value::<U8Mode>(Value::Int(-56)).unwrap_err();
    assert_eq!(out_of_range(&err).2, "u8");
}

#[test]
fn a_value_field_cannot_be_widened() {
    let doc = comp(&[("v", Value::Byte(1))]);
    invalid_placement::<BadValue>(&doc, "v");
}

#[test]
fn an_option_of_struct_cannot_be_widened() {
    let doc = comp(&[("inner", comp(&[("a", Value::Int(1))]))]);
    invalid_placement::<BadOptionStruct>(&doc, "inner");
}

#[test]
fn a_bare_u8_cannot_be_widened() {
    let doc = comp(&[("v", Value::Byte(1))]);
    invalid_placement::<BadU8>(&doc, "v");
}

#[test]
fn a_byte_array_field_cannot_be_widened() {
    let doc = comp(&[("data", Value::ByteArray(vec![1, 2, 3]))]);
    invalid_placement::<BadByteArray>(&doc, "data");
}

#[test]
fn multiple_lenient_fields_do_not_interfere() {
    let doc = comp(&[("a", Value::Byte(5)), ("b", Value::Double(2.5))]);
    assert_eq!(
        decode::<MultiLenient>(&doc).unwrap(),
        MultiLenient { a: 5, b: 2.5 }
    );

    let doc = comp(&[("a", Value::Double(5.0)), ("b", Value::Double(2.5))]);
    let err = decode::<MultiLenient>(&doc).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
        "got {err:?}"
    );
}

#[test]
fn one_declaration_widens_through_a_vec_of_options() {
    let doc = comp(&[("values", Value::List(List::Byte(vec![1, -2])))]);
    assert_eq!(
        decode::<NestedOpt>(&doc).unwrap(),
        NestedOpt {
            values: vec![Some(1.0), Some(-2.0)]
        }
    );
}

#[test]
fn listing_the_fields_own_type_is_harmless() {
    #[derive(Facet, Debug, PartialEq)]
    struct Redundant {
        #[facet(nbt::lenient_width(f32, i8))]
        value: f32,
    }
    let doc = comp(&[("value", Value::Float(1.5))]);
    assert_eq!(decode::<Redundant>(&doc).unwrap(), Redundant { value: 1.5 });
}

#[test]
fn re_encoded_enum_discriminant_uses_its_declared_mode() {
    let lenient = comp(&[("difficulty", Value::Byte(3))]);
    let bytes = nbt::to_vec(&lenient, Encoding::BigEndian).unwrap();
    let decoded: Level =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();

    let natural = comp(&[("difficulty", Value::Int(3))]);
    assert_eq!(
        nbt::facet::to_vec(&decoded, Encoding::BigEndian).unwrap(),
        nbt::to_vec(&natural, Encoding::BigEndian).unwrap()
    );
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_lenient_width_f32_alone_does_not_accept_a_bare_decimal_literal() {
    let err = nbt::facet::snbt::from_str::<SnbtOnlyF32>("{ticks: 3.0}").unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
        "got {err:?}"
    );

    assert_eq!(
        nbt::facet::snbt::from_str::<SnbtOnlyF32>("{ticks: 3.0f}").unwrap(),
        SnbtOnlyF32 { ticks: 3 }
    );
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_lenient_width_f64_alone_does_not_accept_an_f32_suffixed_literal() {
    assert_eq!(
        nbt::facet::snbt::from_str::<SnbtOnlyF64>("{ticks: 3.0}").unwrap(),
        SnbtOnlyF64 { ticks: 3 }
    );

    let err = nbt::facet::snbt::from_str::<SnbtOnlyF64>("{ticks: 3.0f}").unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
        "got {err:?}"
    );
}

#[test]
fn lenient_width_works_on_and_inside_newtypes() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(transparent)]
    struct Inside(#[facet(nbt::lenient_width(i8))] f32);

    #[derive(Facet, Debug, PartialEq)]
    #[facet(transparent)]
    struct Plain(f32);

    #[derive(Facet, Debug, PartialEq)]
    struct Newtypes {
        inside: Inside,
        #[facet(nbt::lenient_width(i16))]
        both: Inside,
        #[facet(nbt::lenient_width(i8))]
        on: Plain,
        inside_list: Vec<Inside>,
        #[facet(nbt::lenient_width(i8))]
        on_list: Vec<Plain>,
    }

    let doc = |both: Value| -> Value {
        nbt::compound! {
            "inside" => 1i8, "both" => both, "on" => 3i8,
            "inside_list" => List::from(vec![4i8]), "on_list" => List::from(vec![5i8]),
        }
        .into()
    };
    let expected = Newtypes {
        inside: Inside(1.0),
        both: Inside(2.0),
        on: Plain(3.0),
        inside_list: vec![Inside(4.0)],
        on_list: vec![Plain(5.0)],
    };
    for doc in [doc(2i8.into()), doc(2i16.into())] {
        let bytes = nbt::to_vec(&doc, Encoding::LittleEndian).unwrap();
        let back = nbt::facet::from_slice::<Newtypes>(&bytes, Encoding::LittleEndian);
        assert_eq!(back.unwrap(), expected);
        assert_eq!(from_value::<Newtypes>(doc).unwrap(), expected);
    }
    let err = from_value::<Newtypes>(doc(2i64.into())).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::UnexpectedType { .. }));
}
