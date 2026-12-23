use bstr::BString;
use facet::Facet;
use nbt::{Compound, Encoding, ErrorKind, List, Value, from_reader, to_vec};
use std::collections::{BTreeMap, HashMap};

const ENCODINGS: [Encoding; 3] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
];

fn keys_of<'f>(v: &'f (impl Facet<'f> + ?Sized)) -> Vec<String> {
    let bytes = nbt::facet::to_vec(v, Encoding::BigEndian).unwrap();
    let decoded: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    decoded
        .as_compound()
        .unwrap()
        .keys()
        .map(ToString::to_string)
        .collect()
}

fn as_value<'f>(v: &'f (impl Facet<'f> + ?Sized)) -> Value {
    let bytes = nbt::facet::to_vec(v, Encoding::BigEndian).unwrap();
    from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap()
}

fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.as_compound().unwrap().get(key).unwrap()
}

#[test]
fn every_rename_all_style_produces_its_wire_key() {
    #[derive(Facet)]
    #[facet(rename_all = "camelCase")]
    struct Camel {
        some_field_name: i32,
    }
    #[derive(Facet)]
    #[facet(rename_all = "PascalCase")]
    struct Pascal {
        some_field_name: i32,
    }
    #[derive(Facet)]
    #[facet(rename_all = "SCREAMING_SNAKE_CASE")]
    struct Screaming {
        some_field_name: i32,
    }
    #[derive(Facet)]
    #[facet(rename_all = "kebab-case")]
    struct Kebab {
        some_field_name: i32,
    }
    #[derive(Facet)]
    struct Plain {
        some_field_name: i32,
    }

    assert_eq!(keys_of(&Camel { some_field_name: 1 }), ["someFieldName"]);
    assert_eq!(keys_of(&Pascal { some_field_name: 1 }), ["SomeFieldName"]);
    assert_eq!(
        keys_of(&Screaming { some_field_name: 1 }),
        ["SOME_FIELD_NAME"]
    );
    assert_eq!(keys_of(&Kebab { some_field_name: 1 }), ["some-field-name"]);
    assert_eq!(keys_of(&Plain { some_field_name: 1 }), ["some_field_name"]);
}

#[test]
fn a_field_rename_overrides_rename_all_for_that_field_only() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(rename_all = "PascalCase")]
    struct S {
        follows_convention: i32,
        #[facet(rename = "created-on")]
        breaks_convention: i64,
    }
    let s = S {
        follows_convention: 1,
        breaks_convention: 2,
    };
    assert_eq!(keys_of(&s), ["FollowsConvention", "created-on"]);

    let bytes = nbt::facet::to_vec(&s, Encoding::BigEndian).unwrap();
    let back: S = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, s);
}

#[cfg(feature = "snbt")]
#[test]
fn renames_apply_to_the_textual_codec_too() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(rename_all = "camelCase")]
    struct S {
        some_field: i32,
        #[facet(rename = "x")]
        other_field: i8,
    }
    let s = S {
        some_field: 1,
        other_field: 2,
    };
    assert_eq!(
        nbt::facet::snbt::to_string(&s).unwrap(),
        "{someField:1,x:2b}"
    );
    let back: S = nbt::facet::snbt::from_str("{someField:1,x:2b}").unwrap();
    assert_eq!(back, s);
}

#[test]
fn a_container_rename_does_not_change_the_wire_format() {
    #[derive(Facet)]
    #[facet(rename = "SomethingElse")]
    struct Renamed {
        a: i32,
    }
    #[derive(Facet)]
    struct NotRenamed {
        a: i32,
    }
    assert_eq!(
        nbt::facet::to_vec(&Renamed { a: 1 }, Encoding::BigEndian).unwrap(),
        nbt::facet::to_vec(&NotRenamed { a: 1 }, Encoding::BigEndian).unwrap(),
        "a container rename must be invisible on the wire"
    );
}

#[test]
fn decoding_does_not_depend_on_the_order_keys_arrive_in() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        a: i32,
        b: i16,
        c: String,
    }
    assert_eq!(
        keys_of(&S {
            a: 1,
            b: 2,
            c: String::new()
        }),
        ["a", "b", "c"]
    );

    let reordered = Value::Compound(Compound::from([
        (BString::from("c"), Value::String(BString::from("z"))),
        (BString::from("b"), Value::Short(2)),
        (BString::from("a"), Value::Int(1)),
    ]));
    let bytes = to_vec(&reordered, Encoding::BigEndian).unwrap();
    let s: S = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(
        s,
        S {
            a: 1,
            b: 2,
            c: "z".to_owned()
        }
    );
}

#[test]
fn option_of_a_vec_distinguishes_none_from_an_empty_vec() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        items: Option<Vec<i32>>,
    }
    for enc in ENCODINGS {
        for value in [None, Some(vec![]), Some(vec![1, 2])] {
            let s = S {
                items: value.clone(),
            };
            let bytes = nbt::facet::to_vec(&s, enc).unwrap();
            let back: S = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
            assert_eq!(back, s);
        }
    }

    assert!(keys_of(&S { items: None }).is_empty());
    assert_eq!(
        keys_of(&S {
            items: Some(vec![])
        }),
        ["items"]
    );
    assert_eq!(
        get(
            &as_value(&S {
                items: Some(vec![])
            }),
            "items"
        ),
        &Value::List(nbt::List::Int(vec![]))
    );
}

#[test]
fn option_of_a_nested_struct_roundtrips_in_both_states() {
    #[derive(Facet, Debug, PartialEq)]
    struct Inner {
        n: i32,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        inner: Option<Inner>,
        always: i8,
    }
    for enc in ENCODINGS {
        for inner in [None, Some(Inner { n: 7 })] {
            let s = S { inner, always: 1 };
            let bytes = nbt::facet::to_vec(&s, enc).unwrap();
            let back: S = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
            assert_eq!(back, s);
        }
    }

    assert_eq!(
        keys_of(&S {
            inner: None,
            always: 1
        }),
        ["always"]
    );
    let v = as_value(&S {
        inner: Some(Inner { n: 7 }),
        always: 1,
    });
    assert!(get(&v, "inner").is_compound());
    assert_eq!(get(get(&v, "inner"), "n"), &Value::Int(7));
}

#[test]
fn option_fields_nested_inside_another_struct() {
    #[derive(Facet, Debug, PartialEq)]
    struct Inner {
        maybe: Option<String>,
        always: i32,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct Outer {
        inner: Inner,
    }
    for maybe in [None, Some("x".to_owned())] {
        let o = Outer {
            inner: Inner {
                maybe: maybe.clone(),
                always: 1,
            },
        };
        let bytes = nbt::facet::to_vec(&o, Encoding::LittleEndian).unwrap();
        let back: Outer =
            nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
        assert_eq!(back, o);
    }
    let omitted = as_value(&Outer {
        inner: Inner {
            maybe: None,
            always: 1,
        },
    });
    assert_eq!(get(&omitted, "inner").as_compound().unwrap().len(), 1);
}

#[test]
fn option_of_a_dynamic_value_roundtrips() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        v: Option<Value>,
    }
    for v in [
        None,
        Some(Value::LongArray(vec![1, 2])),
        Some(Value::List(List::End)),
    ] {
        let s = S { v: v.clone() };
        let bytes = nbt::facet::to_vec(&s, Encoding::BigEndian).unwrap();
        let back: S = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
        assert_eq!(back, s);
    }
    let v = as_value(&S {
        v: Some(Value::LongArray(vec![1])),
    });
    assert!(get(&v, "v").is_long_array());
}

#[test]
fn a_struct_of_all_none_options_encodes_an_empty_compound() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        a: Option<i32>,
        b: Option<String>,
        c: Option<Vec<i64>>,
    }
    let s = S {
        a: None,
        b: None,
        c: None,
    };
    let bytes = nbt::facet::to_vec(&s, Encoding::BigEndian).unwrap();
    assert_eq!(
        bytes,
        [0x0a, 0x00, 0x00, 0x00],
        "root compound, then TAG_End"
    );
    let back: S = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, s);
}

#[test]
fn a_vec_of_structs_becomes_a_list_of_compounds() {
    #[derive(Facet, Debug, PartialEq)]
    struct Item {
        id: String,
        count: i8,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct Inventory {
        items: Vec<Item>,
    }
    let inv = Inventory {
        items: vec![
            Item {
                id: "stone".to_owned(),
                count: 64,
            },
            Item {
                id: "dirt".to_owned(),
                count: 1,
            },
        ],
    };
    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&inv, enc).unwrap();
        let back: Inventory = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, inv);
    }

    let v = as_value(&inv);
    let list = get(&v, "items").as_list().unwrap();
    assert_eq!(list.len(), 2);
    let first = list.get_cloned(0).expect("two elements");
    assert!(first.is_compound());
    assert_eq!(get(&first, "id"), &Value::String(BString::from("stone")));
}

#[test]
fn an_array_of_structs_roundtrips() {
    #[derive(Facet, Debug, PartialEq)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct Shape {
        corners: [Point; 3],
    }
    let s = Shape {
        corners: [
            Point { x: 0, y: 0 },
            Point { x: 1, y: 0 },
            Point { x: 0, y: 1 },
        ],
    };
    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&s, enc).unwrap();
        let back: Shape = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, s);
    }
}

#[test]
fn a_fixed_size_array_rejects_a_length_mismatch() {
    #[derive(Facet, Debug)]
    struct S {
        a: [i32; 3],
    }
    for wrong in [vec![1, 2], vec![1, 2, 3, 4]] {
        let doc = Value::Compound(Compound::from([(
            BString::from("a"),
            Value::List(nbt::List::Int(wrong.clone())),
        )]));
        let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
        assert!(
            nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::BigEndian).is_err(),
            "{} elements must not fill a [i32; 3]",
            wrong.len()
        );
    }
    let doc = Value::Compound(Compound::from([(
        BString::from("a"),
        Value::List(nbt::List::Int(vec![1, 2, 3])),
    )]));
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    assert_eq!(
        nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::BigEndian)
            .unwrap()
            .a,
        [1, 2, 3]
    );
}

#[test]
fn three_levels_of_struct_nesting_roundtrip() {
    #[derive(Facet, Debug, PartialEq)]
    struct Level3 {
        leaf: String,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct Level2 {
        third: Level3,
        n: i16,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct Level1 {
        second: Level2,
        flag: bool,
    }
    let v = Level1 {
        second: Level2 {
            third: Level3 {
                leaf: "bottom".to_owned(),
            },
            n: -1,
        },
        flag: true,
    };
    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&v, enc).unwrap();
        let back: Level1 = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, v);
    }

    let doc = as_value(&v);
    assert_eq!(
        get(get(get(&doc, "second"), "third"), "leaf"),
        &Value::String(BString::from("bottom"))
    );
}

#[test]
fn both_standard_map_types_become_compounds() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        btree: BTreeMap<String, i32>,
        hash: HashMap<String, i32>,
    }
    let s = S {
        btree: [("b".to_owned(), 2), ("a".to_owned(), 1)]
            .into_iter()
            .collect(),
        hash: [("x".to_owned(), 9)].into_iter().collect(),
    };
    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&s, enc).unwrap();
        let back: S = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, s);
    }

    let v = as_value(&s);
    assert!(get(&v, "btree").is_compound());
    assert!(get(&v, "hash").is_compound());
    let keys: Vec<String> = get(&v, "btree")
        .as_compound()
        .unwrap()
        .keys()
        .map(ToString::to_string)
        .collect();
    assert_eq!(keys, ["a", "b"]);
}

#[test]
fn a_bstring_keyed_map_is_a_compound_like_any_other() {
    let m: BTreeMap<BString, i32> = [(BString::from("a"), 1), (BString::from("b"), 2)]
        .into_iter()
        .collect();
    let reference: BTreeMap<String, i32> = [("a".to_owned(), 1), ("b".to_owned(), 2)]
        .into_iter()
        .collect();

    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&m, enc).expect("a `BString`-keyed map must encode");
        assert_eq!(
            bytes,
            nbt::facet::to_vec(&reference, enc).unwrap(),
            "a `BString` key is a key"
        );
        let back: BTreeMap<BString, i32> = nbt::facet::from_reader(&mut bytes.as_slice(), enc)
            .expect("a `BString`-keyed map must decode");
        assert_eq!(back, m);
    }

    assert_eq!(
        nbt::facet::to_value(&m).unwrap(),
        nbt::facet::to_value(&reference).unwrap()
    );

    let c = Compound::from([(BString::from("a"), Value::Int(1))]);
    assert_eq!(
        to_vec(&c, Encoding::BigEndian).expect("a `Compound` must encode on its own"),
        to_vec(&Value::Compound(c.clone()), Encoding::BigEndian).unwrap()
    );
}

#[test]
fn a_map_field_accepts_keys_no_struct_field_could_match() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        extras: HashMap<String, i32>,
    }
    let doc = Value::Compound(Compound::from([(
        BString::from("extras"),
        Value::Compound(Compound::from([
            (BString::from("anything"), Value::Int(1)),
            (BString::from("at_all"), Value::Int(2)),
        ])),
    )]));
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let s: S = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian)
        .expect("a map takes any key");
    assert_eq!(s.extras.len(), 2);
    assert_eq!(s.extras.get("anything"), Some(&1));
}

#[test]
fn a_map_of_structs_roundtrips() {
    #[derive(Facet, Debug, PartialEq)]
    struct Entry {
        n: i64,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        entries: BTreeMap<String, Entry>,
    }
    let s = S {
        entries: [("k".to_owned(), Entry { n: -5 })].into_iter().collect(),
    };
    let bytes = nbt::facet::to_vec(&s, Encoding::NetworkLittleEndian).unwrap();
    let back: S =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::NetworkLittleEndian).unwrap();
    assert_eq!(back, s);
}

#[test]
fn deny_unknown_fields_applies_only_to_its_own_struct() {
    #[derive(Facet, Debug)]
    #[facet(deny_unknown_fields)]
    struct StrictInner {
        n: i32,
    }
    #[derive(Facet, Debug)]
    struct LenientOuter {
        inner: StrictInner,
    }

    let ok = Value::Compound(Compound::from([
        (
            BString::from("inner"),
            Value::Compound(Compound::from([(BString::from("n"), Value::Int(1))])),
        ),
        (BString::from("unexpected"), Value::Byte(1)),
    ]));
    let bytes = to_vec(&ok, Encoding::BigEndian).unwrap();
    assert_eq!(
        nbt::facet::from_reader::<LenientOuter>(&mut bytes.as_slice(), Encoding::BigEndian)
            .unwrap()
            .inner
            .n,
        1
    );

    let bad = Value::Compound(Compound::from([(
        BString::from("inner"),
        Value::Compound(Compound::from([
            (BString::from("n"), Value::Int(1)),
            (BString::from("unexpected"), Value::Byte(1)),
        ])),
    )]));
    let bytes = to_vec(&bad, Encoding::BigEndian).unwrap();
    let err = nbt::facet::from_reader::<LenientOuter>(&mut bytes.as_slice(), Encoding::BigEndian)
        .unwrap_err();
    match err.kind() {
        ErrorKind::UnknownField { container, .. } => assert_eq!(*container, Some("StrictInner")),
        other => panic!("expected UnknownField from the inner struct, got {other:?}"),
    }
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_treats_unknown_struct_keys_like_the_binary_codec() {
    #[derive(Facet, Debug)]
    #[facet(deny_unknown_fields)]
    struct Strict {
        a: i32,
    }
    #[derive(Facet, Debug)]
    struct Lenient {
        a: i32,
    }
    let err = nbt::facet::snbt::from_str::<Strict>("{a:1,b:2}").unwrap_err();
    match err.kind() {
        ErrorKind::UnknownField {
            field, container, ..
        } => {
            assert_eq!(field, "b");
            assert_eq!(*container, Some("Strict"));
        }
        other => panic!("SNBT must reject the unknown key `b`, got {other:?}"),
    }
    assert_eq!(
        nbt::facet::snbt::from_str::<Lenient>("{a:1,b:2}")
            .unwrap()
            .a,
        1
    );

    let doc = Value::Compound(Compound::from([
        (BString::from("a"), Value::Int(1)),
        (BString::from("b"), Value::Int(2)),
    ]));
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let err =
        nbt::facet::from_reader::<Strict>(&mut bytes.as_slice(), Encoding::BigEndian).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::UnknownField { .. }));
    assert_eq!(
        nbt::facet::from_reader::<Lenient>(&mut bytes.as_slice(), Encoding::BigEndian)
            .unwrap()
            .a,
        1
    );
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_skips_unknown_keys_by_default() {
    #[derive(Facet, Debug)]
    #[facet(deny_unknown_fields)]
    struct StrictInner {
        n: i32,
    }
    #[derive(Facet, Debug)]
    struct Lenient {
        a: i32,
        inner: StrictInner,
    }

    let v: Lenient =
        nbt::facet::snbt::from_str("{a:1,extra:{deep:[1,2,3]},inner:{n:2},trailing:\"x\"}")
            .unwrap();
    assert_eq!(v.a, 1);
    assert_eq!(v.inner.n, 2);

    let err = nbt::facet::snbt::from_str::<Lenient>("{a:1,inner:{n:2,nope:3}}").unwrap_err();
    match err.kind() {
        ErrorKind::UnknownField { container, .. } => assert_eq!(*container, Some("StrictInner")),
        other => panic!("expected UnknownField from the inner struct, got {other:?}"),
    }
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_unknown_key_denial_does_not_apply_to_maps() {
    let m: BTreeMap<String, i32> = nbt::facet::snbt::from_str("{a:1,b:2}").unwrap();
    assert_eq!(m, [("a".to_owned(), 1), ("b".to_owned(), 2)].into());
}

#[test]
fn unit_enum_variants_are_matched_by_name_not_by_position() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(nbt::variant_as(str))]
    #[repr(u8)]
    enum First {
        Survival,
        Creative,
    }
    #[derive(Facet, Debug, PartialEq)]
    #[facet(nbt::variant_as(str))]
    #[repr(u8)]
    enum Reordered {
        Creative,
        Survival,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct A {
        mode: First,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct B {
        mode: Reordered,
    }

    let bytes = nbt::facet::to_vec(
        &A {
            mode: First::Creative,
        },
        Encoding::BigEndian,
    )
    .unwrap();
    let back: B = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(
        back.mode,
        Reordered::Creative,
        "the variant must be selected by its name, not its index"
    );
}

#[test]
fn an_unknown_enum_variant_name_is_rejected() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(nbt::variant_as(str))]
    #[repr(u8)]
    enum Mode {
        Survival,
    }
    #[derive(Facet, Debug)]
    struct S {
        mode: Mode,
    }
    let doc = Value::Compound(Compound::from([(
        BString::from("mode"),
        Value::String(BString::from("Sandbox")),
    )]));
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    assert!(nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::BigEndian).is_err());
}

#[test]
fn an_enum_field_requires_a_string_tag() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(nbt::variant_as(str))]
    #[repr(u8)]
    enum Mode {
        Survival,
    }
    #[derive(Facet, Debug)]
    struct S {
        mode: Mode,
    }
    let doc = Value::Compound(Compound::from([(BString::from("mode"), Value::Int(0))]));
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let err = nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::BigEndian).unwrap_err();
    match err.kind() {
        ErrorKind::UnexpectedType {
            expected, found, ..
        } => {
            assert_eq!(*expected, nbt::Tag::String);
            assert_eq!(*found, nbt::Tag::Int);
        }
        other => panic!("expected UnexpectedType, got {other:?}"),
    }
}

#[test]
fn a_tuple_struct_uses_positional_keys() {
    #[derive(Facet, Debug, PartialEq)]
    struct Pair(i32, String);

    let p = Pair(7, "x".to_owned());
    assert_eq!(keys_of(&p), ["0", "1"]);
    let bytes = nbt::facet::to_vec(&p, Encoding::BigEndian).unwrap();
    let back: Pair = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, p);
}

#[test]
fn a_unit_struct_encodes_an_empty_compound() {
    #[derive(Facet, Debug, PartialEq)]
    struct Marker;

    assert_eq!(
        nbt::facet::to_vec(&Marker, Encoding::BigEndian).unwrap(),
        [0x0a, 0x00, 0x00, 0x00]
    );
    let bytes = nbt::facet::to_vec(&Marker, Encoding::BigEndian).unwrap();
    let back: Marker = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, Marker);
}

#[test]
fn a_bstring_field_and_a_vec_u8_field_take_different_tags() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        text: BString,
        blob: Vec<u8>,
    }
    let s = S {
        text: BString::from(vec![0x68u8, 0x69]),
        blob: vec![0x68, 0x69],
    };
    let v = as_value(&s);
    assert!(
        get(&v, "text").is_string(),
        "a BString field is a String tag"
    );
    assert!(
        get(&v, "blob").is_byte_array(),
        "a Vec<u8> field is a ByteArray tag"
    );
    assert_eq!(
        get(&v, "text").as_str().unwrap().as_bytes(),
        get(&v, "blob").as_byte_array().unwrap()
    );

    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&s, enc).unwrap();
        let back: S = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, s);
    }
}

#[cfg(feature = "snbt")]
#[test]
fn a_bstring_field_is_a_string_in_snbt_too() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        text: BString,
    }
    let s = S {
        text: BString::from("hi"),
    };
    assert_eq!(nbt::facet::snbt::to_string(&s).unwrap(), "{text:hi}");
    let back: S = nbt::facet::snbt::from_str(r#"{text:"hi"}"#).unwrap();
    assert_eq!(back, s);

    let via_value = nbt::snbt::to_string(&as_value(&s)).unwrap();
    assert_eq!(via_value, "{text:hi}");
    assert_eq!(nbt::facet::snbt::from_str::<S>(&via_value).unwrap(), s);

    #[derive(Facet, Debug, PartialEq)]
    struct Blob {
        blob: Vec<u8>,
    }
    assert_eq!(
        nbt::facet::snbt::to_string(&Blob {
            blob: vec![104, 105]
        })
        .unwrap(),
        "{blob:[B;104b,105b]}"
    );

    #[derive(Facet, Debug, PartialEq)]
    struct Names {
        names: Vec<BString>,
    }
    let names = Names {
        names: vec![BString::from("a"), BString::from("b")],
    };
    assert_eq!(
        nbt::facet::snbt::to_string(&names).unwrap(),
        "{names:[a,b]}"
    );
    assert_eq!(
        nbt::facet::snbt::from_str::<Names>(r#"{names:["a","b"]}"#).unwrap(),
        names
    );
}

#[cfg(feature = "snbt")]
#[test]
fn a_named_root_roundtrips_through_snbt() {
    let named = nbt::Named {
        name: BString::from("hello world"),
        value: 7i32,
    };
    let text = nbt::facet::snbt::to_string(&named).unwrap();
    assert_eq!(text, r#"{name:"hello world",value:7}"#);
    let back: nbt::Named<i32> = nbt::facet::snbt::from_str(&text).unwrap();
    assert_eq!(back.name, named.name);
    assert_eq!(back.value, named.value);
}

#[cfg(feature = "snbt")]
#[test]
fn a_non_utf8_bstring_field_is_not_snbt_like_value_string() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        text: BString,
    }
    let s = S {
        text: BString::from(vec![0xffu8, 0xfe]),
    };
    for err in [
        nbt::facet::snbt::to_string(&s).unwrap_err(),
        nbt::snbt::to_string(&as_value(&s)).unwrap_err(),
    ] {
        assert!(
            matches!(err.kind(), nbt::ErrorKind::NotSnbt { .. }),
            "{err}"
        );
    }
    assert_eq!(as_value(&s).to_string(), "{text:\"\u{fffd}\u{fffd}\"}");
    let utf8 = S {
        text: BString::from("caf\u{e9}"),
    };
    let text = nbt::facet::snbt::to_string(&utf8).unwrap();
    assert_eq!(nbt::facet::snbt::from_str::<S>(&text).unwrap(), utf8);
}

#[test]
fn a_bare_u8_field_encodes_as_a_byte_tag() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        a: u8,
    }

    let s = S { a: 200 };
    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&s, enc).expect("a u8 field must encode as a Byte tag");
        let back: S = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, s);
    }

    assert!(get(&as_value(&s), "a").is_byte());
    let equivalent = Value::Compound(Compound::from([(
        BString::from("a"),
        Value::Byte(200u8.cast_signed()),
    )]));
    assert_eq!(
        nbt::facet::to_vec(&s, Encoding::BigEndian).unwrap(),
        to_vec(&equivalent, Encoding::BigEndian).unwrap()
    );

    for n in [0u8, 1, 127, 128, 255] {
        let s = S { a: n };
        let bytes = nbt::facet::to_vec(&s, Encoding::BigEndian).unwrap();
        assert_eq!(
            nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::BigEndian).unwrap(),
            s
        );
        #[cfg(feature = "snbt")]
        {
            let text = nbt::facet::snbt::to_string(&s).unwrap();
            assert_eq!(nbt::facet::snbt::from_str::<S>(&text).unwrap(), s);
        }
    }

    #[derive(Facet, Debug, PartialEq)]
    struct Blob {
        a: Vec<u8>,
    }
    assert!(get(&as_value(&Blob { a: vec![200] }), "a").is_byte_array());
}

#[test]
fn one_struct_covering_every_supported_field_shape() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(nbt::variant_as(str))]
    #[repr(u8)]
    enum Mode {
        Creative,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct Inner {
        n: i32,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct Everything {
        flag: bool,
        byte: i8,
        short: i16,
        int: i32,
        long: i64,
        float: f32,
        double: f64,
        text: String,
        raw: BString,
        blob: Vec<u8>,
        ints: Vec<i32>,
        longs: Vec<i64>,
        int_array: nbt::IntArray,
        long_array: nbt::LongArray,
        list: Vec<String>,
        fixed_bytes: [u8; 2],
        fixed_ints: [i32; 2],
        fixed_list: [String; 2],
        map: BTreeMap<String, i32>,
        nested: Inner,
        dynamic: Value,
        mode: Mode,
        maybe: Option<i32>,
        absent: Option<i32>,
    }

    let v = Everything {
        flag: true,
        byte: -1,
        short: -2,
        int: -3,
        long: -4,
        float: 1.5,
        double: 2.5,
        text: "text".to_owned(),
        raw: BString::from(vec![0xffu8, 0xfe]),
        blob: vec![1, 2],
        ints: vec![1, -2],
        longs: vec![3, -4],
        int_array: nbt::IntArray(vec![5, -6]),
        long_array: nbt::LongArray(vec![7, -8]),
        list: vec!["a".to_owned(), "b".to_owned()],
        fixed_bytes: [7, 8],
        fixed_ints: [9, 10],
        fixed_list: ["c".to_owned(), "d".to_owned()],
        map: [("k".to_owned(), 1)].into_iter().collect(),
        nested: Inner { n: 99 },
        dynamic: Value::LongArray(vec![1, 2]),
        mode: Mode::Creative,
        maybe: Some(5),
        absent: None,
    };

    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&v, enc).unwrap();
        let back: Everything = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, v);
    }

    let doc = as_value(&v);
    for (key, want) in [
        ("flag", nbt::Tag::Byte),
        ("byte", nbt::Tag::Byte),
        ("short", nbt::Tag::Short),
        ("int", nbt::Tag::Int),
        ("long", nbt::Tag::Long),
        ("float", nbt::Tag::Float),
        ("double", nbt::Tag::Double),
        ("text", nbt::Tag::String),
        ("raw", nbt::Tag::String),
        ("blob", nbt::Tag::ByteArray),
        ("ints", nbt::Tag::List),
        ("longs", nbt::Tag::List),
        ("int_array", nbt::Tag::IntArray),
        ("long_array", nbt::Tag::LongArray),
        ("list", nbt::Tag::List),
        ("fixed_bytes", nbt::Tag::ByteArray),
        ("fixed_ints", nbt::Tag::List),
        ("fixed_list", nbt::Tag::List),
        ("map", nbt::Tag::Compound),
        ("nested", nbt::Tag::Compound),
        ("dynamic", nbt::Tag::LongArray),
        ("mode", nbt::Tag::String),
        ("maybe", nbt::Tag::Int),
    ] {
        assert_eq!(
            get(&doc, key).tag() as u8,
            want as u8,
            "{key} must be a {want} tag"
        );
    }
    assert!(
        !doc.as_compound().unwrap().contains_key("absent"),
        "a None field must be omitted entirely"
    );
}
