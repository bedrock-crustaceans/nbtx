use std::collections::{BTreeMap, HashMap};

use nbt::{
    Compound, DecodeOptions, Encoding, ErrorKind, IntArray, List, LongArray, Named, Tag, Value,
    compound,
};
use serde::{Deserialize, Serialize};

use crate::ENCODINGS;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Player {
    name: String,
    level: i32,
    health: f32,
    alive: bool,
    xp: u64,
    flags: u8,
    pos: [f64; 3],
    inventory: Vec<Item>,
    bytes: Vec<u8>,
    signed: Vec<i8>,
    shorts: Vec<i16>,
    uuid: IntArray,
    seeds: LongArray,
    attrs: BTreeMap<String, i64>,
    nick: Option<String>,
    mode: Mode,
    extra: Value,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Item {
    id: String,
    count: i8,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
enum Mode {
    Survival,
    Creative,
}

fn player() -> Player {
    Player {
        name: "Steve".into(),
        level: 42,
        health: 19.5,
        alive: true,
        xp: u64::MAX,
        flags: 200,
        pos: [1.0, 64.0, -3.5],
        inventory: vec![Item {
            id: "minecraft:apple".into(),
            count: 3,
        }],
        bytes: vec![1, 2, 255],
        signed: vec![-1, 2],
        shorts: vec![7],
        uuid: IntArray(vec![1, 2, 3, 4]),
        seeds: LongArray(vec![9]),
        attrs: BTreeMap::from([("a".into(), 1), ("b".into(), 2)]),
        nick: None,
        mode: Mode::Creative,
        extra: compound! { "k" => List::from(vec![1i16]) }.into(),
    }
}

#[test]
fn struct_round_trips_in_every_encoding() {
    let player = player();
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(&player, encoding).unwrap();
        assert_eq!(
            nbt::serde::from_slice::<Player>(&bytes, encoding).unwrap(),
            player
        );
        assert_eq!(
            nbt::serde::from_reader::<Player>(bytes.as_slice(), encoding).unwrap(),
            player
        );
        let core: Value = nbt::from_slice(&bytes, encoding).unwrap();
        assert_eq!(core, nbt::serde::to_value(&player).unwrap());
    }
}

#[test]
fn tags_follow_the_type_mapping() {
    let value = nbt::serde::to_value(&player()).unwrap();
    let tag = |k: &str| value.get(k).map(Value::tag);
    assert_eq!(tag("alive"), Some(Tag::Byte));
    assert_eq!(value.get("xp"), Some(&Value::Long(-1)));
    assert_eq!(value.get("flags"), Some(&Value::Byte(-56)));
    assert_eq!(tag("pos"), Some(Tag::List));
    assert_eq!(tag("bytes"), Some(Tag::ByteArray));
    assert_eq!(tag("signed"), Some(Tag::List));
    assert_eq!(tag("shorts"), Some(Tag::List));
    assert_eq!(tag("uuid"), Some(Tag::IntArray));
    assert_eq!(tag("seeds"), Some(Tag::LongArray));
    assert_eq!(tag("attrs"), Some(Tag::Compound));
    assert_eq!(tag("nick"), None);
    assert_eq!(value.get("mode"), Some(&Value::String("Creative".into())));
    assert_eq!(crate::from_value::<Player>(value).unwrap(), player());
}

#[test]
fn value_and_binary_serializers_agree() {
    #[derive(Serialize)]
    struct Odd {
        empty: Vec<i32>,
        empties: Vec<Vec<u8>>,
        mixed: Vec<Vec<u8>>,
        nested: Vec<Vec<i32>>,
        tuple: (i32, i32),
        unit: Unit,
        newtype: Wrapper,
        tuple_struct: Pair,
        variant: Shape,
        list: List,
    }
    #[derive(Serialize)]
    struct Unit;
    #[derive(Serialize)]
    struct Wrapper(i16);
    #[derive(Serialize)]
    struct Pair(i8, String);
    #[derive(Serialize)]
    #[allow(dead_code)]
    enum Shape {
        Circle(f32),
        Rect { w: i32, h: i32 },
        Line(i32, i32),
    }
    let odd = Odd {
        empty: vec![],
        empties: vec![vec![], vec![]],
        mixed: vec![vec![], vec![1]],
        nested: vec![vec![], vec![1]],
        tuple: (1, 2),
        unit: Unit,
        newtype: Wrapper(3),
        tuple_struct: Pair(1, "a".into()),
        variant: Shape::Rect { w: 1, h: 2 },
        list: List::Int(vec![]),
    };
    let value = nbt::serde::to_value(&odd).unwrap();
    assert_eq!(value.get("empty"), Some(&Value::List(List::End)));
    assert_eq!(
        value.get("empties"),
        Some(&Value::List(List::List(vec![List::End, List::End])))
    );
    assert_eq!(
        value.get("mixed"),
        Some(&Value::List(List::ByteArray(vec![vec![], vec![1]])))
    );
    assert_eq!(
        value.get("nested"),
        Some(&Value::List(List::List(vec![
            List::End,
            List::Int(vec![1])
        ])))
    );
    assert_eq!(value.get("unit"), Some(&Value::Compound(Compound::new())));
    assert_eq!(value.get("newtype"), Some(&Value::Short(3)));
    assert_eq!(
        value.get("tuple_struct"),
        Some(&compound! { "0" => 1i8, "1" => "a" }.into())
    );
    assert_eq!(
        value.get("variant"),
        Some(&compound! { "Rect" => compound! { "w" => 1, "h" => 2 } }.into())
    );
    assert_eq!(value.get("list"), Some(&Value::List(List::Int(vec![]))));
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(&odd, encoding).unwrap();
        assert_eq!(
            bytes,
            nbt::to_vec(&value, encoding).unwrap(),
            "{encoding:?}"
        );
    }
    let mut circle = nbt::serde::to_value(&Shape::Circle(1.0)).unwrap();
    assert_eq!(circle, Value::from(compound! { "Circle" => 1.0f32 }));
    circle = nbt::serde::to_value(&Shape::Line(1, 2)).unwrap();
    assert_eq!(
        circle,
        Value::from(compound! { "Line" => List::from(vec![1, 2]) })
    );
}

#[test]
fn enums_and_tuple_structs_decode() {
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    enum Shape {
        Dot,
        Circle(f32),
        Rect { w: i32, h: i32 },
        Line(i32, i32),
    }
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Pair(i8, String);
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct All {
        shapes: Vec<Shape>,
        pair: Pair,
        unit: (),
    }
    let shapes = vec![
        Shape::Circle(1.0),
        Shape::Rect { w: 1, h: 2 },
        Shape::Line(3, 4),
    ];
    for encoding in ENCODINGS {
        for shape in &shapes {
            let bytes = nbt::serde::to_vec(shape, encoding).unwrap();
            assert_eq!(
                &nbt::serde::from_slice::<Shape>(&bytes, encoding).unwrap(),
                shape
            );
        }
        let bytes = nbt::serde::to_vec(&Shape::Dot, encoding).unwrap();
        assert_eq!(
            nbt::serde::from_slice::<Shape>(&bytes, encoding).unwrap(),
            Shape::Dot
        );
        let bytes = nbt::serde::to_vec(&Pair(1, "x".into()), encoding).unwrap();
        assert_eq!(
            nbt::serde::from_slice::<Pair>(&bytes, encoding).unwrap(),
            Pair(1, "x".into())
        );
    }
    let err = nbt::serde::to_value(&All {
        shapes: vec![],
        pair: Pair(0, String::new()),
        unit: (),
    })
    .unwrap_err();
    assert!(
        matches!(
            err.kind(),
            ErrorKind::Unsupported {
                type_name: "()",
                ..
            }
        ),
        "{err}"
    );
    let err = crate::from_value::<Shape>(Value::String("Hex".into())).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::UnknownVariant { variant, container: Some("Shape"), .. } if variant == "Hex"),
        "{err}"
    );
}

#[test]
fn unit_variants_skip_the_payload_of_a_compound_form() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Doc {
        mode: Mode,
        after: i32,
    }
    let doc = Value::from(compound! {
        "mode" => compound! { "Creative" => compound! { "x" => 1 } },
        "after" => 7,
    });
    let expected = Doc {
        mode: Mode::Creative,
        after: 7,
    };
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        assert_eq!(
            nbt::serde::from_slice::<Doc>(&bytes, encoding).unwrap(),
            expected
        );
        assert_eq!(
            nbt::serde::from_reader::<Doc>(bytes.as_slice(), encoding).unwrap(),
            expected
        );
    }
    assert_eq!(crate::from_value::<Doc>(doc).unwrap(), expected);
}

#[test]
fn unsupported_types_are_rejected() {
    for err in [
        nbt::serde::to_value(&'c').unwrap_err(),
        nbt::serde::to_value(&1u128).unwrap_err(),
        nbt::serde::to_value(&1i128).unwrap_err(),
        nbt::serde::to_vec(&1i128, Encoding::BigEndian).unwrap_err(),
        nbt::serde::to_vec(&1u128, Encoding::BigEndian).unwrap_err(),
        nbt::serde::to_vec(&HashMap::from([(1, 2)]), Encoding::BigEndian).unwrap_err(),
        nbt::serde::to_value(&vec![Some(1), None]).unwrap_err(),
        nbt::serde::to_value(&Option::<i32>::None).unwrap_err(),
    ] {
        assert!(matches!(err.kind(), ErrorKind::Unsupported { .. }), "{err}");
    }
    let err = crate::from_value::<HashMap<i32, i32>>(compound! { "1" => 2 }.into()).unwrap_err();
    assert!(
        matches!(
            err.kind(),
            ErrorKind::Unsupported {
                type_name: "i32",
                ..
            }
        ),
        "{err}"
    );
    let err = crate::from_value::<char>(Value::String("c".into())).unwrap_err();
    assert!(
        matches!(
            err.kind(),
            ErrorKind::Unsupported {
                type_name: "char",
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn a_list_of_bytes_fills_byte_sequences() {
    let doc = Value::from(compound! { "v" => List::Byte(vec![1, -2]) });
    let bytes = nbt::to_vec(&doc, Encoding::LittleEndian).unwrap();
    assert_eq!(
        crate::from_value::<Wrap<Vec<i8>>>(doc.clone()).unwrap().v,
        [1, -2]
    );
    assert_eq!(
        crate::from_value::<Wrap<Vec<u8>>>(doc.clone()).unwrap().v,
        [1, 254]
    );
    assert_eq!(
        nbt::serde::from_value_ref::<Wrap<Vec<i8>>>(&doc).unwrap().v,
        [1, -2]
    );
    assert_eq!(
        nbt::serde::from_value_ref::<Wrap<(i8, u8)>>(&doc)
            .unwrap()
            .v,
        (1, 254)
    );
    assert_eq!(
        nbt::serde::from_slice::<Wrap<Vec<i8>>>(&bytes, Encoding::LittleEndian)
            .unwrap()
            .v,
        [1, -2]
    );
    assert_eq!(
        nbt::serde::from_slice::<Wrap<[u8; 2]>>(&bytes, Encoding::LittleEndian)
            .unwrap()
            .v,
        [1, 254]
    );
    #[cfg(feature = "snbt")]
    assert_eq!(
        nbt::serde::snbt::from_str::<Vec<i8>>("[1b, 2b]").unwrap(),
        [1, 2]
    );
}

#[test]
fn sequences_are_strict() {
    let cases: [(Value, &str); 4] = [
        (Value::IntArray(vec![1]), "Vec<i32>"),
        (Value::List(List::Int(vec![1])), "IntArray"),
        (Value::ByteArray(vec![1]), "Vec<i32>"),
        (Value::ByteArray(vec![1]), "Vec<bool>"),
    ];
    for (value, target) in cases {
        let doc = Value::from(compound! { "v" => value.clone() });
        let err = match target {
            "Vec<i32>" => crate::from_value::<Wrap<Vec<i32>>>(doc.clone()).map(drop),
            "Vec<bool>" => crate::from_value::<Wrap<Vec<bool>>>(doc.clone()).map(drop),
            _ => crate::from_value::<Wrap<IntArray>>(doc.clone()).map(drop),
        }
        .unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
            "{target}: {err}"
        );
        let bytes = nbt::to_vec(&doc, Encoding::LittleEndian).unwrap();
        let err = match target {
            "Vec<i32>" => {
                nbt::serde::from_slice::<Wrap<Vec<i32>>>(&bytes, Encoding::LittleEndian).map(drop)
            }
            "Vec<bool>" => {
                nbt::serde::from_slice::<Wrap<Vec<bool>>>(&bytes, Encoding::LittleEndian).map(drop)
            }
            _ => nbt::serde::from_slice::<Wrap<IntArray>>(&bytes, Encoding::LittleEndian).map(drop),
        }
        .unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
            "{target}: {err}"
        );
        assert!(err.offset().is_some());
    }
    let ok = [
        Value::List(List::End),
        Value::List(List::Compound(vec![])),
        Value::List(List::Int(vec![])),
    ];
    for empty in ok {
        let doc = Value::from(compound! { "v" => empty });
        assert_eq!(
            crate::from_value::<Wrap<Vec<u8>>>(doc.clone()).unwrap().v,
            Vec::<u8>::new()
        );
        assert_eq!(
            crate::from_value::<Wrap<Vec<String>>>(doc.clone())
                .unwrap()
                .v,
            Vec::<String>::new()
        );
        let bytes = nbt::to_vec(&doc, Encoding::BigEndian).unwrap();
        assert!(
            nbt::serde::from_slice::<Wrap<Vec<i32>>>(&bytes, Encoding::BigEndian)
                .unwrap()
                .v
                .is_empty()
        );
    }
    let doc = Value::from(compound! { "v" => List::from(vec![1i32, 2]) });
    let err = crate::from_value::<Wrap<[i32; 3]>>(doc).unwrap_err();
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

#[derive(Deserialize, Debug)]
struct Wrap<T> {
    v: T,
}

#[test]
fn heterogeneous_sequences_fail() {
    #[derive(Serialize)]
    #[serde(untagged)]
    enum Either {
        A(i32),
        B(String),
    }
    let mixed = vec![Either::A(1), Either::B("x".into())];
    for err in [
        nbt::serde::to_value(&mixed).unwrap_err(),
        nbt::serde::to_vec(&mixed, Encoding::LittleEndian).unwrap_err(),
    ] {
        assert!(
            matches!(
                err.kind(),
                ErrorKind::HeterogeneousList {
                    expected: Tag::Int,
                    found: Tag::String,
                    ..
                }
            ),
            "{err}"
        );
    }
}

#[test]
fn roots_match_the_core_codec() {
    for encoding in ENCODINGS {
        let named = Named::new("root", compound! { "a" => 1 });
        let bytes = nbt::to_vec(&named, encoding).unwrap();
        assert_eq!(nbt::serde::to_vec(&named, encoding).unwrap(), bytes);
        let back: Named<Compound> = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert_eq!(
            back,
            nbt::from_slice::<Named<Compound>>(&bytes, encoding).unwrap()
        );
        let back: Option<Named<Value>> = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert!(back.is_some());
        assert_eq!(
            nbt::serde::from_slice::<Option<Value>>(&[0], encoding).unwrap(),
            None
        );
        assert_eq!(
            nbt::serde::to_vec(&Option::<Value>::None, encoding).unwrap(),
            [0]
        );
        let err = nbt::serde::from_slice::<Value>(&[0], encoding).unwrap_err();
        assert!(matches!(err.kind(), ErrorKind::UnexpectedEndTag));
        assert_eq!(err.offset(), Some(1));

        #[derive(Serialize, Deserialize, Debug, PartialEq)]
        struct Doc {
            a: i32,
        }
        let named = Named::new("x", Doc { a: 5 });
        let bytes = nbt::serde::to_vec(&named, encoding).unwrap();
        let back: Named<Doc> = nbt::serde::from_slice(&bytes, encoding).unwrap();
        let name = if encoding == Encoding::NetworkBigEndian {
            ""
        } else {
            "x"
        };
        assert_eq!(back, Named::new(name, Doc { a: 5 }));
    }
}

#[test]
fn a_named_away_from_the_binary_root_is_unsupported() {
    #[derive(Serialize, Deserialize, Debug)]
    struct Outer {
        inner: Named<i32>,
    }
    let named = |err: nbt::Error| {
        matches!(
            err.kind(),
            ErrorKind::Unsupported {
                type_name: "Named",
                ..
            }
        )
    };
    let outer = Outer {
        inner: Named::new("n", 5),
    };
    let doc = Value::from(compound! { "inner" => compound! { "name" => "n", "value" => 5 } });
    for encoding in ENCODINGS {
        assert!(named(nbt::serde::to_vec(&outer, encoding).unwrap_err()));
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        assert!(named(
            nbt::serde::from_slice::<Outer>(&bytes, encoding).unwrap_err()
        ));
    }
    assert!(named(nbt::serde::to_value(&outer).unwrap_err()));
    assert!(named(
        nbt::serde::to_value(&Named::new("n", 1)).unwrap_err()
    ));
    assert!(named(crate::from_value::<Outer>(doc.clone()).unwrap_err()));
    assert!(named(
        nbt::serde::from_value_ref::<Named<i32>>(doc.get("inner").unwrap()).unwrap_err()
    ));
    #[cfg(feature = "snbt")]
    assert!(named(
        nbt::serde::snbt::to_string(&Named::new("n", 1)).unwrap_err()
    ));
}

#[test]
fn a_named_from_another_format_holds_each_field_once() {
    let read = serde_json::from_str::<Named<i32>>;
    assert_eq!(
        read(r#"{"name": "n", "extra": [], "value": 1}"#).unwrap(),
        Named::new("n", 1)
    );
    for (json, reason) in [
        (
            r#"{"name": "n", "value": 1, "value": 2}"#,
            "duplicate field `value`",
        ),
        (
            r#"{"name": "n", "name": "m", "value": 1}"#,
            "duplicate field `name`",
        ),
        (r#"{"name": "n"}"#, "missing field `value`"),
        (r#"{"value": 1}"#, "missing field `name`"),
    ] {
        let err = read(json).unwrap_err().to_string();
        assert!(err.contains(reason), "{err}");
    }
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_round_trips() {
    let player = player();
    let text = nbt::serde::snbt::to_string(&player).unwrap();
    assert_eq!(nbt::serde::snbt::from_str::<Player>(&text).unwrap(), player);
    let value = nbt::serde::to_value(&player).unwrap();
    assert_eq!(text, nbt::snbt::to_string(&value).unwrap());
    assert_eq!(
        nbt::serde::snbt::to_string_pretty(&player).unwrap(),
        nbt::snbt::to_string_pretty(&value).unwrap()
    );
    let parsed: Value = nbt::serde::snbt::from_str("{a: [I; 1, 2], b: []}").unwrap();
    assert_eq!(
        parsed,
        nbt::snbt::from_str::<Value>("{a: [I; 1, 2], b: []}").unwrap()
    );
}

#[test]
fn unknown_fields_are_skipped_or_denied() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Small {
        a: i32,
    }
    #[derive(Deserialize, Debug)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Strict {
        a: i32,
    }
    let doc = Value::from(compound! {
        "skip" => compound! { "deep" => List::from(vec![compound! { "x" => "y" }]) },
        "a" => 7,
        "empty" => List::End,
        "arr" => Value::LongArray(vec![1, 2]),
    });
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        assert_eq!(
            nbt::serde::from_slice::<Small>(&bytes, encoding).unwrap(),
            Small { a: 7 }
        );
        let err = nbt::serde::from_slice::<Strict>(&bytes, encoding).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::UnknownField { field, container: Some("Strict"), .. } if field == "skip"),
            "{err}"
        );
        let err = nbt::serde::from_slice::<Small>(
            &nbt::to_vec(&Compound::new(), encoding).unwrap(),
            encoding,
        )
        .unwrap_err();
        assert!(
            matches!(
                err.kind(),
                ErrorKind::MissingField {
                    field: "a",
                    container: Some("Small"),
                    ..
                }
            ),
            "{err}"
        );
    }
}

#[test]
fn self_describing_input_works() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(untagged)]
    enum Any {
        Num(i32),
        Text(String),
    }
    #[derive(Deserialize, Debug, PartialEq)]
    struct Flat {
        a: i32,
        #[serde(flatten)]
        rest: BTreeMap<String, Value>,
    }
    #[derive(Deserialize, Debug, PartialEq)]
    struct Untagged {
        x: Any,
        y: Any,
    }
    let doc = Value::from(compound! { "a" => 1, "b" => 2i8, "c" => "s", "x" => 5, "y" => "t" });
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        let flat: Flat = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert_eq!(flat.rest.get("b"), Some(&Value::Byte(2)));
        assert_eq!(flat.rest.get("c"), Some(&Value::String("s".into())));
        let u: Untagged = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert_eq!(
            u,
            Untagged {
                x: Any::Num(5),
                y: Any::Text("t".into())
            }
        );
    }
}

#[test]
fn newtype_variants_holding_none_are_rejected() {
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    enum Slot {
        Item(Option<i32>),
    }
    let unsupported = |kind: &ErrorKind| matches!(kind, ErrorKind::Unsupported { .. });
    for encoding in ENCODINGS {
        let err = nbt::serde::to_vec(&Slot::Item(None), encoding).unwrap_err();
        assert!(unsupported(err.kind()), "{err}");
        let bytes = nbt::serde::to_vec(&Slot::Item(Some(3)), encoding).unwrap();
        assert_eq!(
            nbt::serde::from_slice::<Slot>(&bytes, encoding).unwrap(),
            Slot::Item(Some(3))
        );
    }
    let err = nbt::serde::to_value(&Slot::Item(None)).unwrap_err();
    assert!(unsupported(err.kind()), "{err}");
    let tree = nbt::serde::to_value(&Slot::Item(Some(3))).unwrap();
    assert_eq!(
        crate::from_value::<Slot>(tree).unwrap(),
        Slot::Item(Some(3))
    );
}

#[test]
fn an_absent_root_is_an_option_of_named_not_a_named_option() {
    for encoding in ENCODINGS {
        let none: Option<Named<i32>> = None;
        let bytes = nbt::serde::to_vec(&none, encoding).unwrap();
        assert_eq!(bytes, [0]);
        let back: Option<Named<i32>> = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert!(back.is_none());
        assert!(nbt::serde::from_slice::<Named<Option<i32>>>(&bytes, encoding).is_err());
        let named = Named::new("x", None::<i32>);
        let err = nbt::serde::to_vec(&named, encoding).unwrap_err();
        assert!(matches!(err.kind(), ErrorKind::Unsupported { .. }), "{err}");
    }
}

struct Unsized<T>(Vec<T>);

impl<T: Serialize> Serialize for Unsized<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = s.serialize_seq(None)?;
        for x in &self.0 {
            seq.serialize_element(x)?;
        }
        seq.end()
    }
}

#[test]
fn sequences_of_unknown_length_match_the_core_codec() {
    for encoding in ENCODINGS {
        let lists = Unsized(vec![
            Unsized(vec![]),
            Unsized((0..200).collect::<Vec<i32>>()),
            Unsized(vec![]),
        ]);
        let bytes = nbt::serde::to_vec(&lists, encoding).unwrap();
        let core = nbt::from_slice::<Value>(&bytes, encoding).unwrap();
        assert_eq!(nbt::to_vec(&core, encoding).unwrap(), bytes, "{encoding:?}");
        let back: Vec<Vec<i32>> = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back[1].len(), 200);

        let bytes = nbt::serde::to_vec(&Unsized(vec![7u8; 300]), encoding).unwrap();
        assert_eq!(
            nbt::from_slice::<Value>(&bytes, encoding).unwrap(),
            Value::ByteArray(vec![7; 300])
        );

        let nested = Unsized(vec![
            Unsized(vec![Unsized(Vec::<u8>::new())]),
            Unsized(vec![Unsized(vec![1u8; 130])]),
        ]);
        let bytes = nbt::serde::to_vec(&nested, encoding).unwrap();
        let back: Vec<Vec<Vec<u8>>> = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back[1][0].len(), 130);
    }
}

#[test]
fn tuples_are_lists_of_one_tag() {
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(&(1i32, 2i32), encoding).unwrap();
        assert_eq!(
            nbt::from_slice::<Value>(&bytes, encoding).unwrap(),
            Value::List(List::Int(vec![1, 2]))
        );
        let err = nbt::serde::to_vec(&("a".to_owned(), 1i32), encoding).unwrap_err();
        assert!(
            matches!(
                err.kind(),
                ErrorKind::HeterogeneousList {
                    expected: Tag::String,
                    found: Tag::Int,
                    ..
                }
            ),
            "{err}"
        );
    }
}

#[test]
fn tuples_and_tuple_structs_read_either_form() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Pos(f64, f64, f64);

    let list = Value::from(compound! { "v" => List::Double(vec![1.0, 64.0, -2.5]) });
    let entries = Value::from(compound! { "v" => compound! { "0" => "a", "1" => 7 } });
    let pos = Pos(1.0, 64.0, -2.5);
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&list, encoding).unwrap();
        let back = nbt::serde::from_slice::<Wrap<Pos>>(&bytes, encoding).unwrap();
        assert_eq!(back.v, pos);
        let bytes = nbt::to_vec(&entries, encoding).unwrap();
        let back = nbt::serde::from_slice::<Wrap<(String, i32)>>(&bytes, encoding).unwrap();
        assert_eq!(back.v, ("a".to_string(), 7));
        let short = nbt::serde::from_slice::<Wrap<(String, i32, i8)>>(&bytes, encoding);
        assert!(short.is_err());
    }
    assert_eq!(crate::from_value::<Wrap<Pos>>(list.clone()).unwrap().v, pos);
    assert_eq!(
        nbt::serde::from_value_ref::<Wrap<Pos>>(&list).unwrap().v,
        pos
    );
    assert_eq!(
        crate::from_value::<Wrap<(String, i32)>>(entries.clone())
            .unwrap()
            .v,
        ("a".to_string(), 7)
    );
    assert_eq!(
        nbt::serde::from_value_ref::<Wrap<(&str, i32)>>(&entries)
            .unwrap()
            .v,
        ("a", 7)
    );
    let long = Value::from(compound! { "v" => List::Double(vec![1.0, 2.0]) });
    assert!(matches!(
        crate::from_value::<Wrap<Pos>>(long).unwrap_err().kind(),
        ErrorKind::LengthMismatch {
            expected: 3,
            found: 2,
            ..
        }
    ));
}

#[test]
fn tuple_structs_with_missing_options_round_trip() {
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Inner(Option<i32>);
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Mixed(Option<i32>, i32, Option<String>, Inner, Option<i8>);

    for value in [
        Mixed(None, 1, None, Inner(None), None),
        Mixed(Some(2), 1, None, Inner(Some(3)), None),
        Mixed(None, 1, Some("a".into()), Inner(None), Some(4)),
    ] {
        let tree = nbt::serde::to_value(&value).unwrap();
        assert_eq!(crate::from_value::<Mixed>(tree).unwrap(), value);
        for encoding in ENCODINGS {
            let bytes = nbt::serde::to_vec(&value, encoding).unwrap();
            let back = nbt::serde::from_slice::<Mixed>(&bytes, encoding).unwrap();
            assert_eq!(back, value);
            let options = DecodeOptions::new().with_allow_duplicate_keys(true);
            let back = nbt::serde::from_slice_with::<Mixed>(&bytes, encoding, &options).unwrap();
            assert_eq!(back, value);
        }
    }
}

#[test]
fn tuple_structs_reject_missing_and_misplaced_elements() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Pair(Option<i32>, i32);

    fn decode(map: nbt::Compound) -> Result<Pair, String> {
        let from_tree = crate::from_value::<Pair>(map.clone().into()).map_err(|e| e.to_string());
        for encoding in ENCODINGS {
            let bytes = nbt::to_vec(&map, encoding).unwrap();
            let from_bytes = nbt::serde::from_slice::<Pair>(&bytes, encoding);
            assert_eq!(from_bytes.is_ok(), from_tree.is_ok());
        }
        from_tree
    }

    assert_eq!(decode(compound! { "1" => 5 }), Ok(Pair(None, 5)));
    assert_eq!(
        decode(compound! { "0" => 4, "1" => 5, "2" => 6, "x" => 7 }),
        Ok(Pair(Some(4), 5))
    );
    for map in [
        compound! {},
        compound! { "0" => 4 },
        compound! { "0" => 4, "2" => 5 },
        compound! { "1" => 5, "0" => 4 },
        compound! { "+1" => 5 },
    ] {
        assert!(decode(map.clone()).is_err(), "{map:?}");
    }
}

#[test]
fn map_keys_use_the_text_form_of_a_type() {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    let map = BTreeMap::from([
        (IpAddr::from(Ipv4Addr::LOCALHOST), 1),
        (IpAddr::from(Ipv6Addr::LOCALHOST), 2),
    ]);
    let tree = nbt::serde::to_value(&map).unwrap();
    assert_eq!(
        tree,
        Value::from(compound! { "127.0.0.1" => 1, "::1" => 2 })
    );
    assert_eq!(crate::from_value::<BTreeMap<_, _>>(tree).unwrap(), map);
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(&map, encoding).unwrap();
        let back: BTreeMap<IpAddr, i32> = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back, map);
    }
}

#[test]
fn enums_are_map_keys_by_their_variant_name() {
    #[derive(Serialize, Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum Slot {
        Head,
        ALongNameThatDoesNotFitInline,
    }
    let map = BTreeMap::from([(Slot::Head, 1), (Slot::ALongNameThatDoesNotFitInline, 2)]);
    let tree = nbt::serde::to_value(&map).unwrap();
    assert_eq!(
        tree,
        Value::from(compound! { "Head" => 1, "ALongNameThatDoesNotFitInline" => 2 })
    );
    assert_eq!(crate::from_value::<BTreeMap<_, _>>(tree).unwrap(), map);
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(&map, encoding).unwrap();
        let back: BTreeMap<Slot, i32> = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back, map);
        let back: BTreeMap<Slot, i32> =
            nbt::serde::from_reader(bytes.as_slice(), encoding).unwrap();
        assert_eq!(back, map);
    }
}

#[test]
fn containers_a_visitor_leaves_early_are_read_to_their_end() {
    use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

    #[derive(Debug, PartialEq)]
    struct First(i32);

    impl<'de> Deserialize<'de> for First {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct Take;

            impl<'de> Visitor<'de> for Take {
                type Value = First;

                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("a container")
                }

                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<First, A::Error> {
                    Ok(First(seq.next_element()?.unwrap()))
                }

                fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<First, A::Error> {
                    let (_, value) = map.next_entry::<IgnoredAny, i32>()?.unwrap();
                    Ok(First(value))
                }
            }

            d.deserialize_any(Take)
        }
    }

    #[derive(Deserialize, Debug, PartialEq)]
    struct Doc {
        first: First,
        after: String,
    }

    for container in [
        Value::from(List::from(vec![1, 2, 3])),
        Value::IntArray(vec![1, 2, 3]),
        Value::from(compound! { "a" => 1, "b" => "x", "c" => compound! { "d" => 2 } }),
    ] {
        let doc = Value::from(compound! { "first" => container, "after" => "end" });
        let expected = Doc {
            first: First(1),
            after: "end".into(),
        };
        for encoding in ENCODINGS {
            let bytes = nbt::to_vec(&doc, encoding).unwrap();
            assert_eq!(
                nbt::serde::from_slice::<Doc>(&bytes, encoding).unwrap(),
                expected
            );
        }
        assert_eq!(crate::from_value::<Doc>(doc).unwrap(), expected);
    }
}

#[test]
fn to_value_handles_large_maps_of_none() {
    let mut map: BTreeMap<String, Option<i32>> =
        (0..100_000).map(|i| (i.to_string(), None)).collect();
    map.insert("some".into(), Some(1));
    let tree = nbt::serde::to_value(&map).unwrap();
    assert_eq!(tree, Value::from(compound! { "some" => 1 }));
}

#[test]
fn bstring_fields_are_written_as_bytes_and_read_from_both_forms() {
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Raw {
        name: nbt::BString,
    }
    let raw = Raw { name: "hi".into() };
    let value = nbt::serde::to_value(&raw).unwrap();
    assert_eq!(value.get("name"), Some(&Value::ByteArray(b"hi".to_vec())));
    assert_eq!(nbt::serde::from_value::<Raw>(value).unwrap(), raw);
    let text = Value::from(compound! { "name" => "hi" });
    assert_eq!(nbt::serde::from_value::<Raw>(text).unwrap(), raw);
}
