use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use facet::Facet;
use nbt::facet::{from_value, to_value};
use nbt::{BString, Compound, Encoding, ErrorKind, List, Named, Value, compound};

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
    assert_eq!(
        &from_value::<T>(expected.clone()).unwrap(),
        value,
        "from_value"
    );
    for encoding in ENCODINGS {
        let bytes = nbt::facet::to_vec(value, encoding).unwrap();
        assert_eq!(
            &nbt::to_vec(expected, encoding).unwrap(),
            &bytes,
            "{encoding:?}"
        );
        assert_eq!(
            &nbt::facet::from_slice::<T>(&bytes, encoding).unwrap(),
            value,
            "{encoding:?}"
        );
    }
}

fn decode<T: Facet<'static> + std::fmt::Debug + PartialEq>(doc: &Value) -> T {
    let via_value = from_value::<T>(doc.clone()).unwrap();
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(doc, encoding).unwrap();
        assert_eq!(
            nbt::facet::from_slice::<T>(&bytes, encoding).unwrap(),
            via_value
        );
    }
    via_value
}

fn decode_err<T: Facet<'static> + std::fmt::Debug>(doc: &Value) -> nbt::Error {
    let value_err = from_value::<T>(doc.clone()).unwrap_err();
    let bytes = nbt::to_vec(doc, Encoding::LittleEndian).unwrap();
    let err = nbt::facet::from_slice::<T>(&bytes, Encoding::LittleEndian).unwrap_err();
    assert_eq!(
        std::mem::discriminant(err.kind()),
        std::mem::discriminant(value_err.kind()),
        "{err} / {value_err}"
    );
    err
}

#[test]
fn skipped_fields_are_neither_written_nor_read() {
    #[derive(Facet, Debug, PartialEq, Default)]
    struct S {
        a: i32,
        #[facet(skip)]
        b: i32,
        #[facet(skip_serializing)]
        c: i32,
        #[facet(skip_deserializing)]
        d: i32,
    }
    let s = S {
        a: 1,
        b: 2,
        c: 3,
        d: 4,
    };
    let expected: Value = compound! { "a" => 1, "d" => 4 }.into();
    assert_eq!(to_value(&s).unwrap(), expected);
    let bytes = nbt::facet::to_vec(&s, Encoding::LittleEndian).unwrap();
    assert_eq!(
        bytes,
        nbt::to_vec(&expected, Encoding::LittleEndian).unwrap()
    );

    let doc: Value = compound! { "a" => 1, "b" => 2, "c" => 3, "d" => 4 }.into();
    let back: S = decode(&doc);
    assert_eq!(
        back,
        S {
            a: 1,
            b: 0,
            c: 3,
            d: 0
        }
    );
}

#[test]
fn skip_serializing_if_omits_the_field() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        #[facet(skip_serializing_if = Vec::is_empty, default)]
        items: Vec<i32>,
        n: i32,
    }
    check(
        &S {
            items: vec![],
            n: 1,
        },
        &compound! { "n" => 1 }.into(),
    );
    check(
        &S {
            items: vec![1],
            n: 1,
        },
        &compound! { "items" => List::from(vec![1i32]), "n" => 1 }.into(),
    );
}

#[test]
fn defaults_fill_missing_fields() {
    fn seven() -> i32 {
        7
    }
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        #[facet(default)]
        a: i32,
        #[facet(default = seven())]
        b: i32,
        c: Option<String>,
    }
    let back: S = decode(&compound! {}.into());
    assert_eq!(
        back,
        S {
            a: 0,
            b: 7,
            c: None
        }
    );
}

#[test]
fn a_missing_field_without_a_default_is_reported_by_name() {
    #[derive(Facet, Debug)]
    struct S {
        a: i32,
        b: i32,
    }
    let err = decode_err::<S>(&compound! { "a" => 1 }.into());
    match err.kind() {
        ErrorKind::MissingField {
            field, container, ..
        } => {
            assert_eq!((*field, *container), ("b", Some("S")));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn rename_and_alias_select_keys() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        #[facet(rename = "Name")]
        name: String,
        #[facet(alias = "old_level")]
        level: i32,
    }
    let s = S {
        name: "x".into(),
        level: 2,
    };
    check(&s, &compound! { "Name" => "x", "level" => 2 }.into());
    let back: S = decode(&compound! { "Name" => "x", "old_level" => 2 }.into());
    assert_eq!(back, s);
}

#[test]
fn flattened_structs_share_the_parent_compound() {
    #[derive(Facet, Debug, PartialEq)]
    struct Pos {
        x: i32,
        y: i32,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct Entity {
        id: String,
        #[facet(flatten)]
        pos: Pos,
        #[facet(flatten)]
        extra: Option<Pos2>,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct Pos2 {
        z: i32,
    }
    check(
        &Entity {
            id: "a".into(),
            pos: Pos { x: 1, y: 2 },
            extra: None,
        },
        &compound! { "id" => "a", "x" => 1, "y" => 2 }.into(),
    );
    check(
        &Entity {
            id: "a".into(),
            pos: Pos { x: 1, y: 2 },
            extra: Some(Pos2 { z: 3 }),
        },
        &compound! { "id" => "a", "x" => 1, "y" => 2, "z" => 3 }.into(),
    );
}

#[test]
fn a_flattened_compound_keeps_unknown_keys() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        id: String,
        #[facet(flatten)]
        rest: Compound,
    }
    let doc: Value = compound! { "a" => 1, "id" => "x", "b" => "two" }.into();
    let s: S = decode(&doc);
    assert_eq!(s.id, "x");
    assert_eq!(s.rest, compound! { "a" => 1, "b" => "two" });
    let back = to_value(&s).unwrap();
    assert_eq!(
        back,
        Value::from(compound! { "id" => "x", "a" => 1, "b" => "two" })
    );
}

#[test]
fn a_flattened_map_keeps_unknown_keys() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        id: i32,
        #[facet(flatten)]
        rest: BTreeMap<String, i32>,
    }
    let s = S {
        id: 1,
        rest: [("a".to_owned(), 2)].into(),
    };
    check(&s, &compound! { "id" => 1, "a" => 2 }.into());
}

#[test]
fn transparent_newtypes_are_their_inner_value() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(transparent)]
    struct Id(i32);
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        id: Id,
        ids: Vec<Id>,
    }
    check(&Id(5), &Value::Int(5));
    check(
        &S {
            id: Id(1),
            ids: vec![Id(2)],
        },
        &compound! { "id" => 1, "ids" => List::Int(vec![2]) }.into(),
    );
}

#[test]
fn unknown_keys_are_skipped_unless_denied() {
    #[derive(Facet, Debug, PartialEq)]
    struct Lenient {
        a: i32,
    }
    #[derive(Facet, Debug, PartialEq)]
    #[facet(deny_unknown_fields)]
    struct Strict {
        a: i32,
    }
    let doc: Value = compound! {
        "z" => compound! { "deep" => List::Int(vec![1, 2]) },
        "a" => 1,
        "y" => vec![1i64, 2],
    }
    .into();
    assert_eq!(decode::<Lenient>(&doc), Lenient { a: 1 });
    let err = decode_err::<Strict>(&doc);
    assert!(
        matches!(err.kind(), ErrorKind::UnknownField { .. }),
        "{err}"
    );
}

#[test]
fn pointers_are_transparent() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        a: Box<i32>,
        b: Arc<String>,
        c: Rc<Vec<i64>>,
        d: Box<str>,
        e: Arc<str>,
        f: Cow<'static, str>,
        g: Option<Box<S2>>,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct S2 {
        n: i8,
    }
    check(
        &S {
            a: Box::new(1),
            b: Arc::new("b".into()),
            c: Rc::new(vec![3]),
            d: "d".into(),
            e: "e".into(),
            f: Cow::Borrowed("f"),
            g: Some(Box::new(S2 { n: 4 })),
        },
        &compound! {
            "a" => 1,
            "b" => "b",
            "c" => List::from(vec![3i64]),
            "d" => "d",
            "e" => "e",
            "f" => "f",
            "g" => compound! { "n" => 4i8 },
        }
        .into(),
    );
}

#[test]
fn recursive_types_work_through_box() {
    #[derive(Facet, Debug, PartialEq)]
    struct Node {
        v: i32,
        next: Option<Box<Node>>,
    }
    check(
        &Node {
            v: 1,
            next: Some(Box::new(Node { v: 2, next: None })),
        },
        &compound! { "v" => 1, "next" => compound! { "v" => 2 } }.into(),
    );
}

#[test]
fn unsigned_integers_keep_their_bit_pattern() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        a: u8,
        b: u16,
        c: u32,
        d: u64,
    }
    check(
        &S {
            a: u8::MAX,
            b: u16::MAX,
            c: u32::MAX,
            d: u64::MAX,
        },
        &compound! { "a" => -1i8, "b" => -1i16, "c" => -1i32, "d" => -1i64 }.into(),
    );
}

#[test]
fn sets_are_lists() {
    let set: BTreeSet<i16> = [3, 1, 2].into();
    check(&set, &Value::List(List::Short(vec![1, 2, 3])));
    let doc = Value::List(List::String(vec!["a".into(), "b".into(), "a".into()]));
    let back: HashSet<String> = decode(&doc);
    assert_eq!(back.len(), 2);
}

#[test]
fn unsigned_byte_vectors_are_byte_arrays_and_signed_ones_lists() {
    check(&vec![1i8, -1], &Value::List(List::Byte(vec![1, -1])));
    check(&vec![1u8, 255], &Value::ByteArray(vec![1, 255]));
    let err = decode_err::<Vec<i8>>(&Value::ByteArray(vec![1, 255]));
    assert!(
        matches!(
            err.kind(),
            ErrorKind::UnexpectedType {
                expected: nbt::Tag::List,
                found: nbt::Tag::ByteArray,
                ..
            }
        ),
        "{err}"
    );
    let err = decode_err::<Vec<u8>>(&Value::List(List::Byte(vec![1])));
    assert!(
        matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
        "{err}"
    );
    let empty: Vec<u8> = decode(&Value::List(List::End));
    assert!(empty.is_empty());
}

#[test]
fn number_vectors_move_whole() {
    check(&vec![1i32, 2], &Value::List(List::Int(vec![1, 2])));
    check(&vec![1i64, 2], &Value::List(List::Long(vec![1, 2])));
    check(&nbt::IntArray(vec![1, 2]), &Value::IntArray(vec![1, 2]));
    check(&nbt::LongArray(vec![1, 2]), &Value::LongArray(vec![1, 2]));
    check(&vec![1i16, 2], &Value::List(List::Short(vec![1, 2])));
    check(&vec![1.5f32], &Value::List(List::Float(vec![1.5])));
    check(&vec![1.5f64], &Value::List(List::Double(vec![1.5])));
    let ints: Vec<i32> = decode(&Value::List(List::Int(vec![4, 5])));
    assert_eq!(ints, [4, 5]);
    let empty: Vec<i32> = decode(&Value::List(List::End));
    assert!(empty.is_empty());
}

#[test]
fn boxed_slices_are_sequences() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        a: Box<[i16]>,
    }
    check(
        &S {
            a: vec![1, 2].into_boxed_slice(),
        },
        &compound! { "a" => List::Short(vec![1, 2]) }.into(),
    );
}

#[test]
fn bstring_keyed_maps_hold_raw_keys() {
    let m: BTreeMap<BString, i32> = [(BString::from(&b"\xff"[..]), 1)].into();
    let mut c = Compound::new();
    c.insert(BString::from(&b"\xff"[..]), 1);
    check(&m, &Value::Compound(c));
}

#[test]
fn string_keyed_maps_reject_non_utf8_keys() {
    let mut c = Compound::new();
    c.insert(BString::from(&b"\xff"[..]), 1);
    let err = decode_err::<BTreeMap<String, i32>>(&Value::Compound(c));
    assert!(matches!(err.kind(), ErrorKind::InvalidUtf8(_)), "{err}");
}

#[test]
fn a_fixed_array_of_the_wrong_length_is_a_length_mismatch() {
    let err = decode_err::<[i32; 3]>(&Value::List(List::Int(vec![1, 2])));
    assert!(
        matches!(
            err.kind(),
            ErrorKind::LengthMismatch {
                expected: 3,
                found: 2,
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn an_unknown_variant_is_named() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(nbt::variant_as(str))]
    #[repr(u8)]
    enum Mode {
        A,
    }
    #[derive(Facet, Debug, PartialEq)]
    #[facet(nbt::variant_as(u8))]
    #[repr(u8)]
    enum Level {
        Low = 1,
    }
    let err = decode_err::<Mode>(&Value::from("B"));
    assert!(
        matches!(err.kind(), ErrorKind::UnknownVariant { variant, container: Some("Mode"), .. } if variant == "B"),
        "{err}"
    );
    let err = decode_err::<Level>(&Value::Byte(9));
    assert!(
        matches!(err.kind(), ErrorKind::UnknownVariant { variant, container: Some("Level"), .. } if variant == "9"),
        "{err}"
    );
}

#[test]
fn chars_and_pointer_sized_integers_are_unsupported() {
    assert!(matches!(
        to_value(&'x').unwrap_err().kind(),
        ErrorKind::Unsupported { .. }
    ));
    assert!(matches!(
        to_value(&1usize).unwrap_err().kind(),
        ErrorKind::Unsupported { .. }
    ));
}

#[test]
fn from_value_with_honors_max_depth() {
    let doc: Value = compound! { "a" => compound! { "b" => compound! {} } }.into();
    let options = nbt::DecodeOptions::new().with_max_depth(2);
    let err = nbt::facet::from_value_with::<Value>(doc.clone(), &options).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::MaxDepthExceeded { max: 2, .. }),
        "{err}"
    );
    let options = nbt::DecodeOptions::new().with_max_depth(3);
    assert_eq!(
        nbt::facet::from_value_with::<Value>(doc.clone(), &options).unwrap(),
        doc
    );
}

#[test]
fn transparent_newtypes_of_strings_work_as_map_keys() {
    #[derive(Facet, Debug, PartialEq, Eq, PartialOrd, Ord)]
    #[facet(transparent)]
    struct Name(String);

    #[derive(Facet, Debug, PartialEq, Eq, PartialOrd, Ord)]
    #[facet(transparent)]
    struct Raw(BString);

    #[derive(Facet, Debug, PartialEq, Eq, PartialOrd, Ord)]
    #[facet(transparent)]
    struct Nested(Name);

    #[derive(Facet, Debug, PartialEq)]
    struct Maps {
        name: BTreeMap<Name, i32>,
        raw: BTreeMap<Raw, i32>,
        nested: BTreeMap<Nested, i32>,
    }

    check(
        &Maps {
            name: [(Name("a".into()), 1)].into(),
            raw: [(Raw("b".into()), 2)].into(),
            nested: [(Nested(Name("c".into())), 3)].into(),
        },
        &compound! {
            "name" => compound! { "a" => 1 },
            "raw" => compound! { "b" => 2 },
            "nested" => compound! { "c" => 3 },
        }
        .into(),
    );
}

#[test]
fn a_named_root_works_behind_pointers_and_options() {
    fn check_named<T>(value: &T, expected: &[u8], encoding: Encoding)
    where
        T: for<'a> Facet<'a> + std::fmt::Debug + PartialEq,
    {
        assert_eq!(nbt::facet::to_vec(value, encoding).unwrap(), expected);
        let back = nbt::facet::from_slice::<T>(expected, encoding).unwrap();
        assert_eq!(&back, value);
    }
    let named = || Named::new("root", 5i32);
    for encoding in ENCODINGS {
        let expected = nbt::facet::to_vec(&named(), encoding).unwrap();
        check_named(&Box::new(named()), &expected, encoding);
        check_named(&Arc::new(named()), &expected, encoding);
        check_named(&Some(Box::new(named())), &expected, encoding);
        check_named(&Box::new(Some(named())), &expected, encoding);
        assert_eq!(nbt::facet::to_vec(&&named(), encoding).unwrap(), expected);
    }
}
