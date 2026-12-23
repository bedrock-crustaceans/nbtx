#![cfg(feature = "snbt")]

#[cfg(feature = "facet")]
use facet::Facet;
#[cfg(feature = "big-endian")]
use nbt::Encoding;
use nbt::{BString, Compound, DecodeOptions, ErrorKind, List, Tag, Value, compound, snbt};

fn roundtrip(v: &Value) -> Value {
    let text = snbt::to_string(v).unwrap();
    let back: Value = snbt::from_str(&text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
    let pretty = snbt::to_string_pretty(v).unwrap();
    let back_pretty: Value = snbt::from_str(&pretty).unwrap_or_else(|e| panic!("{pretty:?}: {e}"));
    assert_eq!(back, back_pretty);
    back
}

#[test]
fn scalars_render_with_their_suffix() {
    for (v, text) in [
        (Value::Byte(-1), "-1b"),
        (Value::Short(300), "300s"),
        (Value::Int(7), "7"),
        (Value::Long(i64::MIN), "-9223372036854775808L"),
        (Value::Float(20.0), "20f"),
        (Value::Float(0.1), "0.1f"),
        (Value::Double(1.5), "1.5d"),
        (Value::Double(-0.0), "-0d"),
        (Value::Double(1e300), "1e300d"),
        (Value::Double(5e-324), "5e-324d"),
        (Value::Double(1e-7), "1e-7d"),
        (Value::Double(123_456.0), "123456d"),
        (Value::Double(1e16), "1e16d"),
    ] {
        assert_eq!(v.to_string(), text);
        assert_eq!(snbt::to_string(&v).unwrap(), text);
    }
}

#[track_caller]
fn not_snbt(v: &Value) -> &'static str {
    let err = snbt::to_string(v).unwrap_err();
    assert!(snbt::to_string_pretty(v).is_err());
    assert_eq!(err.offset(), None);
    match err.kind() {
        ErrorKind::NotSnbt { reason, .. } => {
            assert_eq!(
                err.to_string(),
                format!("cannot be written as SNBT: {reason}")
            );
            reason
        }
        other => panic!("expected NotSnbt, got {other:?}"),
    }
}

#[test]
fn non_finite_floats_display_like_java_and_are_not_snbt() {
    for (v, text) in [
        (Value::Float(f32::NAN), "NaNf"),
        (Value::Float(-f32::NAN), "NaNf"),
        (Value::Double(-f64::NAN), "NaNd"),
        (Value::Double(f64::INFINITY), "Infinityd"),
        (Value::Float(f32::INFINITY), "Infinityf"),
        (Value::Float(f32::NEG_INFINITY), "-Infinityf"),
        (Value::Double(f64::NEG_INFINITY), "-Infinityd"),
    ] {
        assert_eq!(v.to_string(), text);
        assert_eq!(not_snbt(&v), "a float is not finite");
        let back: Value = snbt::from_str(&v.to_string()).unwrap_or(Value::Int(0));
        assert_ne!(back, v, "{text} must not read back as the float");
    }
    let list = Value::List(List::Double(vec![1.0, f64::NAN]));
    assert_eq!(list.to_string(), "[1d,NaNd]");
    assert_eq!(not_snbt(&list), "a float is not finite");
    let nested = Value::from(compound! { "a" => List::Float(vec![f32::INFINITY]) });
    assert_eq!(nested.to_string(), "{a:[Infinityf]}");
    assert_eq!(not_snbt(&nested), "a float is not finite");
}

#[test]
fn floats_roundtrip_exactly() {
    for bits in [
        0u64,
        1,
        0x000f_ffff_ffff_ffff,
        0x0010_0000_0000_0000,
        0x7fef_ffff_ffff_ffff,
        0x8000_0000_0000_0000,
        0x3fb9_9999_9999_999a,
        f64::EPSILON.to_bits(),
    ] {
        let v = Value::Double(f64::from_bits(bits));
        assert_eq!(roundtrip(&v).as_double().unwrap().to_bits(), bits);
    }
    for bits in [0u32, 1, 0x007f_ffff, 0x7f7f_ffff, 0x8000_0000, 0x3dcc_cccd] {
        let v = Value::Float(f32::from_bits(bits));
        assert_eq!(roundtrip(&v).as_float().unwrap().to_bits(), bits);
    }
}

#[test]
fn containers_render_compactly() {
    let v = Value::from(compound! {
        "a" => 1i8,
        "list" => List::Int(vec![1, 2]),
        "bytes" => Value::ByteArray(vec![1, 255]),
        "ints" => Value::IntArray(vec![-1]),
        "longs" => Value::LongArray(vec![2]),
        "nested" => compound! { "x" => List::End },
        "lists" => List::List(vec![List::Short(vec![3]), List::End]),
        "compounds" => List::Compound(vec![Compound::new(), compound! { "y" => 2.5f32 }]),
    });
    assert_eq!(
        v.to_string(),
        "{a:1b,list:[1,2],bytes:[B;1b,-1b],ints:[I;-1],longs:[L;2L],nested:{x:[]},\
         lists:[[3s],[]],compounds:[{},{y:2.5f}]}"
    );
    assert_eq!(roundtrip(&v), v);
}

#[test]
fn pretty_output_indents_entries_and_container_lists() {
    let v = Value::from(compound! {
        "name" => "Steve",
        "pos" => List::Double(vec![1.0, 2.5]),
        "uuid" => Value::IntArray(vec![1, 2]),
        "empty" => Compound::new(),
        "items" => List::Compound(vec![compound! { "id" => "stone", "n" => 1i8 }]),
    });
    let expected = "\
{
    name: Steve,
    pos: [1d, 2.5d],
    uuid: [I; 1, 2],
    empty: {},
    items: [
        {
            id: stone,
            n: 1b
        }
    ]
}";
    assert_eq!(snbt::to_string_pretty(&v).unwrap(), expected);
    assert_eq!(format!("{v:#}"), expected);
    assert_eq!(snbt::from_str::<Value>(expected).unwrap(), v);
}

#[test]
fn strings_are_quoted_only_when_needed() {
    for (s, text) in [
        ("stone", "stone"),
        ("a.b-c+d_e", "a.b-c+d_e"),
        ("", r#""""#),
        ("a b", r#""a b""#),
        ("minecraft:stone", r#""minecraft:stone""#),
        ("1abc", r#""1abc""#),
        ("-x", r#""-x""#),
        (".x", r#"".x""#),
        ("+x", r#""+x""#),
        ("true", r#""true""#),
        ("false", r#""false""#),
        ("+NaNd", r#""+NaNd""#),
        ("-Infinityf", r#""-Infinityf""#),
        ("NaNd", "NaNd"),
        ("Infinityf", "Infinityf"),
        ("caf\u{e9}", "\"caf\u{e9}\""),
        ("say \"hi\"", r#"'say "hi"'"#),
        ("it's", r#""it's""#),
        ("'\"\"", r#"'\'""'"#),
        ("\"''", r#""\"''""#),
        ("a\\b", r#""a\\b""#),
        ("tab\tnl\ncr\rbs\u{8}ff\u{c}", r#""tab\tnl\ncr\rbs\bff\f""#),
        ("\u{0}\u{1f}\u{7f}\u{85}", r#""\x00\x1F\x7F\x85""#),
    ] {
        let v = Value::from(s);
        assert_eq!(v.to_string(), text, "{s:?}");
        assert_eq!(roundtrip(&v), v, "{s:?}");
    }
}

#[test]
fn keys_are_quoted_only_when_needed() {
    let v = Value::from(compound! {
        "plain" => 1,
        "true" => 2,
        "0" => 3,
        "a b" => 5,
        "-k" => 6,
    });
    assert_eq!(v.to_string(), r#"{plain:1,true:2,"0":3,"a b":5,"-k":6}"#);
    assert_eq!(roundtrip(&v), v);
}

#[test]
fn empty_keys_display_quoted_and_are_not_snbt() {
    let v = Value::from(compound! { "a" => 1, "" => 2 });
    assert_eq!(v.to_string(), r#"{a:1,"":2}"#);
    assert_eq!(format!("{v:#}"), "{\n    a: 1,\n    \"\": 2\n}");
    assert_eq!(not_snbt(&v), "a compound key is empty");
    let nested = Value::List(List::Compound(vec![compound! { "" => compound! {} }]));
    assert_eq!(not_snbt(&nested), "a compound key is empty");
    assert!(snbt::to_string(&Value::from("")).is_ok());
}

#[test]
fn mixed_lists_render_without_empty_keys() {
    let wrap = |v: Value| Compound::from_iter([("", v)]);
    let mixed = Value::List(List::Compound(vec![
        wrap(Value::Byte(1)),
        wrap("abc".into()),
        compound! { "a" => 1 },
    ]));
    assert_eq!(mixed.to_string(), "[1b,abc,{a:1}]");
    assert_eq!(snbt::to_string(&mixed).unwrap(), "[1b,abc,{a:1}]");
    assert_eq!(roundtrip(&mixed), mixed);
    let mixed = Value::List(List::Compound(vec![
        compound! { "a" => 1 },
        wrap(Value::Int(2)),
    ]));
    assert_eq!(snbt::to_string(&mixed).unwrap(), "[{a:1},2]");
    assert_eq!(roundtrip(&mixed), mixed);

    for (list, text) in [
        (
            List::Compound(vec![wrap(Value::Int(1)), wrap(Value::Int(2))]),
            r#"[{"":1},{"":2}]"#,
        ),
        (
            List::Compound(vec![
                wrap(compound! { "a" => 1 }.into()),
                wrap(Value::Int(2)),
            ]),
            r#"[{"":{a:1}},{"":2}]"#,
        ),
    ] {
        let v = Value::List(list);
        assert_eq!(v.to_string(), text);
        assert_eq!(not_snbt(&v), "a compound key is empty");
    }
}

#[test]
fn non_utf8_strings_and_keys_display_lossily_and_are_not_snbt() {
    let mut c = Compound::new();
    c.insert(BString::from(&b"\xff"[..]), 1);
    c.insert("s", Value::String(BString::from(&b"ok\x80\xc3"[..])));
    let v = Value::Compound(c);
    assert_eq!(v.to_string(), "{\"\u{fffd}\":1,s:\"ok\u{fffd}\u{fffd}\"}");
    assert_eq!(not_snbt(&v), "a compound key is not valid UTF-8");
    let s = Value::String(BString::from(&b"a\xffb"[..]));
    assert_eq!(s.to_string(), "\"a\u{fffd}b\"");
    assert_eq!(not_snbt(&s), "a string is not valid UTF-8");
    let list = Value::List(List::String(vec![BString::from(&b"\xe2\x82"[..])]));
    assert_eq!(list.to_string(), "[\"\u{fffd}\"]");
    assert_eq!(not_snbt(&list), "a string is not valid UTF-8");
    assert_eq!(
        Value::from("\u{fffd}").to_string(),
        snbt::to_string(&Value::from("\u{fffd}")).unwrap()
    );
}

#[cfg(feature = "facet")]
#[test]
fn typed_values_that_are_not_snbt_are_errors() {
    #[derive(Facet)]
    struct S {
        speed: f64,
    }
    let err = nbt::facet::snbt::to_string(&S { speed: f64::NAN }).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::NotSnbt { .. }), "{err}");
    let err = nbt::facet::snbt::to_string(&std::collections::BTreeMap::from([(String::new(), 1)]))
        .unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::NotSnbt { .. }), "{err}");
}

#[test]
fn empty_typed_lists_read_back_untyped() {
    assert_eq!(
        roundtrip(&Value::List(List::Int(vec![]))),
        Value::List(List::End)
    );
}

#[test]
fn display_and_from_str_cover_value_compound_and_list() {
    let c = compound! { "a" => 1 };
    assert_eq!(c.to_string(), "{a:1}");
    assert_eq!("{a:1}".parse::<Compound>().unwrap(), c);
    let l = List::Byte(vec![1, 2]);
    assert_eq!(l.to_string(), "[1b,2b]");
    assert_eq!("[1b,2b]".parse::<List>().unwrap(), l);
    assert_eq!("5".parse::<Value>().unwrap(), Value::Int(5));
    assert!(matches!(
        "5".parse::<Compound>().unwrap_err().kind(),
        ErrorKind::UnexpectedType {
            expected: Tag::Compound,
            found: Tag::Int,
            ..
        }
    ));
    assert!(matches!(
        snbt::from_str::<List>("{}").unwrap_err().kind(),
        ErrorKind::UnexpectedType {
            expected: Tag::List,
            found: Tag::Compound,
            ..
        }
    ));
    for strict in [r#"{"":1}"#, r#""\uDC80""#, "-NaNf"] {
        assert!(strict.parse::<Value>().is_err(), "{strict}");
    }
    assert!("{\"\":1}".parse::<Compound>().is_err());
    assert!("[NaNf]".parse::<List>().unwrap().element_tag() == Tag::String);
}

#[cfg(feature = "facet")]
#[derive(Facet, Debug, PartialEq)]
struct Player {
    name: String,
    health: f32,
    level: i32,
    inventory: Vec<Item>,
    position: Vec<i32>,
    tags: Vec<String>,
    spawn: Option<i64>,
}

#[cfg(feature = "facet")]
#[derive(Facet, Debug, PartialEq)]
struct Item {
    id: String,
    count: i8,
}

#[cfg(feature = "facet")]
fn player() -> Player {
    Player {
        name: "Steve".into(),
        health: 20.0,
        level: 3,
        inventory: vec![Item {
            id: "minecraft:stone".into(),
            count: 64,
        }],
        position: vec![1, 64, -3],
        tags: vec!["a b".into()],
        spawn: None,
    }
}

#[cfg(feature = "facet")]
#[test]
fn typed_values_go_through_value() {
    let p = player();
    let text = nbt::facet::snbt::to_string(&p).unwrap();
    assert_eq!(
        text,
        r#"{name:Steve,health:20f,level:3,inventory:[{id:"minecraft:stone",count:64b}],position:[1,64,-3],tags:["a b"]}"#
    );
    assert_eq!(nbt::facet::snbt::from_str::<Player>(&text).unwrap(), p);
    assert_eq!(text, nbt::facet::to_value(&p).unwrap().to_string());
    assert_eq!(nbt::facet::snbt::from_str::<i64>("5L").unwrap(), 5);
    assert_eq!(nbt::facet::snbt::from_str::<String>("'hi'").unwrap(), "hi");
}

#[cfg(feature = "facet")]
#[test]
fn typed_mismatches_come_from_from_value_without_an_offset() {
    let err = nbt::facet::snbt::from_str::<Player>("{name:1}").unwrap_err();
    assert_eq!(err.offset(), None);
    let err = nbt::facet::snbt::from_str::<i32>("1b").unwrap_err();
    assert!(matches!(
        err.kind(),
        ErrorKind::UnexpectedType {
            expected: Tag::Int,
            found: Tag::Byte,
            ..
        }
    ));
}

#[cfg(feature = "big-endian")]
#[test]
fn bigtest_roundtrips() {
    const BIG_TEST: &[u8] = include_bytes!("../fixtures/bigtest.nbt");
    let data: Value = nbt::from_slice(BIG_TEST, Encoding::BigEndian).unwrap();
    assert_eq!(roundtrip(&data), data);
}

fn nested_lists(depth: usize) -> String {
    format!("{}{}", "[".repeat(depth), "]".repeat(depth))
}

fn nested_compounds(depth: usize) -> String {
    format!("{}{}", "{a:".repeat(depth - 1) + "{", "}".repeat(depth))
}

#[test]
fn depth_limit_counts_containers() {
    let max = DecodeOptions::DEFAULT_MAX_DEPTH;
    assert!(snbt::from_str::<Value>(&nested_lists(max)).is_ok());
    assert!(snbt::from_str::<Value>(&nested_compounds(max)).is_ok());
    for text in [nested_lists(max + 1), nested_compounds(max + 1)] {
        assert!(matches!(
            snbt::from_str::<Value>(&text).unwrap_err().kind(),
            ErrorKind::MaxDepthExceeded { max: m, .. } if *m == max
        ));
    }
    let typed_arrays_are_leaves = format!("{}[I;1]{}", "[".repeat(max), "]".repeat(max));
    assert!(snbt::from_str::<Value>(&typed_arrays_are_leaves).is_ok());
}

#[test]
fn options_bound_depth_nodes_and_bytes() {
    let shallow = DecodeOptions::new().with_max_depth(2);
    assert!(snbt::from_str_with::<Value>("[[]]", &shallow).is_ok());
    assert!(matches!(
        snbt::from_str_with::<Value>("[[[]]]", &shallow)
            .unwrap_err()
            .kind(),
        ErrorKind::MaxDepthExceeded { max: 2, .. }
    ));

    let deep = DecodeOptions::new().with_max_depth(100_000);
    let value: Value = snbt::from_str_with(&nested_lists(50_000), &deep).unwrap();
    let text = value.to_string();
    assert_eq!(text.len(), 100_000);
    std::mem::forget(value);

    let budget = 3 * size_of::<Value>();
    let few = DecodeOptions::new().with_max_memory(budget);
    assert!(snbt::from_str_with::<Value>("[1,2]", &few).is_ok());
    let err = snbt::from_str_with::<Value>("[1,2,3]", &few).unwrap_err();
    assert!(matches!(
        err.kind(),
        ErrorKind::MaxMemoryExceeded { max, .. } if *max == budget
    ));
    assert!(matches!(
        snbt::from_str_with::<Value>("[1,a]", &few)
            .unwrap_err()
            .kind(),
        ErrorKind::MaxMemoryExceeded { max, .. } if *max == budget
    ));

    let small = DecodeOptions::new().with_max_bytes(4);
    assert!(snbt::from_str_with::<Value>("1234", &small).is_ok());
    assert!(matches!(
        snbt::from_str_with::<Value>("12345", &small)
            .unwrap_err()
            .kind(),
        ErrorKind::MaxBytesExceeded { max: 4, .. }
    ));
}

#[test]
fn memory_budget_counts_strings_keys_and_arrays() {
    let options = DecodeOptions::new().with_max_memory(4096);
    let big = "a".repeat(60_000);
    let long_array = format!("[L;{}]", vec!["0"; 10_000].join(","));
    let byte_array = format!("[B;{}]", vec!["0"; 10_000].join(","));
    for text in [
        format!("\"{big}\""),
        format!("'{big}'"),
        big.clone(),
        format!("{{{big}:1}}"),
        format!("{{\"{big}\":1}}"),
        format!("\"{}\"", "\\n".repeat(30_000)),
        long_array,
        byte_array,
    ] {
        let err = snbt::from_str_with::<Value>(&text, &options).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MaxMemoryExceeded { max: 4096, .. }),
            "{:?}: {err}",
            &text[..10]
        );
    }
    assert!(snbt::from_str_with::<Value>(&format!("\"{}\"", "a".repeat(1000)), &options).is_ok());
    assert!(snbt::from_str_with::<Value>("[L;1,2,3]", &options).is_ok());
}

#[test]
fn display_never_fails_on_deep_values() {
    let mut v = Value::List(List::End);
    for _ in 0..10_000 {
        v = Value::List(List::List(vec![match v {
            Value::List(l) => l,
            _ => unreachable!(),
        }]));
    }
    let text = v.to_string();
    assert_eq!(text.len(), 20_002);
    assert!(format!("{v:#}").starts_with("[\n    [\n        ["));
    std::mem::forget(v);
}

proptest::proptest! {
    #[test]
    fn snbt_like_text_never_panics(
        text in proptest::string::string_regex(
            r#"[\[\]{}:;,"'\\ BILbsilfdux0-9a-fA-F_.+\-()NaInfty\u{e9}\u{3000}]{0,40}"#
        ).unwrap()
    ) {
        if let Ok(v) = snbt::from_str::<Value>(&text) {
            proptest::prop_assert_eq!(snbt::from_str::<Value>(&v.to_string()).unwrap(), v);
        }
    }
}
