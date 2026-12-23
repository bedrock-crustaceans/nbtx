use std::collections::BTreeMap;

use facet::Facet;
use nbt::facet::{from_value, to_value};
use nbt::{Compound, Encoding, ErrorKind, Value, compound};

const ENCODINGS: [Encoding; 3] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
];

fn check<T>(value: &T, expected: &Value)
where
    T: for<'a> Facet<'a> + std::fmt::Debug + PartialEq,
{
    assert_eq!(&to_value(value).unwrap(), expected, "to_value");
    assert_eq!(&from_value::<T>(expected.clone()).unwrap(), value);
    for encoding in ENCODINGS {
        let bytes = nbt::facet::to_vec(value, encoding).unwrap();
        assert_eq!(nbt::to_vec(expected, encoding).unwrap(), bytes);
        assert_eq!(
            &nbt::facet::from_slice::<T>(&bytes, encoding).unwrap(),
            value
        );
    }
}

#[derive(Facet, Debug, PartialEq)]
struct Inner {
    a: i32,
    b: i32,
}

#[derive(Facet, Debug, PartialEq)]
struct FlatSkipOption {
    x: i32,
    #[facet(flatten, skip_serializing_if = Option::is_none)]
    extra: Option<Inner>,
}

#[derive(Facet, Debug, PartialEq)]
struct FlatSkipMap {
    x: i32,
    #[facet(flatten, skip_serializing_if = BTreeMap::is_empty)]
    extra: BTreeMap<String, i32>,
}

#[derive(Facet, Debug, PartialEq)]
struct FlatSkipCompound {
    x: i32,
    #[facet(flatten, skip_serializing_if = Compound::is_empty)]
    extra: Compound,
}

#[allow(clippy::borrowed_box)]
fn never(_: &Box<Inner>) -> bool {
    false
}

#[derive(Facet, Debug, PartialEq)]
struct FlatSkipBox {
    x: i32,
    #[facet(flatten, skip_serializing_if = never)]
    extra: Box<Inner>,
}

#[test]
fn flattened_fields_with_skip_serializing_if_are_kept_when_the_predicate_is_false() {
    check(
        &FlatSkipOption {
            x: 1,
            extra: Some(Inner { a: 2, b: 3 }),
        },
        &compound! { "x" => 1, "a" => 2, "b" => 3 }.into(),
    );
    check(
        &FlatSkipOption { x: 1, extra: None },
        &compound! { "x" => 1 }.into(),
    );
    check(
        &FlatSkipMap {
            x: 1,
            extra: [("k".into(), 5)].into(),
        },
        &compound! { "x" => 1, "k" => 5 }.into(),
    );
    check(
        &FlatSkipMap {
            x: 1,
            extra: BTreeMap::new(),
        },
        &compound! { "x" => 1 }.into(),
    );
    check(
        &FlatSkipCompound {
            x: 1,
            extra: compound! { "k" => 5i8 },
        },
        &compound! { "x" => 1, "k" => 5i8 }.into(),
    );
    check(
        &FlatSkipBox {
            x: 1,
            extra: Box::new(Inner { a: 2, b: 3 }),
        },
        &compound! { "x" => 1, "a" => 2, "b" => 3 }.into(),
    );
}

#[derive(Facet, Debug, PartialEq)]
#[facet(nbt::variant_as(u8), nbt::lenient_width(i16, i32))]
#[repr(u8)]
enum U8Mode {
    A = 1,
    B = 200,
    C = 255,
}

#[derive(Facet, Debug, PartialEq)]
#[facet(nbt::variant_as(u32), nbt::lenient_width(i64))]
#[repr(u32)]
enum U32Mode {
    A = 1,
    B = 3_000_000_000,
}

fn lenient_target(err: &nbt::Error) -> &'static str {
    match err.kind() {
        nbt::ErrorKind::LenientWidthOutOfRange { target, .. } => target,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn lenient_discriminants_of_unsigned_modes_are_read_by_numeric_value() {
    assert_eq!(from_value::<U8Mode>(Value::Int(200)).unwrap(), U8Mode::B);
    assert_eq!(from_value::<U8Mode>(Value::Short(255)).unwrap(), U8Mode::C);
    assert_eq!(from_value::<U8Mode>(Value::Byte(-56)).unwrap(), U8Mode::B);
    for bad in [Value::Int(-56), Value::Int(-1), Value::Short(256)] {
        let err = from_value::<U8Mode>(bad).unwrap_err();
        assert_eq!(lenient_target(&err), "u8");
    }
    assert_eq!(
        from_value::<U32Mode>(Value::Long(3_000_000_000)).unwrap(),
        U32Mode::B
    );
    let err = from_value::<U32Mode>(Value::Long(-1_294_967_296)).unwrap_err();
    assert_eq!(lenient_target(&err), "u32");

    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&Value::Short(200), encoding).unwrap();
        assert_eq!(
            nbt::facet::from_slice::<U8Mode>(&bytes, encoding).unwrap(),
            U8Mode::B
        );
        let bytes = nbt::to_vec(&Value::Short(-56), encoding).unwrap();
        assert!(nbt::facet::from_slice::<U8Mode>(&bytes, encoding).is_err());
    }
}

#[derive(Facet, Debug, PartialEq)]
struct LenientSlice {
    #[facet(nbt::lenient_width(f64))]
    v: Box<[f32]>,
}

#[test]
fn lenient_boxed_slices_decode_from_binary() {
    let exact = LenientSlice {
        v: vec![1.0, 2.0].into_boxed_slice(),
    };
    check(
        &exact,
        &compound! { "v" => nbt::List::from(vec![1.0f32, 2.0]) }.into(),
    );
    let widened: Value = compound! { "v" => nbt::List::from(vec![1.0f64, 2.0]) }.into();
    assert_eq!(from_value::<LenientSlice>(widened.clone()).unwrap(), exact);
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&widened, encoding).unwrap();
        assert_eq!(
            nbt::facet::from_slice::<LenientSlice>(&bytes, encoding).unwrap(),
            exact
        );
    }
}

#[test]
fn an_empty_list_of_sets_has_the_element_tag_of_a_full_one() {
    use std::collections::BTreeSet;
    let empty = to_value(&Vec::<BTreeSet<i32>>::new()).unwrap();
    let full = to_value(&vec![BTreeSet::from([1])]).unwrap();
    assert_eq!(
        empty.as_list().unwrap().element_tag(),
        full.as_list().unwrap().element_tag()
    );
    assert_eq!(empty.as_list().unwrap().element_tag(), nbt::Tag::List);
    for encoding in ENCODINGS {
        let bytes = nbt::facet::to_vec(&Vec::<BTreeSet<String>>::new(), encoding).unwrap();
        let back: Value = nbt::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back.as_list().unwrap().element_tag(), nbt::Tag::List);
        let bytes = nbt::facet::to_vec(&Vec::<BTreeSet<i64>>::new(), encoding).unwrap();
        let back: Value = nbt::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back.as_list().unwrap().element_tag(), nbt::Tag::List);
        let bytes = nbt::facet::to_vec(&Vec::<BTreeSet<u8>>::new(), encoding).unwrap();
        let back: Value = nbt::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back.as_list().unwrap().element_tag(), nbt::Tag::ByteArray);
    }
}

#[derive(Facet, Debug)]
#[facet(nbt::variant_as(str))]
#[repr(u8)]
#[allow(dead_code)]
enum NamedData {
    A,
    B(i32),
}

#[derive(Facet, Debug)]
#[facet(nbt::variant_as(i32), nbt::lenient_width(i8))]
#[repr(i32)]
#[allow(dead_code)]
enum IntData {
    A = 1,
    B(i32) = 2,
}

fn is_unsupported(err: &nbt::Error) -> bool {
    matches!(err.kind(), nbt::ErrorKind::Unsupported { .. })
}

#[test]
fn decoding_a_data_variant_is_unsupported() {
    assert!(is_unsupported(&to_value(&NamedData::B(1)).unwrap_err()));
    assert!(is_unsupported(
        &from_value::<NamedData>(Value::from("B")).unwrap_err()
    ));
    assert!(is_unsupported(
        &from_value::<IntData>(Value::Int(2)).unwrap_err()
    ));
    assert!(is_unsupported(
        &from_value::<IntData>(Value::Byte(2)).unwrap_err()
    ));
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&Value::from("B"), encoding).unwrap();
        assert!(is_unsupported(
            &nbt::facet::from_slice::<NamedData>(&bytes, encoding).unwrap_err()
        ));
        let bytes = nbt::to_vec(&Value::Int(2), encoding).unwrap();
        assert!(is_unsupported(
            &nbt::facet::from_slice::<IntData>(&bytes, encoding).unwrap_err()
        ));
    }
    assert!(from_value::<NamedData>(Value::from("A")).is_ok());
}

#[derive(Facet, Debug)]
struct FlatValue {
    x: i32,
    #[facet(flatten)]
    rest: Value,
}

#[derive(Facet, Debug)]
struct FlatScalar {
    x: i32,
    #[facet(flatten)]
    rest: Option<i32>,
}

#[test]
fn flattening_an_unsupported_type_fails_in_both_directions() {
    let doc: Value = compound! { "x" => 1, "y" => 2 }.into();
    let encode = to_value(&FlatValue {
        x: 1,
        rest: Value::Int(2),
    })
    .unwrap_err();
    assert!(is_unsupported(&encode));
    assert!(is_unsupported(
        &from_value::<FlatValue>(doc.clone()).unwrap_err()
    ));
    assert!(is_unsupported(
        &from_value::<FlatScalar>(doc.clone()).unwrap_err()
    ));
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        assert!(is_unsupported(
            &nbt::facet::from_slice::<FlatValue>(&bytes, encoding).unwrap_err()
        ));
    }
}

#[derive(Facet, Debug, PartialEq)]
struct LenientString {
    #[facet(nbt::lenient_width(i64))]
    s: Option<String>,
}

#[derive(Facet, Debug, PartialEq)]
struct LenientU32 {
    #[facet(nbt::lenient_width(i64))]
    n: u32,
}

fn invalid_reason(err: &nbt::Error) -> &'static str {
    match err.kind() {
        nbt::ErrorKind::InvalidAttribute { reason, .. } => reason,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn misplaced_lenient_width_is_reported_whatever_the_input() {
    let reason = "only signed integer and float fields can be widened";
    let value = LenientString { s: None };
    assert_eq!(invalid_reason(&to_value(&value).unwrap_err()), reason);
    let empty: Value = Compound::new().into();
    assert_eq!(
        invalid_reason(&from_value::<LenientString>(empty.clone()).unwrap_err()),
        reason
    );
    for encoding in ENCODINGS {
        assert_eq!(
            invalid_reason(&nbt::facet::to_vec(&value, encoding).unwrap_err()),
            reason
        );
        let bytes = nbt::to_vec(&empty, encoding).unwrap();
        assert_eq!(
            invalid_reason(&nbt::facet::from_slice::<LenientString>(&bytes, encoding).unwrap_err()),
            reason
        );
    }
    let err = from_value::<LenientU32>(compound! { "n" => 1i64 }.into()).unwrap_err();
    assert_eq!(invalid_reason(&err), reason);
}

#[derive(Facet, Debug)]
struct FlatCollision {
    a: i32,
    #[facet(flatten)]
    m: BTreeMap<String, i32>,
}

#[derive(Facet, Debug)]
struct Nested {
    #[facet(flatten)]
    inner: Inner,
}

#[derive(Facet, Debug)]
struct NestedCollision {
    #[facet(flatten)]
    one: Nested,
    #[facet(flatten)]
    two: Compound,
}

fn duplicate_key(err: &nbt::Error) -> &str {
    match err.kind() {
        nbt::ErrorKind::DuplicateKey { key, .. } => key,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn flattened_keys_that_collide_are_an_error() {
    let value = FlatCollision {
        a: 1,
        m: [("a".into(), 9)].into(),
    };
    assert_eq!(duplicate_key(&to_value(&value).unwrap_err()), "a");
    for encoding in ENCODINGS {
        assert_eq!(
            duplicate_key(&nbt::facet::to_vec(&value, encoding).unwrap_err()),
            "a"
        );
    }
    let nested = NestedCollision {
        one: Nested {
            inner: Inner { a: 1, b: 2 },
        },
        two: compound! { "b" => 3 },
    };
    assert_eq!(duplicate_key(&to_value(&nested).unwrap_err()), "b");

    let fine = FlatCollision {
        a: 1,
        m: [("c".into(), 9)].into(),
    };
    assert_eq!(
        to_value(&fine).unwrap(),
        Value::from(compound! { "a" => 1, "c" => 9 })
    );
}

mod boxed_slices {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Arc;

    use facet::Facet;
    use nbt::facet::from_value;
    use nbt::{ErrorKind, List, Value, compound};

    use super::ENCODINGS;

    #[derive(Facet, Debug, PartialEq)]
    #[facet(transparent)]
    struct Strings(Box<[String]>);

    #[derive(Facet, Debug, PartialEq)]
    struct Field {
        x: Box<[String]>,
        y: Arc<[i32]>,
    }

    #[derive(Facet, Debug, PartialEq)]
    struct Wrapped {
        o: Option<Strings>,
        v: Vec<Strings>,
        m: BTreeMap<String, Strings>,
    }

    #[derive(Facet, Debug)]
    struct InOption {
        x: Option<Box<[String]>>,
    }

    #[derive(Facet, Debug)]
    struct InVec {
        x: Vec<Box<[String]>>,
    }

    #[derive(Facet, Debug)]
    struct InArray {
        x: [Arc<[String]>; 1],
    }

    #[derive(Facet, Debug)]
    struct InMap {
        x: BTreeMap<String, Box<[String]>>,
    }

    #[derive(Facet, Debug)]
    struct InSet {
        x: BTreeSet<Box<[String]>>,
    }

    #[derive(Facet, Debug)]
    struct InBox {
        x: Box<Box<[String]>>,
    }

    fn strings(items: &[&str]) -> Value {
        List::from(items.to_vec()).into()
    }

    fn ints() -> Value {
        List::from(vec![1, 2]).into()
    }

    fn unsupported(err: &nbt::Error) -> bool {
        matches!(err.kind(), ErrorKind::Unsupported { .. })
    }

    #[test]
    fn decode_as_struct_fields_and_through_a_newtype() {
        let field = Field {
            x: vec!["a".to_owned()].into(),
            y: vec![1, 2].into(),
        };
        super::check(
            &field,
            &compound! { "x" => strings(&["a"]), "y" => nbt::List::from(vec![1i32, 2]) }.into(),
        );
        let wrapped = Wrapped {
            o: Some(Strings(vec!["a".to_owned()].into())),
            v: vec![Strings(vec!["b".to_owned()].into())],
            m: [("k".to_owned(), Strings(vec!["c".to_owned()].into()))].into(),
        };
        let tree = nbt::facet::to_value(&wrapped).unwrap();
        for _ in 0..20 {
            assert_eq!(from_value::<Wrapped>(tree.clone()).unwrap(), wrapped);
            let bad = compound! { "o" => ints(), "v" => List::try_from(vec![ints()]).unwrap(), "m" => compound! { "k" => ints() } };
            assert!(from_value::<Wrapped>(bad.into()).is_err());
            assert!(from_value::<Field>(compound! { "x" => ints() }.into()).is_err());
            assert!(from_value::<Field>(compound! { "x" => 1 }.into()).is_err());
        }
    }

    #[test]
    fn are_unsupported_anywhere_else() {
        for value in [strings(&["a"]), ints(), Value::from(1)] {
            let seq = Value::from(List::try_from(vec![value.clone()]).unwrap());
            let cases = [
                from_value::<Box<[String]>>(value.clone()).unwrap_err(),
                from_value::<InOption>(compound! { "x" => value.clone() }.into()).unwrap_err(),
                from_value::<InVec>(compound! { "x" => seq.clone() }.into()).unwrap_err(),
                from_value::<InArray>(compound! { "x" => seq.clone() }.into()).unwrap_err(),
                from_value::<InMap>(compound! { "x" => compound! { "k" => value.clone() } }.into())
                    .unwrap_err(),
                from_value::<InSet>(compound! { "x" => seq.clone() }.into()).unwrap_err(),
                from_value::<InBox>(compound! { "x" => value.clone() }.into()).unwrap_err(),
            ];
            for err in &cases {
                assert!(unsupported(err), "{err:?}");
            }
            for encoding in ENCODINGS {
                let bytes = nbt::to_vec(&compound! { "x" => value.clone() }, encoding).unwrap();
                assert!(unsupported(
                    &nbt::facet::from_slice::<InOption>(&bytes, encoding).unwrap_err()
                ));
                assert!(unsupported(
                    &nbt::facet::from_slice::<InBox>(&bytes, encoding).unwrap_err()
                ));
                let bytes = nbt::to_vec(&compound! { "x" => seq.clone() }, encoding).unwrap();
                assert!(unsupported(
                    &nbt::facet::from_slice::<InVec>(&bytes, encoding).unwrap_err()
                ));
                assert!(unsupported(
                    &nbt::facet::from_slice::<InSet>(&bytes, encoding).unwrap_err()
                ));
                let bytes = nbt::to_vec(&value, encoding);
                if let Ok(bytes) = bytes {
                    assert!(unsupported(
                        &nbt::facet::from_slice::<Box<[String]>>(&bytes, encoding).unwrap_err()
                    ));
                }
            }
        }
    }
}

#[derive(Facet, Debug)]
struct CowFields {
    n: std::borrow::Cow<'static, i64>,
}

#[test]
fn decoding_into_a_borrowing_cow_is_unsupported() {
    let doc = compound! { "n" => 0x1234_5678_9abc_i64 };
    let value = Value::Compound(doc.clone());
    assert!(is_unsupported(
        &from_value::<CowFields>(value.clone()).unwrap_err()
    ));
    assert!(is_unsupported(
        &from_value::<std::borrow::Cow<'static, i64>>(Value::Long(1)).unwrap_err()
    ));
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        assert!(is_unsupported(
            &nbt::facet::from_slice::<CowFields>(&bytes, encoding).unwrap_err()
        ));
    }
    #[cfg(feature = "snbt")]
    assert!(is_unsupported(
        &nbt::facet::snbt::from_str::<CowFields>("{n:1L}").unwrap_err()
    ));
}

#[derive(Facet, Debug)]
struct CowSliceField {
    v: std::borrow::Cow<'static, [i32]>,
}

#[derive(Facet, Debug)]
struct CowSliceInOption {
    v: Option<std::borrow::Cow<'static, [i32]>>,
}

#[test]
fn decoding_into_a_cow_slice_is_unsupported() {
    let field = CowSliceField {
        v: std::borrow::Cow::Owned(vec![1, 2, 3]),
    };
    let value = to_value(&field).unwrap();
    assert!(is_unsupported(
        &from_value::<CowSliceField>(value.clone()).unwrap_err()
    ));
    assert!(is_unsupported(
        &from_value::<CowSliceInOption>(value.clone()).unwrap_err()
    ));
    for encoding in ENCODINGS {
        let bytes = nbt::facet::to_vec(&field, encoding).unwrap();
        for err in [
            nbt::facet::from_slice::<CowSliceField>(&bytes, encoding).unwrap_err(),
            nbt::facet::from_slice::<CowSliceInOption>(&bytes, encoding).unwrap_err(),
        ] {
            assert!(
                matches!(err.kind(), ErrorKind::Unsupported { reason, .. } if reason.contains("borrow")),
                "{err}"
            );
        }
    }
}

#[test]
fn unsized_cows_still_decode() {
    #[derive(Facet, Debug, PartialEq)]
    struct Owned {
        s: std::borrow::Cow<'static, str>,
    }
    let back: Owned = from_value(Value::Compound(compound! { "s" => "hi" })).unwrap();
    assert_eq!(back.s, "hi");
}

#[derive(Facet, Debug, PartialEq)]
struct FlattensItself {
    a: i32,
    #[facet(flatten)]
    rest: Option<Box<FlattensItself>>,
}

#[test]
fn a_struct_that_flattens_itself_is_unsupported_instead_of_overflowing() {
    let value = Value::Compound(compound! { "a" => 1 });
    assert!(is_unsupported(
        &from_value::<FlattensItself>(value.clone()).unwrap_err()
    ));
    let flat = FlattensItself { a: 1, rest: None };
    assert!(is_unsupported(&to_value(&flat).unwrap_err()));
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&value, encoding).unwrap();
        assert!(is_unsupported(
            &nbt::facet::from_slice::<FlattensItself>(&bytes, encoding).unwrap_err()
        ));
        assert!(is_unsupported(
            &nbt::facet::to_vec(&flat, encoding).unwrap_err()
        ));
    }
}
