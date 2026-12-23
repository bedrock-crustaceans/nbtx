use crate::support::hex;
use bstr::BString;
#[cfg(feature = "facet")]
use facet::Facet;
use nbt::{Compound, Encoding, ErrorKind, List, Tag, Value, from_reader, to_vec};

fn map(entries: &[(&str, Value)]) -> Compound {
    entries
        .iter()
        .map(|(k, v)| (BString::from(*k), v.clone()))
        .collect()
}

#[cfg(any(feature = "facet", feature = "snbt"))]
fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.as_compound().unwrap().get(key).unwrap()
}

#[track_caller]
fn assert_vector(label: &str, value: &Value, be: &str, le: &str, var: &str) {
    let cases: [(&str, Vec<u8>, Vec<u8>); 3] = [
        (
            "BigEndian",
            to_vec(value, Encoding::BigEndian).unwrap(),
            hex(be),
        ),
        (
            "LittleEndian",
            to_vec(value, Encoding::LittleEndian).unwrap(),
            hex(le),
        ),
        (
            "VarintEndian",
            to_vec(value, Encoding::NetworkLittleEndian).unwrap(),
            hex(var),
        ),
    ];
    for (variant, got, want) in cases {
        assert_eq!(
            got,
            want,
            "\n{label} / {variant}: encode mismatch\n  got  = {}\n  want = {}",
            got.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            want.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        );
    }

    let rt_be: Value = from_reader(&mut hex(be).as_slice(), Encoding::BigEndian).unwrap();
    let rt_le: Value = from_reader(&mut hex(le).as_slice(), Encoding::LittleEndian).unwrap();
    let rt_var: Value =
        from_reader(&mut hex(var).as_slice(), Encoding::NetworkLittleEndian).unwrap();
    for (variant, rt) in [
        ("BigEndian", rt_be),
        ("LittleEndian", rt_le),
        ("VarintEndian", rt_var),
    ] {
        assert_eq!(&rt, value, "{label} / {variant}: decode mismatch");
    }
}

#[test]
fn list_of_shorts_hand_assembled() {
    assert_vector(
        "List<Short>[1,-1]",
        &Value::List(List::Short(vec![1, -1])),
        "09 00 00 02 00 00 00 02 00 01 ff ff",
        "09 00 00 02 02 00 00 00 01 00 ff ff",
        "09 00 02 04 01 00 ff ff",
    );
}

#[test]
fn list_of_strings_hand_assembled() {
    assert_vector(
        "List<String>[\"a\",\"\",\"bb\"]",
        &Value::List(List::String(vec![
            BString::from("a"),
            BString::from(""),
            BString::from("bb"),
        ])),
        "09 00 00 08 00 00 00 03 00 01 61 00 00 00 02 62 62",
        "09 00 00 08 03 00 00 00 01 00 61 00 00 02 00 62 62",
        "09 00 08 06 01 61 00 02 62 62",
    );
}

#[test]
fn list_of_byte_arrays_hand_assembled() {
    assert_vector(
        "List<ByteArray>[[1,2],[]]",
        &Value::List(List::ByteArray(vec![vec![1, 2], vec![]])),
        "09 00 00 07 00 00 00 02 00 00 00 02 01 02 00 00 00 00",
        "09 00 00 07 02 00 00 00 02 00 00 00 01 02 00 00 00 00",
        "09 00 07 04 04 01 02 00",
    );
}

#[test]
fn list_of_int_arrays_hand_assembled() {
    assert_vector(
        "List<IntArray>[[1,-1],[]]",
        &Value::List(List::IntArray(vec![vec![1, -1], vec![]])),
        "09 00 00 0b 00 00 00 02 00 00 00 02 00 00 00 01 ff ff ff ff 00 00 00 00",
        "09 00 00 0b 02 00 00 00 02 00 00 00 01 00 00 00 ff ff ff ff 00 00 00 00",
        "09 00 0b 04 04 02 01 00",
    );
}

#[test]
fn list_of_long_arrays_hand_assembled() {
    assert_vector(
        "List<LongArray>[[1],[]]",
        &Value::List(List::LongArray(vec![vec![1], vec![]])),
        "09 00 00 0c 00 00 00 02 00 00 00 01 00 00 00 00 00 00 00 01 00 00 00 00",
        "09 00 00 0c 02 00 00 00 01 00 00 00 01 00 00 00 00 00 00 00 00 00 00 00",
        "09 00 0c 04 02 02 00",
    );
}

#[test]
fn list_of_lists_of_int_hand_assembled() {
    assert_vector(
        "List<List<Int>>[[1,2],[]]",
        &Value::List(List::List(vec![List::Int(vec![1, 2]), List::End])),
        "09 00 00 09 00 00 00 02 03 00 00 00 02 00 00 00 01 00 00 00 02 00 00 00 00 00",
        "09 00 00 09 02 00 00 00 03 02 00 00 00 01 00 00 00 02 00 00 00 00 00 00 00 00",
        "09 00 09 04 03 04 02 04 00 00",
    );
}

#[test]
fn list_of_compounds_hand_assembled() {
    assert_vector(
        "List<Compound>[{a:1b},{}]",
        &Value::List(List::Compound(vec![
            map(&[("a", Value::Byte(1))]),
            map(&[]),
        ])),
        "09 00 00 0a 00 00 00 02 01 00 01 61 01 00 00",
        "09 00 00 0a 02 00 00 00 01 01 00 61 01 00 00",
        "09 00 0a 04 01 01 61 01 00 00",
    );
}

fn all_field_types() -> [(u8, Tag); 13] {
    [
        (0, Tag::End),
        (1, Tag::Byte),
        (2, Tag::Short),
        (3, Tag::Int),
        (4, Tag::Long),
        (5, Tag::Float),
        (6, Tag::Double),
        (7, Tag::ByteArray),
        (8, Tag::String),
        (9, Tag::List),
        (10, Tag::Compound),
        (11, Tag::IntArray),
        (12, Tag::LongArray),
    ]
}

#[test]
fn every_empty_typed_list_round_trips_with_its_element_type_byte() {
    for (byte, ft) in all_field_types() {
        let list = List::empty(ft);
        let value = Value::List(list.clone());

        let be = to_vec(&value, Encoding::BigEndian).unwrap();
        let le = to_vec(&value, Encoding::LittleEndian).unwrap();
        let var = to_vec(&value, Encoding::NetworkLittleEndian).unwrap();

        assert_eq!(
            be,
            vec![9, 0, 0, byte, 0, 0, 0, 0],
            "elem type {byte}: BE bytes"
        );
        assert_eq!(
            le,
            vec![9, 0, 0, byte, 0, 0, 0, 0],
            "elem type {byte}: LE bytes"
        );
        assert_eq!(var, vec![9, 0, byte, 0], "elem type {byte}: varint bytes");

        for (variant, rt) in [
            (
                "BigEndian",
                from_reader::<Value>(&mut be.as_slice(), Encoding::BigEndian).unwrap(),
            ),
            (
                "LittleEndian",
                from_reader::<Value>(&mut le.as_slice(), Encoding::LittleEndian).unwrap(),
            ),
            (
                "VarintEndian",
                from_reader::<Value>(&mut var.as_slice(), Encoding::NetworkLittleEndian).unwrap(),
            ),
        ] {
            assert_eq!(rt, value, "elem type {byte} / {variant}: decode mismatch");
            assert_eq!(
                rt.as_list().unwrap().element_tag(),
                ft,
                "elem type {byte} / {variant}: element type lost"
            );
        }
    }
}

#[test]
fn end_and_empty_byte_list_are_neither_equal_nor_byte_identical() {
    assert_ne!(List::End, List::Byte(vec![]));
    let end_bytes = to_vec(&Value::List(List::End), Encoding::BigEndian).unwrap();
    let byte_bytes = to_vec(&Value::List(List::Byte(vec![])), Encoding::BigEndian).unwrap();
    assert_ne!(end_bytes, byte_bytes);
}

#[test]
fn non_empty_tag_end_list_is_rejected_as_unexpected_end_in_every_variant() {
    let be = hex("09 00 00 00 00 00 00 01");
    let le = hex("09 00 00 00 01 00 00 00");
    let var = hex("09 00 00 02");

    for (variant, bytes) in [("BigEndian", &be), ("LittleEndian", &le), ("Varint", &var)] {
        let err = match variant {
            "BigEndian" => {
                from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian).unwrap_err()
            }
            "LittleEndian" => {
                from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap_err()
            }
            _ => from_reader::<Value>(&mut bytes.as_slice(), Encoding::NetworkLittleEndian)
                .unwrap_err(),
        };
        assert!(
            matches!(err.kind(), ErrorKind::UnexpectedEndTag),
            "{variant}: expected UnexpectedEndTag, got {err}"
        );
    }
}

#[cfg(feature = "facet")]
#[test]
fn non_empty_tag_end_list_is_unexpected_end_for_every_target_type() {
    let be = hex("09 00 00 00 00 00 00 01");
    let le = hex("09 00 00 00 01 00 00 00");
    let var = hex("09 00 00 02");
    use nbt::facet::from_reader as typed;

    macro_rules! check {
        ($read:ident, $target:ty) => {
            for (variant, err) in [
                (
                    "BigEndian",
                    $read::<$target>(&mut be.as_slice(), Encoding::BigEndian).unwrap_err(),
                ),
                (
                    "LittleEndian",
                    $read::<$target>(&mut le.as_slice(), Encoding::LittleEndian).unwrap_err(),
                ),
                (
                    "Varint",
                    $read::<$target>(&mut var.as_slice(), Encoding::NetworkLittleEndian)
                        .unwrap_err(),
                ),
            ] {
                assert!(
                    matches!(err.kind(), ErrorKind::UnexpectedEndTag),
                    "{}/{variant}: expected UnexpectedEndTag, got {err}",
                    stringify!($target)
                );
            }
        };
    }

    check!(typed, Vec<i8>);
    check!(typed, Vec<String>);
    check!(typed, Vec<Value>);
    check!(typed, List);
    check!(typed, Value);
    check!(from_reader, List);
    check!(from_reader, Value);
}

#[test]
fn empty_tag_end_list_decodes_to_end() {
    let be = hex("09 00 00 00 00 00 00 00");
    let v: Value = from_reader(&mut be.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(v, Value::List(List::End));
}

#[test]
fn negative_length_list_of_int_is_rejected_not_panicking() {
    let be = hex("09 00 00 03 ff ff ff ff");
    let le = hex("09 00 00 03 ff ff ff ff");
    let var = hex("09 00 03 01");

    assert!(from_reader::<Value>(&mut be.as_slice(), Encoding::BigEndian).is_err());
    assert!(from_reader::<Value>(&mut le.as_slice(), Encoding::LittleEndian).is_err());
    assert!(from_reader::<Value>(&mut var.as_slice(), Encoding::NetworkLittleEndian).is_err());
}

#[test]
fn negative_length_list_of_end_is_rejected_not_panicking() {
    let be = hex("09 00 00 00 ff ff ff ff");
    let le = hex("09 00 00 00 ff ff ff ff");
    let var = hex("09 00 00 01");

    assert!(from_reader::<Value>(&mut be.as_slice(), Encoding::BigEndian).is_err());
    assert!(from_reader::<Value>(&mut le.as_slice(), Encoding::LittleEndian).is_err());
    assert!(from_reader::<Value>(&mut var.as_slice(), Encoding::NetworkLittleEndian).is_err());
}

#[test]
fn huge_positive_length_with_truncated_body_errs_quickly() {
    let be = hex("09 00 00 03 7f ff ff ff");
    let le = hex("09 00 00 03 ff ff ff 7f");
    let var = hex("09 00 03 fe ff ff ff 0f");

    assert!(from_reader::<Value>(&mut be.as_slice(), Encoding::BigEndian).is_err());
    assert!(from_reader::<Value>(&mut le.as_slice(), Encoding::LittleEndian).is_err());
    assert!(from_reader::<Value>(&mut var.as_slice(), Encoding::NetworkLittleEndian).is_err());
}

#[test]
fn out_of_range_element_type_is_type_out_of_range_in_every_variant() {
    for bad in [13u8, 255u8] {
        for len in [0u32, 1u32] {
            let mut be = vec![9u8, 0, 0, bad];
            be.extend_from_slice(&len.to_be_bytes());
            let mut le = vec![9u8, 0, 0, bad];
            le.extend_from_slice(&len.to_le_bytes());
            let mut var = vec![9u8, 0, bad];
            var.push(if len == 0 { 0x00 } else { 0x02 });

            let be_err = from_reader::<Value>(&mut be.as_slice(), Encoding::BigEndian).unwrap_err();
            let le_err =
                from_reader::<Value>(&mut le.as_slice(), Encoding::LittleEndian).unwrap_err();
            let var_err = from_reader::<Value>(&mut var.as_slice(), Encoding::NetworkLittleEndian)
                .unwrap_err();
            for (variant, err) in [("BE", be_err), ("LE", le_err), ("Varint", var_err)] {
                assert!(
                    matches!(err.kind(), ErrorKind::InvalidTag { .. }),
                    "elem={bad} len={len} {variant}: expected InvalidTag, got {err}"
                );
            }
        }
    }
}

fn nested_int_list(n: usize) -> List {
    let mut v = List::Int(vec![42]);
    for _ in 1..n {
        v = List::List(vec![v]);
    }
    v
}

fn nested_int_list_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![9u8, 0, 0];
    for _ in 1..n {
        buf.push(9);
        buf.extend_from_slice(&1i32.to_be_bytes());
    }
    buf.push(3);
    buf.extend_from_slice(&1i32.to_be_bytes());
    buf.extend_from_slice(&42i32.to_be_bytes());
    buf
}

fn alt_list_compound_chain(n: usize) -> Value {
    fn build(remaining: usize, is_list: bool) -> Value {
        if remaining == 0 {
            return Value::Byte(42);
        }
        if is_list {
            Value::List(List::try_from(vec![build(remaining - 1, false)]).unwrap())
        } else {
            Value::Compound(map(&[("a", build(remaining - 1, true))]))
        }
    }
    build(n, true)
}

#[test]
fn nested_list_depth_boundary_matches_max_depth_on_write_and_read() {
    let at_limit = Value::List(nested_int_list(nbt::DecodeOptions::DEFAULT_MAX_DEPTH));
    let over_limit = Value::List(nested_int_list(nbt::DecodeOptions::DEFAULT_MAX_DEPTH + 1));

    let bytes = to_vec(&at_limit, Encoding::BigEndian)
        .expect("DecodeOptions::DEFAULT_MAX_DEPTH nested lists must still encode");
    assert_eq!(
        bytes,
        nested_int_list_bytes(nbt::DecodeOptions::DEFAULT_MAX_DEPTH)
    );
    assert!(
        matches!(
            to_vec(&over_limit, Encoding::BigEndian).map_err(nbt::Error::into_kind),
            Err(ErrorKind::MaxDepthExceeded { .. })
        ),
        "one list past DecodeOptions::DEFAULT_MAX_DEPTH must be refused on write"
    );

    let at_limit_bytes = nested_int_list_bytes(nbt::DecodeOptions::DEFAULT_MAX_DEPTH);
    assert_eq!(
        from_reader::<Value>(&mut at_limit_bytes.as_slice(), Encoding::BigEndian).unwrap(),
        at_limit,
        "a document exactly at DecodeOptions::DEFAULT_MAX_DEPTH must still decode"
    );
    let over_limit_bytes = nested_int_list_bytes(nbt::DecodeOptions::DEFAULT_MAX_DEPTH + 1);
    assert!(
        matches!(
            from_reader::<Value>(&mut over_limit_bytes.as_slice(), Encoding::BigEndian)
                .map_err(nbt::Error::into_kind),
            Err(ErrorKind::MaxDepthExceeded { .. })
        ),
        "one container past DecodeOptions::DEFAULT_MAX_DEPTH must be refused on read"
    );
}

#[test]
fn alternating_list_compound_depth_boundary_matches_max_depth() {
    let at_limit = alt_list_compound_chain(nbt::DecodeOptions::DEFAULT_MAX_DEPTH);
    let over_limit = alt_list_compound_chain(nbt::DecodeOptions::DEFAULT_MAX_DEPTH + 1);

    let bytes = to_vec(&at_limit, Encoding::BigEndian).expect(
        "DecodeOptions::DEFAULT_MAX_DEPTH alternating List/Compound containers must still encode",
    );
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(
        back, at_limit,
        "a document exactly at DecodeOptions::DEFAULT_MAX_DEPTH must round-trip"
    );

    assert!(
        matches!(
            to_vec(&over_limit, Encoding::BigEndian).map_err(nbt::Error::into_kind),
            Err(ErrorKind::MaxDepthExceeded { .. })
        ),
        "one alternating container past DecodeOptions::DEFAULT_MAX_DEPTH must be refused on write"
    );
}

#[cfg(feature = "facet")]
#[derive(Facet, Debug, Clone, PartialEq)]
struct WithLists {
    single: List,
    many: Vec<List>,
    optional: Option<List>,
}

#[cfg(feature = "facet")]
#[test]
fn value_list_vec_and_option_fields_round_trip_through_binary_snbt_and_value() {
    let cases = [
        WithLists {
            single: List::Int(vec![1, 2, 3]),
            many: vec![
                List::Byte(vec![1]),
                List::String(vec![BString::from("x")]),
                List::End,
            ],
            optional: Some(List::Compound(vec![map(&[("a", Value::Byte(1))])])),
        },
        WithLists {
            single: List::End,
            many: vec![],
            optional: None,
        },
    ];

    for s in &cases {
        for encoding in [
            Encoding::BigEndian,
            Encoding::LittleEndian,
            Encoding::NetworkLittleEndian,
        ] {
            let bytes = nbt::facet::to_vec(s, encoding).unwrap();
            let back: WithLists = nbt::facet::from_reader(&mut bytes.as_slice(), encoding).unwrap();
            assert_eq!(&back, s, "{encoding:?} round-trip");
        }

        #[cfg(feature = "snbt")]
        {
            let text = nbt::facet::snbt::to_string(s).unwrap();
            let back: WithLists = nbt::facet::snbt::from_str(&text).unwrap();
            assert_eq!(&back, s, "SNBT round-trip");
        }

        let value = nbt::facet::to_value(s).unwrap();
        let back: WithLists = nbt::facet::from_value(value).unwrap();
        assert_eq!(&back, s, "to_value/from_value round-trip");
    }
}

#[cfg(feature = "facet")]
#[test]
fn empty_typed_list_field_survives_binary_but_snbt_loses_the_element_type() {
    #[derive(Facet, Debug, Clone, PartialEq)]
    struct S {
        items: List,
    }
    let s = S {
        items: List::Short(vec![]),
    };

    let bytes = nbt::facet::to_vec(&s, Encoding::BigEndian).unwrap();
    let back: S = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back.items, List::Short(vec![]));
    assert_eq!(back.items.element_tag(), Tag::Short);

    let value = nbt::facet::to_value(&s).unwrap();
    let back: S = nbt::facet::from_value(value).unwrap();
    assert_eq!(back.items, List::Short(vec![]));

    #[cfg(feature = "snbt")]
    {
        let text = nbt::facet::snbt::to_string(&s).unwrap();
        assert_eq!(text, "{items:[]}");
        let back: S = nbt::facet::snbt::from_str(&text).unwrap();
        assert_eq!(
            back.items,
            List::End,
            "SNBT cannot carry an empty list's element type, so it must come back as End"
        );
        assert_ne!(
            back.items, s.items,
            "the SNBT round-trip is lossy for an empty typed list; this must not silently pass"
        );
    }
}

#[cfg(feature = "facet")]
#[derive(Facet, Debug, Clone, PartialEq)]
struct WithDynList {
    items: Vec<Value>,
}

#[cfg(feature = "facet")]
#[test]
fn mixed_vec_value_field_is_rejected_by_every_writer() {
    let s = WithDynList {
        items: vec![Value::Byte(1), Value::Short(2)],
    };
    assert!(matches!(
        nbt::facet::to_vec(&s, Encoding::BigEndian).map_err(nbt::Error::into_kind),
        Err(ErrorKind::HeterogeneousList { .. })
    ));
    assert!(matches!(
        nbt::facet::to_value(&s).map_err(nbt::Error::into_kind),
        Err(ErrorKind::HeterogeneousList { .. })
    ));
    #[cfg(feature = "snbt")]
    assert!(matches!(
        nbt::facet::snbt::to_string(&s).map_err(nbt::Error::into_kind),
        Err(ErrorKind::HeterogeneousList { .. })
    ));
}

#[cfg(feature = "facet")]
#[test]
fn uniform_vec_value_field_round_trips_and_decodes_as_a_typed_list() {
    let s = WithDynList {
        items: vec![Value::Int(1), Value::Int(2)],
    };
    let bytes = nbt::facet::to_vec(&s, Encoding::BigEndian).unwrap();
    let back: WithDynList =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, s);

    let decoded: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(get(&decoded, "items"), &Value::List(List::Int(vec![1, 2])));
}

#[cfg(feature = "snbt")]
mod snbt_lists {
    use super::*;

    #[test]
    fn heterogeneous_list_literals_become_wrapped_compounds() {
        for text in ["{a:[1,2b]}", "{a:[1b,2]}", r#"{a:["a",1]}"#, "{a:[{},[]]}"] {
            let v: Value = nbt::snbt::from_str(text).unwrap();
            let List::Compound(items) = get(&v, "a").as_list().unwrap() else {
                panic!("{text}: expected a compound list, got {v:?}");
            };
            assert_eq!(items.len(), 2, "{text}");
        }
    }

    #[test]
    fn list_of_differently_typed_inner_lists_parses() {
        let v: Value = nbt::snbt::from_str(r#"{a:[[1b],["x"],[]]}"#).unwrap();
        assert_eq!(
            get(&v, "a"),
            &Value::List(List::List(vec![
                List::Byte(vec![1]),
                List::String(vec![BString::from("x")]),
                List::End,
            ]))
        );
    }

    #[test]
    fn list_of_compounds_parses() {
        let v: Value = nbt::snbt::from_str("{a:[{a:1},{}]}").unwrap();
        assert_eq!(
            get(&v, "a"),
            &Value::List(List::Compound(
                vec![map(&[("a", Value::Int(1))]), map(&[]),]
            ))
        );
    }

    #[test]
    fn empty_list_literal_parses_as_end() {
        let v: Value = nbt::snbt::from_str("{a:[]}").unwrap();
        assert_eq!(get(&v, "a"), &Value::List(List::End));
    }

    #[test]
    fn list_of_two_empty_lists_parses_as_list_of_end() {
        let v: Value = nbt::snbt::from_str("{a:[[],[]]}").unwrap();
        assert_eq!(
            get(&v, "a"),
            &Value::List(List::List(vec![List::End, List::End]))
        );
    }

    #[test]
    fn every_variant_renders_its_expected_literal_and_round_trips() {
        let cases: Vec<(List, &str)> = vec![
            (List::Byte(vec![1, 2]), "[1b,2b]"),
            (List::Short(vec![1]), "[1s]"),
            (List::Int(vec![1]), "[1]"),
            (List::Long(vec![1]), "[1L]"),
            (List::Float(vec![1.5]), "[1.5f]"),
            (List::Double(vec![2.5]), "[2.5d]"),
            (
                List::String(vec![BString::from("a"), BString::from("b")]),
                "[a,b]",
            ),
            (List::ByteArray(vec![vec![1], vec![]]), "[[B;1b],[B;]]"),
            (List::IntArray(vec![vec![1], vec![]]), "[[I;1],[I;]]"),
            (List::LongArray(vec![vec![1]]), "[[L;1L]]"),
            (
                List::List(vec![List::Int(vec![1]), List::Int(vec![2])]),
                "[[1],[2]]",
            ),
            (
                List::Compound(vec![map(&[("a", Value::Int(1))]), map(&[])]),
                "[{a:1},{}]",
            ),
            (List::End, "[]"),
        ];
        for (list, expected) in cases {
            let text = nbt::snbt::to_string(&list).unwrap();
            assert_eq!(text, expected, "{list:?} rendered wrong");
            let back: List = nbt::snbt::from_str(&text).unwrap();
            assert_eq!(back, list, "{expected} did not parse back equal");
        }
    }
}

#[test]
fn into_iter_yields_the_right_value_tag_for_every_variant() {
    assert_eq!(
        List::End.into_iter().collect::<Vec<_>>(),
        Vec::<Value>::new()
    );
    assert_eq!(
        List::Byte(vec![1, 2]).into_iter().collect::<Vec<_>>(),
        vec![Value::Byte(1), Value::Byte(2)]
    );
    assert_eq!(
        List::Short(vec![1]).into_iter().collect::<Vec<_>>(),
        vec![Value::Short(1)]
    );
    assert_eq!(
        List::Int(vec![1]).into_iter().collect::<Vec<_>>(),
        vec![Value::Int(1)]
    );
    assert_eq!(
        List::Long(vec![1]).into_iter().collect::<Vec<_>>(),
        vec![Value::Long(1)]
    );
    assert_eq!(
        List::Float(vec![1.5]).into_iter().collect::<Vec<_>>(),
        vec![Value::Float(1.5)]
    );
    assert_eq!(
        List::Double(vec![1.5]).into_iter().collect::<Vec<_>>(),
        vec![Value::Double(1.5)]
    );
    assert_eq!(
        List::ByteArray(vec![vec![1, 2]])
            .into_iter()
            .collect::<Vec<_>>(),
        vec![Value::ByteArray(vec![1, 2])]
    );
    assert_eq!(
        List::String(vec![BString::from("x")])
            .into_iter()
            .collect::<Vec<_>>(),
        vec![Value::String(BString::from("x"))]
    );
    assert_eq!(
        List::List(vec![List::Byte(vec![1])])
            .into_iter()
            .collect::<Vec<_>>(),
        vec![Value::List(List::Byte(vec![1]))]
    );
    assert_eq!(
        List::Compound(vec![map(&[("a", Value::Byte(1))])])
            .into_iter()
            .collect::<Vec<_>>(),
        vec![Value::Compound(map(&[("a", Value::Byte(1))]))]
    );
    assert_eq!(
        List::IntArray(vec![vec![1]])
            .into_iter()
            .collect::<Vec<_>>(),
        vec![Value::IntArray(vec![1])]
    );
    assert_eq!(
        List::LongArray(vec![vec![1]])
            .into_iter()
            .collect::<Vec<_>>(),
        vec![Value::LongArray(vec![1])]
    );
}

#[cfg(feature = "facet")]
#[test]
fn from_value_into_vec_i16_accepts_a_matching_typed_list() {
    let v = Value::List(List::Short(vec![1, 2, 3]));
    let back: Vec<i16> = nbt::facet::from_value(v).unwrap();
    assert_eq!(back, vec![1, 2, 3]);
}

#[cfg(feature = "facet")]
#[test]
fn from_value_into_vec_vec_u8_accepts_a_list_of_byte_arrays() {
    let v = Value::List(List::ByteArray(vec![vec![1, 2], vec![]]));
    let back: Vec<Vec<u8>> = nbt::facet::from_value(v).unwrap();
    assert_eq!(back, vec![vec![1, 2], vec![]]);
}

#[cfg(feature = "facet")]
#[test]
fn from_value_into_vec_i8_rejects_a_list_of_int_as_unexpected_type() {
    let v = Value::List(List::Int(vec![1]));
    let err = nbt::facet::from_value::<Vec<i8>>(v).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
        "expected UnexpectedType, got {err}"
    );
}
