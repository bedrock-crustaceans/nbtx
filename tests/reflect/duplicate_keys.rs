#![allow(clippy::box_collection)]

use std::collections::{BTreeMap, BTreeSet, HashMap};

use facet::Facet;
use nbt::facet::from_value;
use nbt::{BString, Compound, Encoding, ErrorKind, List, Named, Value, compound, from_slice};

const ENCODINGS: [Encoding; 3] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
];

fn doc(encoding: Encoding, entries: &[(&str, Value)]) -> (Vec<u8>, Vec<usize>) {
    let mut out = nbt::to_vec(&Compound::new(), encoding).unwrap();
    out.pop();
    let mut starts = Vec::new();
    for (key, value) in entries {
        starts.push(out.len());
        out.extend(nbt::to_vec(&Named::new(*key, value.clone()), encoding).unwrap());
    }
    out.push(0);
    (out, starts)
}

fn duplicate(err: &nbt::Error) -> &str {
    match err.kind() {
        ErrorKind::DuplicateKey { key, .. } => key,
        other => panic!("expected a duplicate key error, got {other:?}"),
    }
}

fn strings(items: &[&str]) -> Value {
    List::from(items.to_vec()).into()
}

fn ints(items: &[i32]) -> Value {
    List::from(items.to_vec()).into()
}

#[derive(Facet, Debug, Default, PartialEq)]
struct Inner {
    a: Option<i32>,
    b: Option<i32>,
}

#[derive(Facet, Debug)]
#[facet(transparent)]
struct Wrapped(Vec<i32>);

#[derive(Facet, Debug)]
struct Every {
    s: Option<String>,
    v: Option<Vec<String>>,
    n: Option<Vec<i32>>,
    m: Option<BTreeMap<String, i32>>,
    set: Option<BTreeSet<i32>>,
    oi: Option<Vec<Inner>>,
    t: Option<Inner>,
    plain: Inner,
    arr: [i32; 2],
    boxed: Box<Inner>,
    obv: Option<Box<Vec<i32>>>,
    oov: Option<Option<Vec<i32>>>,
    slice: Box<[i32]>,
    w: Option<Wrapped>,
    value: Option<Value>,
    compound: Option<Compound>,
}

fn every_kind() -> Vec<(&'static str, Value, Value)> {
    let long = "x".repeat(40);
    let long = long.as_str();
    vec![
        ("s", Value::from(long), Value::from("b")),
        ("v", strings(&[long, long]), strings(&["c"])),
        ("n", ints(&[1, 2, 3, 4, 5, 6, 7, 8]), ints(&[9])),
        (
            "m",
            compound! { "p" => 1 }.into(),
            compound! { "q" => 2 }.into(),
        ),
        ("set", ints(&[1, 2, 3]), ints(&[4])),
        (
            "oi",
            List::from(vec![compound! { "a" => 1 }]).into(),
            List::from(vec![compound! { "b" => 2 }]).into(),
        ),
        (
            "t",
            compound! { "a" => 1 }.into(),
            compound! { "b" => 2 }.into(),
        ),
        (
            "plain",
            compound! { "a" => 1 }.into(),
            compound! { "b" => 2 }.into(),
        ),
        ("arr", ints(&[1, 2]), ints(&[3, 4])),
        (
            "boxed",
            compound! { "a" => 1 }.into(),
            compound! { "b" => 2 }.into(),
        ),
        ("obv", ints(&[1, 2, 3, 4, 5, 6, 7, 8]), ints(&[9])),
        ("oov", ints(&[1, 2, 3, 4, 5, 6, 7, 8]), ints(&[9])),
        ("slice", ints(&[1, 2, 3, 4, 5, 6, 7, 8]), ints(&[9])),
        ("w", ints(&[1, 2, 3, 4, 5, 6, 7, 8]), ints(&[9])),
        ("value", ints(&[1, 2, 3]), Value::from("b")),
        (
            "compound",
            compound! { "a" => 1 }.into(),
            compound! { "b" => 2 }.into(),
        ),
    ]
}

#[test]
fn a_repeated_binary_key_of_any_field_is_an_error_at_the_repeat() {
    for encoding in ENCODINGS {
        for (key, first, second) in every_kind() {
            for second in [second, first.clone(), Value::from(1)] {
                let (bytes, starts) = doc(encoding, &[(key, first.clone()), (key, second)]);
                for _ in 0..20 {
                    let err = nbt::facet::from_slice::<Every>(&bytes, encoding).unwrap_err();
                    assert_eq!(duplicate(&err), key, "{key} in {encoding:?}");
                    let offset = usize::try_from(err.offset().unwrap()).unwrap();
                    assert!(
                        offset > starts[1] && offset < bytes.len() - 1,
                        "{key} in {encoding:?} at {offset}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_value_decode_rejects_a_repeat_unless_allowed() {
    #[derive(Facet, Debug)]
    struct S {
        t: Inner,
    }
    let last = Inner {
        a: None,
        b: Some(2),
    };
    for encoding in ENCODINGS {
        let (bytes, starts) = doc(
            encoding,
            &[
                ("t", compound! { "a" => 1 }.into()),
                ("t", compound! { "b" => 2 }.into()),
            ],
        );
        for err in [
            from_slice::<Value>(&bytes, encoding).unwrap_err(),
            from_slice::<Compound>(&bytes, encoding).unwrap_err(),
            nbt::facet::from_slice::<S>(&bytes, encoding).unwrap_err(),
        ] {
            assert_eq!(duplicate(&err), "t");
            assert_eq!(err.offset(), Some(starts[1] as u64 + 1), "{encoding:?}");
        }
        let tree: Value = nbt::from_slice_with(&bytes, encoding, &allow()).unwrap();
        assert_eq!(
            tree,
            Value::from(compound! { "t" => compound! { "b" => 2 } })
        );
        assert_eq!(from_value::<S>(tree).unwrap().t, last);
        let s: S = nbt::facet::from_slice_with(&bytes, encoding, &allow()).unwrap();
        assert_eq!(s.t, last);
    }
}

fn allow() -> nbt::DecodeOptions {
    nbt::DecodeOptions::new().with_allow_duplicate_keys(true)
}

#[derive(Facet, Debug)]
struct AliasOptVec {
    #[facet(alias = "old")]
    x: Option<Vec<String>>,
}

#[derive(Facet, Debug)]
struct AliasOptVecInt {
    #[facet(alias = "old")]
    x: Option<Vec<i32>>,
}

#[derive(Facet, Debug)]
struct AliasOptMap {
    #[facet(alias = "old")]
    x: Option<BTreeMap<String, i32>>,
}

#[derive(Facet, Debug)]
struct AliasOptSet {
    #[facet(alias = "old")]
    x: Option<BTreeSet<i32>>,
}

#[derive(Facet, Debug)]
struct AliasOptBoxVec {
    #[facet(alias = "old")]
    x: Option<Box<Vec<String>>>,
}

#[derive(Facet, Debug)]
struct AliasMap {
    #[facet(alias = "old")]
    x: BTreeMap<String, i32>,
}

#[derive(Facet, Debug, Default)]
struct InnerV {
    v: Vec<i32>,
    s: String,
}

#[derive(Facet, Debug)]
struct AliasStruct {
    #[facet(alias = "old")]
    x: InnerV,
}

#[derive(Facet, Debug)]
struct AliasArray {
    #[facet(alias = "old")]
    x: [i32; 2],
}

#[derive(Facet, Debug)]
struct AliasFlatten {
    #[facet(alias = "old")]
    x: Option<Vec<String>>,
    #[facet(flatten)]
    rest: BTreeMap<String, i32>,
}

fn name_and_alias<T: Facet<'static> + std::fmt::Debug>(first: &Value, second: &Value) {
    for (a, b) in [
        (("x", first), ("old", second)),
        (("old", first), ("x", second)),
    ] {
        let mut c = Compound::new();
        c.insert(a.0, a.1.clone());
        c.insert(b.0, b.1.clone());
        let tree = Value::from(c);
        for _ in 0..20 {
            assert_eq!(duplicate(&from_value::<T>(tree.clone()).unwrap_err()), b.0);
        }
        #[cfg(feature = "snbt")]
        {
            let text = nbt::snbt::to_string(&tree).unwrap();
            let err = nbt::facet::snbt::from_str::<T>(&text).unwrap_err();
            assert_eq!(duplicate(&err), b.0, "{text}");
        }
        for encoding in ENCODINGS {
            let (bytes, _) = doc(encoding, &[(a.0, a.1.clone()), (b.0, b.1.clone())]);
            let err = nbt::facet::from_slice::<T>(&bytes, encoding).unwrap_err();
            assert_eq!(duplicate(&err), b.0);
            assert!(err.offset().is_some());
        }
    }
}

#[test]
fn a_field_name_and_its_alias_together_are_an_error() {
    let long = "a".repeat(40);
    let long = long.as_str();
    name_and_alias::<AliasOptVec>(&strings(&[long, long]), &strings(&["c"]));
    name_and_alias::<AliasOptVecInt>(&ints(&[1, 2, 3, 4, 5, 6, 7, 8, 9]), &ints(&[3]));
    name_and_alias::<AliasOptMap>(
        &compound! { "a" => 1 }.into(),
        &compound! { "b" => 2 }.into(),
    );
    name_and_alias::<AliasOptSet>(&ints(&[1, 2]), &ints(&[3]));
    name_and_alias::<AliasOptBoxVec>(&strings(&[long]), &strings(&["c"]));
    name_and_alias::<AliasMap>(
        &compound! { "a" => 1 }.into(),
        &compound! { "b" => 2 }.into(),
    );
    name_and_alias::<AliasStruct>(
        &compound! { "v" => ints(&[1, 2]), "s" => long }.into(),
        &compound! { "s" => "b" }.into(),
    );
    name_and_alias::<AliasArray>(&ints(&[1, 2]), &ints(&[3, 4]));
    name_and_alias::<AliasFlatten>(&strings(&[long]), &strings(&["c"]));
}

#[derive(Facet, Debug)]
struct WithFlatten {
    t: Inner,
    #[facet(flatten)]
    rest: BTreeMap<String, i32>,
}

#[test]
fn a_flattened_field_does_not_change_the_duplicate_rule() {
    for encoding in ENCODINGS {
        let (bytes, _) = doc(
            encoding,
            &[
                ("t", compound! { "a" => 1 }.into()),
                ("t", compound! { "b" => 2 }.into()),
            ],
        );
        let err = nbt::facet::from_slice::<WithFlatten>(&bytes, encoding).unwrap_err();
        assert_eq!(duplicate(&err), "t");
        assert!(err.offset().is_some());

        let s = nbt::facet::from_slice_with::<WithFlatten>(&bytes, encoding, &allow()).unwrap();
        assert_eq!(
            s.t,
            Inner {
                a: None,
                b: Some(2)
            }
        );

        let (bytes, starts) = doc(
            encoding,
            &[("t", compound! {}.into()), ("q", 1.into()), ("q", 2.into())],
        );
        let err = nbt::facet::from_slice::<WithFlatten>(&bytes, encoding).unwrap_err();
        assert_eq!(duplicate(&err), "q");
        assert_eq!(err.offset(), Some(starts[2] as u64 + 1));
        let s = nbt::facet::from_slice_with::<WithFlatten>(&bytes, encoding, &allow()).unwrap();
        assert_eq!(s.rest, BTreeMap::from([("q".to_owned(), 2)]));
    }
}

#[derive(Facet, Debug, Default)]
struct Leaf {
    c: Option<Vec<i32>>,
}

#[derive(Facet, Debug, Default)]
struct Mid {
    #[facet(alias = "bb")]
    b: Option<Vec<String>>,
    #[facet(flatten)]
    leaf: Leaf,
}

#[derive(Facet, Debug)]
struct Outer {
    a: Option<i32>,
    #[facet(flatten)]
    mid: Mid,
}

#[test]
fn a_repeat_through_nested_flattening_is_an_error() {
    for encoding in ENCODINGS {
        for (first, second) in [("c", "c"), ("b", "b"), ("b", "bb"), ("bb", "b")] {
            let value = |items: &[i32]| match first {
                "c" => ints(items),
                _ => strings(&["x"; 2][..items.len()]),
            };
            let (bytes, _) = doc(encoding, &[(first, value(&[1, 2])), (second, value(&[3]))]);
            for _ in 0..20 {
                let err = nbt::facet::from_slice::<Outer>(&bytes, encoding).unwrap_err();
                assert!(
                    matches!(err.kind(), ErrorKind::DuplicateKey { .. }),
                    "{err:?}"
                );
            }
        }
    }
    let tree = Value::from(compound! { "b" => strings(&["x"]), "bb" => strings(&["y"]) });
    assert_eq!(duplicate(&from_value::<Outer>(tree).unwrap_err()), "bb");
}

#[test]
fn a_typed_map_rejects_a_repeat_or_keeps_the_last() {
    for encoding in ENCODINGS {
        let (bytes, starts) = doc(
            encoding,
            &[
                ("k", strings(&["a", "b"])),
                ("k", strings(&["c"])),
                ("j", strings(&[])),
            ],
        );
        for err in [
            nbt::facet::from_slice::<BTreeMap<String, Option<Vec<String>>>>(&bytes, encoding)
                .unwrap_err(),
            nbt::facet::from_slice::<HashMap<String, Vec<String>>>(&bytes, encoding).unwrap_err(),
            nbt::facet::from_slice::<indexmap::IndexMap<String, Value>>(&bytes, encoding)
                .unwrap_err(),
            nbt::facet::from_slice::<BTreeMap<BString, List>>(&bytes, encoding).unwrap_err(),
        ] {
            assert_eq!(duplicate(&err), "k");
            assert_eq!(err.offset(), Some(starts[1] as u64 + 1));
        }
        let options = allow();
        for _ in 0..20 {
            let m: BTreeMap<String, Option<Vec<String>>> =
                nbt::facet::from_slice_with(&bytes, encoding, &options).unwrap();
            assert_eq!(m["k"], Some(vec!["c".to_owned()]));
            let m: HashMap<String, Vec<String>> =
                nbt::facet::from_slice_with(&bytes, encoding, &options).unwrap();
            assert_eq!(m["k"], vec!["c".to_owned()]);
            let m: indexmap::IndexMap<String, Box<Vec<String>>> =
                nbt::facet::from_slice_with(&bytes, encoding, &options).unwrap();
            assert_eq!(m.keys().collect::<Vec<_>>(), ["k", "j"]);
            assert_eq!(*m["k"], vec!["c".to_owned()]);
        }
    }
}

#[derive(Facet, Debug)]
struct Inner2 {
    o: Option<Vec<i32>>,
}

#[derive(Facet, Debug)]
struct OptInner2 {
    x: Option<Inner2>,
}

#[test]
fn an_error_in_an_optional_collection_points_at_its_payload() {
    let (bytes, _) = doc(
        Encoding::BigEndian,
        &[("x", compound! { "o" => "bad" }.into())],
    );
    let err = nbt::facet::from_slice::<OptInner2>(&bytes, Encoding::BigEndian).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::UnexpectedType { .. }));
    let key = bytes
        .windows(4)
        .position(|w| w == b"\x08\x00\x01o")
        .unwrap();
    assert_eq!(err.offset(), Some(key as u64 + 4));
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_typed_decoding_applies_its_options() {
    #[derive(Facet, Debug)]
    struct Holder {
        v: Value,
    }
    let options = nbt::DecodeOptions::new().with_max_depth(1000);
    let text = format!("{{v:{}1{}}}", "[".repeat(600), "]".repeat(600));
    assert!(nbt::facet::snbt::from_str_with::<Holder>(&text, &options).is_ok());
    assert!(matches!(
        nbt::facet::snbt::from_str::<Holder>(&text)
            .unwrap_err()
            .kind(),
        ErrorKind::MaxDepthExceeded { .. }
    ));
}

#[test]
fn allowed_repeats_of_any_struct_field_keep_the_last() {
    let kinds = every_kind();
    for encoding in ENCODINGS {
        for (key, _, second) in &kinds {
            for second in [second.clone(), Value::from(1)] {
                let mut entries: Vec<(&str, Value)> = kinds
                    .iter()
                    .map(|(k, first, _)| (*k, first.clone()))
                    .collect();
                entries.push((key, second.clone()));
                let (bytes, _) = doc(encoding, &entries);
                let mut last: Compound = kinds
                    .iter()
                    .map(|(k, first, _)| (*k, first.clone()))
                    .collect();
                last.insert(*key, second.clone());
                let expected = from_value::<Every>(last.into()).map(|e| format!("{e:?}"));
                for _ in 0..20 {
                    let got = nbt::facet::from_slice_with::<Every>(&bytes, encoding, &allow())
                        .map(|e| format!("{e:?}"));
                    match (&got, &expected) {
                        (Ok(got), Ok(expected)) => assert_eq!(got, expected, "{key}"),
                        (Err(got), Err(expected)) => assert_eq!(
                            std::mem::discriminant(got.kind()),
                            std::mem::discriminant(expected.kind()),
                            "{key}: {got} / {expected}"
                        ),
                        _ => panic!("{key} in {encoding:?}: {got:?} / {expected:?}"),
                    }
                }
            }
        }
    }
}

#[test]
fn a_repeated_unknown_key_is_an_error_unless_allowed() {
    #[derive(Facet, Debug, PartialEq)]
    struct Known {
        a: i32,
    }
    for encoding in ENCODINGS {
        let (bytes, starts) = doc(
            encoding,
            &[("a", 1.into()), ("x", 1.into()), ("x", "two".into())],
        );
        let err = nbt::facet::from_slice::<Known>(&bytes, encoding).unwrap_err();
        assert_eq!(duplicate(&err), "x");
        assert_eq!(err.offset(), Some(starts[2] as u64 + 1));
        let known: Known = nbt::facet::from_slice_with(&bytes, encoding, &allow()).unwrap();
        assert_eq!(known, Known { a: 1 });
    }
}

#[test]
fn allowing_repeats_still_rejects_a_name_and_its_alias() {
    let (bytes, _) = doc(
        Encoding::LittleEndian,
        &[("x", ints(&[1])), ("old", ints(&[2]))],
    );
    let err =
        nbt::facet::from_slice_with::<AliasOptVecInt>(&bytes, Encoding::LittleEndian, &allow())
            .unwrap_err();
    assert_eq!(duplicate(&err), "old");
    let tree = Value::from(compound! { "x" => ints(&[1]), "old" => ints(&[2]) });
    let err = nbt::facet::from_value_with::<AliasOptVecInt>(tree, &allow()).unwrap_err();
    assert_eq!(duplicate(&err), "old");
}

#[test]
fn a_replaced_value_is_not_charged_again() {
    let entries: Vec<(&str, Value)> = (0..200).map(|i| ("k", Value::Int(i))).collect();
    let tight = allow().with_max_memory(1024);
    for encoding in ENCODINGS {
        let (bytes, _) = doc(encoding, &entries);
        let value: Value = nbt::from_slice_with(&bytes, encoding, &tight).unwrap();
        assert_eq!(value, Value::from(compound! { "k" => 199 }));
        let map: BTreeMap<String, i32> =
            nbt::facet::from_slice_with(&bytes, encoding, &allow()).unwrap();
        assert_eq!(map["k"], 199);

        let distinct: Vec<(String, Value)> =
            (0..200).map(|i| (format!("k{i}"), Value::Int(i))).collect();
        let distinct: Vec<(&str, Value)> = distinct
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();
        let (bytes, _) = doc(encoding, &distinct);
        let err = nbt::from_slice_with::<Value>(&bytes, encoding, &tight).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MaxMemoryExceeded { .. }),
            "{err}"
        );
    }
    #[cfg(feature = "snbt")]
    {
        let text = format!("{{{}}}", vec!["k:1"; 200].join(","));
        let value: Value = nbt::snbt::from_str_with(&text, &tight).unwrap();
        assert_eq!(value, Value::from(compound! { "k" => 1 }));
    }
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_rejects_a_repeat_unless_allowed() {
    #[derive(Facet, Debug, PartialEq)]
    struct S {
        a: i32,
        t: Inner,
    }
    for (text, at) in [
        ("{a:1,a:2}", 5),
        ("{a:1, 'a' :2}", 6),
        ("{t:{b:1,b:2},a:1}", 8),
        ("[{x:1},{y:1,y:{}}]", 12),
    ] {
        let err = nbt::snbt::from_str::<Value>(text).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::DuplicateKey { .. }),
            "{text}: {err}"
        );
        assert_eq!(err.offset(), Some(at), "{text}");
        assert!(text.parse::<Value>().is_err());
    }
    let err = nbt::facet::snbt::from_str::<S>("{a:1,t:{},t:{b:2}}").unwrap_err();
    assert_eq!(duplicate(&err), "t");
    let value: Value = nbt::snbt::from_str_with("{a:1,b:3,a:2}", &allow()).unwrap();
    assert_eq!(value, Value::from(compound! { "a" => 2, "b" => 3 }));
    assert_eq!(
        value.as_compound().unwrap().keys().collect::<Vec<_>>(),
        ["a", "b"]
    );
    let s: S = nbt::facet::snbt::from_str_with("{a:1,t:{a:1},t:{b:2},a:5}", &allow()).unwrap();
    assert_eq!(
        s,
        S {
            a: 5,
            t: Inner {
                a: None,
                b: Some(2)
            }
        }
    );
}

#[derive(Facet, Debug)]
struct AliasInner {
    #[facet(alias = "old")]
    x: Option<i32>,
}

#[derive(Facet, Debug)]
struct FlattensAlias {
    #[facet(flatten)]
    inner: AliasInner,
    y: Option<i32>,
}

#[derive(Facet, Debug)]
struct FlattensAliasTwice {
    #[facet(flatten)]
    outer: FlattensAlias,
}

#[test]
fn a_name_and_alias_through_a_flattened_struct_point_at_the_second_key() {
    for encoding in ENCODINGS {
        for (a, b) in [("x", "old"), ("old", "x")] {
            let (bytes, starts) = doc(encoding, &[(a, 1.into()), (b, 2.into()), ("y", 3.into())]);
            let err = nbt::facet::from_slice::<FlattensAlias>(&bytes, encoding).unwrap_err();
            assert_eq!(duplicate(&err), b);
            assert_eq!(err.offset(), Some(starts[1] as u64 + 1), "{encoding:?}");
            let err = nbt::facet::from_slice::<FlattensAliasTwice>(&bytes, encoding).unwrap_err();
            assert_eq!(duplicate(&err), b);
            assert_eq!(err.offset(), Some(starts[1] as u64 + 1), "{encoding:?}");
        }
    }
}

#[derive(Facet, Debug)]
struct TwoInts {
    a: i32,
    b: i32,
}

#[test]
fn errors_of_a_last_wins_struct_point_at_its_compound() {
    for encoding in ENCODINGS {
        let (bytes, starts) = doc(encoding, &[("a", "x".into()), ("b", 1.into())]);
        let err = nbt::facet::from_slice::<TwoInts>(&bytes, encoding).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
            "{err}"
        );
        assert!(err.offset().unwrap() > starts[0] as u64);
        let err = nbt::facet::from_slice_with::<TwoInts>(&bytes, encoding, &allow()).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
            "{err}"
        );
        assert_eq!(err.offset(), Some(starts[0] as u64), "{encoding:?}");
    }
}

#[derive(Facet, Debug, PartialEq)]
struct OnlyA {
    a: i32,
}

#[test]
fn a_skipped_unknown_field_is_not_inspected_for_repeats() {
    for encoding in ENCODINGS {
        let (inner, inner_starts) = doc(encoding, &[("x", 1.into()), ("x", 2.into())]);
        let (outer, _) = doc(
            encoding,
            &[("a", 1.into()), ("junk", Compound::new().into())],
        );
        let mut bytes = outer[..outer.len() - 2].to_vec();
        bytes.extend(&inner[inner_starts[0]..]);
        bytes.push(0);
        let err = from_slice::<Value>(&bytes, encoding).unwrap_err();
        assert_eq!(duplicate(&err), "x");
        let typed: OnlyA = nbt::facet::from_slice(&bytes, encoding).unwrap();
        assert_eq!(typed, OnlyA { a: 1 });
    }
}
