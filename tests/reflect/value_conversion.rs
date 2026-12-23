use std::collections::{BTreeMap, BTreeSet};

use bstr::BString;
use facet::Facet;
use nbt::facet::{from_value, to_value};
use nbt::{Compound, Encoding, ErrorKind, List, Tag, Value};

fn kind_of<T: std::fmt::Debug>(result: Result<T, nbt::Error>) -> ErrorKind {
    result.expect_err("expected an error").into_kind()
}

fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.as_compound()
        .unwrap_or_else(|| panic!("expected a compound, got tag {}", v.tag() as u8))
        .get(key)
        .unwrap_or_else(|| panic!("missing key `{key}`"))
}

fn compound(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Compound(
        entries
            .into_iter()
            .map(|(k, v)| (BString::from(k), v))
            .collect::<Compound>(),
    )
}

fn via_bytes<'f, T: Facet<'f> + ?Sized>(value: &'f T) -> Value {
    let bytes = nbt::facet::to_vec(value, Encoding::BigEndian).expect("encoding must succeed");
    nbt::from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian)
        .expect("decoding must succeed")
}

macro_rules! assert_matches_binary {
    ($ty:ty, $value:expr) => {{
        let value: $ty = $value;
        let direct = to_value(&value).expect("to_value must succeed");
        assert_eq!(
            direct,
            via_bytes(&value),
            "to_value must equal the tree decoded from this value's own bytes"
        );
        let back: $ty = from_value(direct).expect("from_value must succeed");
        assert_eq!(back, value, "from_value(to_value(v)) must return v");
    }};
}

#[derive(Facet, Debug, Clone, PartialEq)]
#[facet(nbt::variant_as(str))]
#[repr(u8)]
enum Mode {
    Survival,
    Creative,
}

#[derive(Facet, Debug, Clone, PartialEq)]
struct Inner {
    id: i32,
    label: String,
}

#[derive(Facet, Debug, Clone, PartialEq)]
struct AllTags {
    flag: bool,
    byte: i8,
    ubyte: u8,
    short: i16,
    int: i32,
    long: i64,
    float: f32,
    double: f64,
    byte_array: Vec<u8>,
    text: String,
    raw: BString,
    list: Vec<String>,
    nested: Inner,
    structs: Vec<Inner>,
    map: BTreeMap<String, i32>,
    int_array: nbt::IntArray,
    long_array: nbt::LongArray,
    int_list: Vec<i32>,
    long_list: Vec<i64>,
    mode: Mode,
    dynamic: Value,
    present: Option<i32>,
    absent: Option<i32>,
}

fn sample() -> AllTags {
    AllTags {
        flag: true,
        byte: -8,
        ubyte: 200,
        short: -300,
        int: 70_000,
        long: 5_000_000_000,
        float: 1.5,
        double: -2.25,
        byte_array: vec![0xde, 0xad, 0xbe, 0xef],
        text: "hello".to_owned(),
        raw: BString::from(vec![0xff, 0xfe, b'o', b'k']),
        list: vec!["a".to_owned(), "bb".to_owned()],
        nested: Inner {
            id: 7,
            label: "inner".to_owned(),
        },
        structs: vec![
            Inner {
                id: 1,
                label: "one".to_owned(),
            },
            Inner {
                id: 2,
                label: "two".to_owned(),
            },
        ],
        map: [("b".to_owned(), 2), ("a".to_owned(), 1)]
            .into_iter()
            .collect(),
        int_array: nbt::IntArray(vec![1, -2, 3]),
        long_array: nbt::LongArray(vec![-1, i64::MAX]),
        int_list: vec![4, -5],
        long_list: vec![i64::MIN],
        mode: Mode::Creative,
        dynamic: compound([
            ("kept", Value::LongArray(vec![9, 8])),
            ("deep", Value::List(List::Byte(vec![1, 2]))),
        ]),
        present: Some(42),
        absent: None,
    }
}

#[test]
fn every_tag_matches_the_binary_codec_and_round_trips() {
    assert_matches_binary!(AllTags, sample());
}

#[test]
fn each_rust_type_maps_to_its_documented_tag() {
    let v = to_value(&sample()).unwrap();
    for (key, tag) in [
        ("flag", 1u8),
        ("byte", 1),
        ("ubyte", 1),
        ("short", 2),
        ("int", 3),
        ("long", 4),
        ("float", 5),
        ("double", 6),
        ("byte_array", 7),
        ("text", 8),
        ("raw", 8),
        ("list", 9),
        ("nested", 10),
        ("structs", 9),
        ("map", 10),
        ("int_array", 11),
        ("long_array", 12),
        ("int_list", 9),
        ("long_list", 9),
        ("mode", 8),
        ("dynamic", 10),
        ("present", 3),
    ] {
        assert_eq!(
            get(&v, key).tag() as u8,
            tag,
            "`{key}` must carry tag {tag}"
        );
    }
    assert!(
        get(&v, "byte_array").is_byte_array(),
        "Vec<u8> is not a List"
    );
    assert!(
        get(&v, "int_array").is_int_array(),
        "Vec<i32> is not a List"
    );
    assert!(get(&v, "long_array").is_long_array());
    assert!(get(&v, "list").is_list(), "Vec<String> is a List");
    assert_eq!(get(&v, "mode"), &Value::String("Creative".into()));
    assert_eq!(get(&v, "flag"), &Value::Byte(1));
    assert_eq!(get(&v, "ubyte"), &Value::Byte(-56));
}

#[test]
fn every_shape_matches_the_binary_codec_individually() {
    #[derive(Facet, Debug, PartialEq)]
    struct S<T> {
        v: T,
    }

    assert_matches_binary!(S<bool>, S { v: false });
    assert_matches_binary!(S<i8>, S { v: i8::MIN });
    assert_matches_binary!(S<u8>, S { v: u8::MAX });
    assert_matches_binary!(S<i16>, S { v: i16::MIN });
    assert_matches_binary!(S<i32>, S { v: i32::MIN });
    assert_matches_binary!(S<i64>, S { v: i64::MAX });
    assert_matches_binary!(S<f32>, S { v: -0.5 });
    assert_matches_binary!(S<f64>, S { v: f64::MAX });
    assert_matches_binary!(S<String>, S { v: String::new() });
    assert_matches_binary!(S<Vec<u8>>, S { v: vec![] });
    assert_matches_binary!(
        S<Vec<i32>>,
        S {
            v: vec![i32::MIN, 0]
        }
    );
    assert_matches_binary!(S<Vec<i64>>, S { v: vec![] });
    assert_matches_binary!(S<Vec<String>>, S { v: vec![] });
    assert_matches_binary!(
        S<Vec<Vec<i32>>>,
        S {
            v: vec![vec![1], vec![]]
        }
    );
    assert_matches_binary!(S<[i32; 3]>, S { v: [1, 2, 3] });
    assert_matches_binary!(S<[u8; 2]>, S { v: [7, 8] });
    assert_matches_binary!(S<BTreeMap<String, i32>>, S { v: BTreeMap::new() });
    assert_matches_binary!(S<Option<i32>>, S { v: None });
    assert_matches_binary!(S<Option<i32>>, S { v: Some(-1) });
    assert_matches_binary!(S<Mode>, S { v: Mode::Survival });
    assert_matches_binary!(
        S<Inner>,
        S {
            v: Inner {
                id: 0,
                label: "x".into()
            }
        }
    );
}

#[test]
fn non_compound_roots_match_the_binary_codec() {
    assert_matches_binary!(i32, 7);
    assert_matches_binary!(String, "root".to_owned());
    assert_matches_binary!(Vec<u8>, vec![1, 2, 3]);
    assert_matches_binary!(Vec<i64>, vec![1, 2, 3]);
    assert_matches_binary!(Mode, Mode::Survival);
    assert_matches_binary!(BTreeMap<String, i32>, [("k".to_owned(), 1)].into_iter().collect());
}

#[test]
fn value_passes_through_unchanged_in_both_directions() {
    let tree = compound([
        ("byte", Value::Byte(-1)),
        ("short", Value::Short(300)),
        ("int", Value::Int(70_000)),
        ("long", Value::Long(5_000_000_000)),
        ("float", Value::Float(1.5)),
        ("double", Value::Double(2.25)),
        ("byte_array", Value::ByteArray(vec![0xde, 0xad])),
        ("string", Value::String(BString::from(vec![0xff, b'x']))),
        ("list", Value::List(List::Int(vec![1, 2]))),
        ("compound", compound([("x", Value::Double(0.5))])),
        ("int_array", Value::IntArray(vec![1, 2, 3])),
        ("long_array", Value::LongArray(vec![-1, -2])),
    ]);

    assert_eq!(to_value(&tree).unwrap(), tree, "T = Value must be identity");
    assert_eq!(
        from_value::<Value>(tree.clone()).unwrap(),
        tree,
        "Value -> Value must be identity"
    );
    assert_eq!(from_value::<Value>(to_value(&tree).unwrap()).unwrap(), tree);
}

#[test]
fn value_typed_field_keeps_exact_child_tags() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        any: Value,
    }
    let s = S {
        any: Value::List(List::LongArray(vec![vec![1], vec![]])),
    };
    let v = to_value(&s).unwrap();
    assert_eq!(get(&v, "any"), &s.any);
    assert_eq!(from_value::<S>(v).unwrap(), s);
}

#[test]
fn a_decoded_document_can_be_projected_into_a_struct() {
    let bytes = nbt::facet::to_vec(&sample(), Encoding::BigEndian).unwrap();
    let dynamic: Value = nbt::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    let typed: AllTags = from_value(dynamic).unwrap();
    assert_eq!(typed, sample());
}

#[test]
fn absent_option_is_omitted_and_reads_back_as_none() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        a: Option<i32>,
        b: Option<String>,
    }

    let v = to_value(&S {
        a: Some(5),
        b: None,
    })
    .unwrap();
    let map = v.as_compound().unwrap();
    assert_eq!(map.len(), 1, "a `None` field must not appear at all");
    assert_eq!(get(&v, "a"), &Value::Int(5));

    assert_eq!(
        from_value::<S>(v).unwrap(),
        S {
            a: Some(5),
            b: None
        }
    );
    assert_eq!(
        from_value::<S>(compound([])).unwrap(),
        S { a: None, b: None }
    );
}

#[test]
fn bstring_fields_are_strings_and_keep_non_utf8_bytes() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        raw: BString,
    }
    let raw = BString::from(vec![0xff, 0x00, 0xfe, b'a']);
    let s = S { raw: raw.clone() };

    let v = to_value(&s).unwrap();
    assert_eq!(
        get(&v, "raw").tag() as u8,
        8,
        "a BString is a String tag, not a ByteArray"
    );
    assert_eq!(get(&v, "raw"), &Value::String(raw.clone()));
    assert_eq!(from_value::<S>(v).unwrap(), s);

    #[derive(Facet, Debug)]
    struct Utf8 {
        raw: String,
    }
    assert!(
        from_value::<Utf8>(compound([("raw", Value::String(raw))])).is_err(),
        "non-UTF-8 bytes must not silently land in a `String` field"
    );
}

#[test]
fn non_utf8_compound_keys_survive() {
    let key = BString::from(vec![0xff, 0xfe]);
    let tree = Value::Compound(Compound::from_iter([(key.clone(), Value::Int(1))]));
    assert_eq!(to_value(&tree).unwrap(), tree);
    assert_eq!(from_value::<Value>(tree.clone()).unwrap(), tree);
}

#[test]
fn unknown_key_is_rejected_with_deny_unknown_fields() {
    #[derive(Facet, Debug)]
    #[facet(deny_unknown_fields)]
    struct S {
        known: i32,
    }
    let err = from_value::<S>(compound([
        ("known", Value::Int(1)),
        ("extra", Value::Byte(2)),
    ]))
    .expect_err("an unknown key must be refused");
    match err.kind() {
        ErrorKind::UnknownField {
            field, container, ..
        } => {
            assert_eq!(field, "extra");
            assert_eq!(*container, Some("S"));
        }
        other => panic!("expected UnknownField, got {other:?}"),
    }
}

#[test]
fn unknown_keys_are_skipped_by_default() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        known: i32,
    }
    let s: S = from_value(compound([
        ("known", Value::Int(1)),
        ("extra", Value::Byte(2)),
        (
            "big",
            compound([("nested", Value::List(List::Int(vec![1])))]),
        ),
    ]))
    .unwrap();
    assert_eq!(s, S { known: 1 });
}

#[test]
fn deny_unknown_fields_does_not_leak_out_of_its_struct() {
    #[derive(Facet, Debug)]
    #[facet(deny_unknown_fields)]
    struct Strict {
        a: i32,
    }
    #[derive(Facet, Debug)]
    struct Lenient {
        inner: Strict,
    }
    let tree = compound([
        (
            "inner",
            compound([("a", Value::Int(1)), ("b", Value::Int(2))]),
        ),
        ("other", Value::Int(3)),
    ]);
    assert!(
        from_value::<Lenient>(tree).is_err(),
        "the inner struct must still reject its own unknown key"
    );
}

#[test]
fn map_targets_accept_any_key() {
    let m: BTreeMap<String, i32> =
        from_value(compound([("x", Value::Int(1)), ("y", Value::Int(2))])).unwrap();
    assert_eq!(m, [("x".to_owned(), 1), ("y".to_owned(), 2)].into());
}

#[test]
fn tag_mismatch_reports_expected_and_found() {
    macro_rules! case {
        ($ty:ty, $value:expr, $expected:expr, $found:expr) => {{
            let err = from_value::<$ty>($value).expect_err(concat!(
                "a mismatched tag must be refused for ",
                stringify!($ty)
            ));
            match err.kind() {
                ErrorKind::UnexpectedType {
                    expected, found, ..
                } => {
                    assert_eq!(*expected, $expected, "wrong `expected` tag");
                    assert_eq!(*found, $found, "wrong `found` tag");
                }
                other => panic!("expected UnexpectedType, got {other:?}"),
            }
        }};
    }
    use nbt::Tag::{
        Byte, Compound as Comp, Double, Float, Int, List as Lst, Long, Short, String as Str,
    };

    case!(i32, Value::List(List::Int(vec![1])), Int, Lst);
    case!(bool, Value::List(List::End), Byte, Lst);
    case!(String, Value::List(List::End), Str, Lst);
    case!(i32, Value::Long(1), Int, Long);
    case!(i64, Value::Int(1), Long, Int);
    case!(i16, Value::Byte(1), Short, Byte);
    case!(f64, Value::Float(1.0), Double, Float);
    case!(String, Value::Int(1), Str, Int);
    case!(BString, Value::Int(1), Str, Int);
    case!(Mode, Value::Int(1), Str, Int);
    case!(Vec<i32>, Value::Int(1), Lst, Int);
    case!(BTreeMap<String, i32>, Value::Int(1), Comp, Int);
    case!(Inner, Value::Int(1), Comp, Int);
    case!(Inner, Value::List(List::End), Comp, Lst);
    case!(Inner, compound([("id", Value::Byte(1))]), Int, Byte);
}

#[test]
fn sequences_read_only_their_own_tag() {
    assert_eq!(
        from_value::<Vec<i8>>(Value::List(List::Byte(vec![-1, 1]))).unwrap(),
        vec![-1i8, 1]
    );
    assert!(from_value::<Vec<i8>>(Value::ByteArray(vec![0xff, 0x01])).is_err());
    assert_eq!(
        from_value::<Vec<i32>>(Value::List(List::Int(vec![1, 2]))).unwrap(),
        vec![1, 2]
    );
    assert_eq!(
        from_value::<[i32; 2]>(Value::List(List::Int(vec![1, 2]))).unwrap(),
        [1, 2]
    );
    assert_eq!(
        from_value::<nbt::IntArray>(Value::IntArray(vec![1, 2])).unwrap(),
        nbt::IntArray(vec![1, 2])
    );
    assert_eq!(
        from_value::<nbt::LongArray>(Value::LongArray(vec![3])).unwrap(),
        nbt::LongArray(vec![3])
    );
    assert!(
        from_value::<[i32; 3]>(Value::List(List::Int(vec![1, 2]))).is_err(),
        "a length mismatch must be refused, not zero-filled"
    );
    for (result, expected, found) in [
        (
            from_value::<Vec<i32>>(Value::IntArray(vec![1])).map(drop),
            Tag::List,
            Tag::IntArray,
        ),
        (
            from_value::<Vec<i64>>(Value::LongArray(vec![1])).map(drop),
            Tag::List,
            Tag::LongArray,
        ),
        (
            from_value::<[i32; 1]>(Value::IntArray(vec![1])).map(drop),
            Tag::List,
            Tag::IntArray,
        ),
        (
            from_value::<Vec<u8>>(Value::List(List::Byte(vec![-1]))).map(drop),
            Tag::ByteArray,
            Tag::List,
        ),
        (
            from_value::<Vec<Value>>(Value::IntArray(vec![1])).map(drop),
            Tag::List,
            Tag::IntArray,
        ),
        (
            from_value::<nbt::IntArray>(Value::List(List::Int(vec![1]))).map(drop),
            Tag::IntArray,
            Tag::List,
        ),
        (
            from_value::<nbt::LongArray>(Value::List(List::Long(vec![1]))).map(drop),
            Tag::LongArray,
            Tag::List,
        ),
        (
            from_value::<nbt::IntArray>(Value::LongArray(vec![1])).map(drop),
            Tag::IntArray,
            Tag::LongArray,
        ),
    ] {
        let err = result.unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::UnexpectedType { expected: e, found: f, .. } if *e == expected && *f == found),
            "{err}"
        );
    }
}

#[test]
fn an_empty_list_of_any_element_tag_fills_any_sequence() {
    for empty in [List::End, List::Byte(vec![]), List::String(vec![])] {
        let value = Value::List(empty);
        assert!(from_value::<Vec<i32>>(value.clone()).unwrap().is_empty());
        assert!(from_value::<Vec<i64>>(value.clone()).unwrap().is_empty());
        assert!(from_value::<Vec<u8>>(value.clone()).unwrap().is_empty());
        assert!(from_value::<Vec<String>>(value.clone()).unwrap().is_empty());
        assert!(
            from_value::<BTreeSet<i32>>(value.clone())
                .unwrap()
                .is_empty()
        );
        assert_eq!(from_value::<[i32; 0]>(value.clone()).unwrap(), []);
        assert!(from_value::<nbt::IntArray>(value).is_err());
    }
}

#[test]
fn any_non_zero_byte_is_true() {
    for (byte, expected) in [(0i8, false), (1, true), (2, true), (-1, true)] {
        assert_eq!(
            from_value::<bool>(Value::Byte(byte)).unwrap(),
            expected,
            "byte {byte} must decode to {expected}"
        );
    }
    assert_eq!(to_value(&true).unwrap(), Value::Byte(1));
    assert_eq!(to_value(&false).unwrap(), Value::Byte(0));
}

#[test]
fn unknown_enum_variant_is_rejected() {
    assert!(from_value::<Mode>(Value::String("Hardcore".into())).is_err());
}

#[test]
fn missing_required_field_is_rejected() {
    assert!(
        from_value::<Inner>(compound([("id", Value::Int(1))])).is_err(),
        "`label` is not optional and has no default"
    );
}

#[test]
fn nested_structs_lists_and_maps_convert_structurally() {
    let v = to_value(&sample()).unwrap();

    let nested = get(&v, "nested");
    assert_eq!(get(nested, "id"), &Value::Int(7));
    assert_eq!(get(nested, "label"), &Value::String("inner".into()));

    let structs = get(&v, "structs").as_list().expect("a List of Compounds");
    assert_eq!(structs.len(), 2);
    let first = structs.get_cloned(0).expect("two elements");
    let second = structs.get_cloned(1).expect("two elements");
    assert_eq!(get(&first, "id"), &Value::Int(1));
    assert_eq!(get(&second, "label"), &Value::String("two".into()));

    let map = get(&v, "map").as_compound().expect("a map is a Compound");
    let keys: Vec<String> = map.keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["a", "b"]);

    assert_eq!(from_value::<AllTags>(v).unwrap(), sample());
}

#[test]
fn empty_containers_match_the_binary_codec() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        list: Vec<String>,
        bytes: Vec<u8>,
        ints: Vec<i32>,
        map: BTreeMap<String, i32>,
        nested: Vec<Vec<i32>>,
        int_array: nbt::IntArray,
        nested_arrays: Vec<nbt::IntArray>,
    }
    let s = S {
        list: vec![],
        bytes: vec![],
        ints: vec![],
        map: BTreeMap::new(),
        nested: vec![],
        int_array: nbt::IntArray::new(),
        nested_arrays: vec![],
    };
    let v = to_value(&s).unwrap();
    assert_eq!(v, via_bytes(&s));
    assert_eq!(get(&v, "list"), &Value::List(List::String(vec![])));
    assert_eq!(
        get(&v, "nested"),
        &Value::List(List::List(vec![])),
        "a `Vec<Vec<i32>>` is a list of lists even when empty"
    );
    assert_eq!(
        get(&v, "nested_arrays"),
        &Value::List(List::IntArray(vec![])),
        "a `Vec<IntArray>` is a list of int arrays even when empty"
    );
    assert_eq!(get(&v, "int_array"), &Value::IntArray(vec![]));
    assert_eq!(get(&v, "bytes"), &Value::ByteArray(vec![]));
    assert_eq!(get(&v, "ints"), &Value::List(List::Int(vec![])));
    assert_eq!(get(&v, "map"), &compound([]));
    assert_eq!(from_value::<S>(v).unwrap(), s);
}

#[test]
fn renamed_fields_use_their_effective_name() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        #[facet(rename = "Level")]
        level: i32,
    }
    let s = S { level: 3 };
    let v = to_value(&s).unwrap();
    assert_eq!(v, via_bytes(&s));
    assert!(v.as_compound().unwrap().contains_key("Level"));
    assert_eq!(from_value::<S>(v).unwrap(), s);
    assert!(from_value::<S>(compound([("level", Value::Int(3))])).is_err());
}

#[test]
fn named_is_an_ordinary_compound_here() {
    let doc = nbt::Named::new("hello world", Value::Int(1));
    let v = to_value(&doc).unwrap();
    assert_eq!(
        v,
        compound([
            ("name", Value::String("hello world".into())),
            ("value", Value::Int(1)),
        ])
    );
    let back: nbt::Named<Value> = from_value(v).unwrap();
    assert_eq!(back.name, doc.name);
    assert_eq!(back.value, doc.value);
}

#[test]
fn a_mixed_vec_of_values_is_refused_by_both_paths() {
    #[derive(Facet)]
    struct S {
        mixed: Vec<Value>,
    }
    let doc = S {
        mixed: vec![Value::Int(1), Value::Byte(2)],
    };
    assert!(
        matches!(kind_of(to_value(&doc)), ErrorKind::HeterogeneousList { .. }),
        "to_value must reject a mixed `Vec<Value>` field"
    );
    assert!(
        matches!(
            kind_of(nbt::facet::to_vec(&doc, Encoding::BigEndian)),
            ErrorKind::HeterogeneousList { .. }
        ),
        "and so must to_vec"
    );
    assert!(matches!(
        kind_of(List::try_from(vec![Value::Int(1), Value::Byte(2)])),
        ErrorKind::HeterogeneousList { .. }
    ));
}

#[test]
fn types_without_an_nbt_representation_are_refused() {
    #[derive(Facet)]
    #[facet(nbt::variant_as(str))]
    #[repr(u8)]
    #[allow(dead_code)]
    enum WithData {
        A(i32),
    }
    assert!(
        matches!(
            kind_of(to_value(&WithData::A(1))),
            ErrorKind::Unsupported { .. }
        ),
        "an enum variant carrying data has no NBT form"
    );

    let map: BTreeMap<i32, i32> = [(1, 2)].into_iter().collect();
    assert!(
        matches!(kind_of(to_value(&map)), ErrorKind::Unsupported { .. }),
        "NBT compound keys are strings"
    );

    let none: Option<i32> = None;
    assert!(
        matches!(kind_of(to_value(&none)), ErrorKind::Unsupported { .. }),
        "a bare `None` is not a document"
    );
}

fn nested_lists(depth: usize) -> Value {
    let mut v = Value::Int(1);
    for _ in 0..depth {
        v = Value::List(List::try_from(vec![v]).expect("a singleton"));
    }
    v
}

#[test]
fn to_value_rejects_a_deeply_nested_value() {
    let deep = nested_lists(2000);
    assert!(
        matches!(kind_of(to_value(&deep)), ErrorKind::MaxDepthExceeded { .. }),
        "2000 nested lists must be refused"
    );
}

#[test]
fn from_value_rejects_a_deeply_nested_value() {
    let deep = nested_lists(2000);
    assert!(
        matches!(
            kind_of(from_value::<Value>(deep)),
            ErrorKind::MaxDepthExceeded { .. }
        ),
        "2000 nested lists must be refused"
    );
}

#[test]
fn depth_limit_boundary_is_exactly_max_depth() {
    let at_limit = nested_lists(nbt::DecodeOptions::DEFAULT_MAX_DEPTH);
    let past_limit = nested_lists(nbt::DecodeOptions::DEFAULT_MAX_DEPTH + 1);

    assert!(
        to_value(&at_limit).is_ok(),
        "a value exactly at DecodeOptions::DEFAULT_MAX_DEPTH must still convert"
    );
    assert!(
        to_value(&past_limit).is_err(),
        "one container past DecodeOptions::DEFAULT_MAX_DEPTH must be refused"
    );
    assert!(from_value::<Value>(at_limit).is_ok());
    assert!(from_value::<Value>(past_limit).is_err());
}

#[test]
fn deep_nesting_is_rejected_for_derived_structs() {
    #[derive(Facet, Debug)]
    struct Nest {
        a: Vec<Nest>,
    }

    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let mut nest = Nest { a: vec![] };
            let mut tree = compound([("a", Value::List(List::End))]);
            for _ in 0..600 {
                nest = Nest { a: vec![nest] };
                tree = compound([(
                    "a",
                    Value::List(List::try_from(vec![tree]).expect("a singleton")),
                )]);
            }

            assert!(
                matches!(kind_of(to_value(&nest)), ErrorKind::MaxDepthExceeded { .. }),
                "a 600-level derived struct must error, not overflow the stack"
            );
            assert!(
                matches!(
                    kind_of(from_value::<Nest>(tree)),
                    ErrorKind::MaxDepthExceeded { .. }
                ),
                "a 600-level compound must error, not overflow the stack"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn depth_rejection_agrees_with_the_binary_codec() {
    for depth in [
        1,
        nbt::DecodeOptions::DEFAULT_MAX_DEPTH - 1,
        nbt::DecodeOptions::DEFAULT_MAX_DEPTH,
        nbt::DecodeOptions::DEFAULT_MAX_DEPTH + 1,
    ] {
        let v = nested_lists(depth);
        assert_eq!(
            to_value(&v).is_ok(),
            nbt::to_vec(&v, Encoding::BigEndian).is_ok(),
            "to_value and to_vec must agree at depth {depth}"
        );
    }
}

#[test]
fn a_compound_field_converts_and_keeps_its_order() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        extra: Compound,
    }
    let s = S {
        extra: nbt::compound! { "z" => 1i32, "a" => "x" },
    };
    let v = to_value(&s).unwrap();
    assert_eq!(v, via_bytes(&s));
    let keys: Vec<String> = get(&v, "extra")
        .as_compound()
        .unwrap()
        .keys()
        .map(ToString::to_string)
        .collect();
    assert_eq!(keys, ["z", "a"]);
    assert_eq!(from_value::<S>(v).unwrap(), s);
}

#[test]
fn a_missing_required_field_is_a_missing_field_error() {
    let err = from_value::<Inner>(compound([("id", Value::Int(1))])).unwrap_err();
    assert!(
        matches!(
            err.kind(),
            ErrorKind::MissingField {
                container: Some("Inner"),
                ..
            }
        ),
        "{err}"
    );
}
