use std::borrow::Cow;
use std::collections::BTreeMap;

use nbt::{BString, Compound, DecodeOptions, ErrorKind, List, Value, compound};
use serde::Deserialize;
use serde::de::IntoDeserializer;

fn contains<T>(storage: &[T], ptr: *const T) -> bool {
    storage.as_ptr_range().contains(&ptr)
}

#[derive(Deserialize, Debug)]
struct Borrowed<'a> {
    id: &'a str,
    #[serde(borrow)]
    name: Cow<'a, str>,
    bytes: &'a [u8],
    raw: &'a [u8],
    tags: Vec<&'a str>,
    #[serde(borrow)]
    attrs: BTreeMap<&'a str, &'a str>,
}

#[test]
fn strings_and_bytes_are_borrowed_from_the_tree() {
    let value = Value::from(compound! {
        "id" => "minecraft:stone",
        "name" => "a\0b",
        "bytes" => vec![1u8, 2, 255],
        "raw" => Value::String(BString::from(vec![0xff, 0xfe])),
        "tags" => List::String(vec!["x".into(), "y".into()]),
        "attrs" => compound! { "k" => "v" },
    });
    let b: Borrowed = nbt::serde::from_value_ref(&value).unwrap();

    let string = |key: &str| -> &[u8] { value.get(key).and_then(Value::as_bstr).unwrap() };
    assert!(contains(string("id"), b.id.as_ptr()));
    assert!(matches!(b.name, Cow::Borrowed("a\0b")));
    assert!(contains(string("name"), b.name.as_ptr()));
    assert!(contains(
        value.get("bytes").and_then(Value::as_byte_array).unwrap(),
        b.bytes.as_ptr()
    ));
    assert_eq!(b.raw, [0xff, 0xfe]);
    assert!(contains(string("raw"), b.raw.as_ptr()));
    assert_eq!(b.tags, ["x", "y"]);
    let tags = value
        .get("tags")
        .and_then(Value::as_list)
        .and_then(List::as_strings)
        .unwrap();
    assert!(contains(tags[1].as_slice(), b.tags[1].as_ptr()));
    let attrs = value.get("attrs").and_then(Value::as_compound).unwrap();
    let (key, entry) = b.attrs.iter().next().unwrap();
    assert!(contains(
        attrs.keys().next().unwrap().as_bytes(),
        key.as_ptr()
    ));
    assert!(contains(attrs["k"].as_bstr().unwrap(), entry.as_ptr()));
}

#[test]
fn text_that_is_not_utf8_fails_into_a_str_as_into_a_string() {
    let value = Value::String(BString::from(vec![b'a', 0xff]));
    let borrowed = nbt::serde::from_value_ref::<&str>(&value).unwrap_err();
    let owned = nbt::serde::from_value::<String>(value.clone()).unwrap_err();
    assert!(matches!(borrowed.kind(), ErrorKind::InvalidUtf8(_)));
    assert_eq!(borrowed.to_string(), owned.to_string());
    assert_eq!(
        nbt::serde::from_value_ref::<&[u8]>(&value).unwrap(),
        b"a\xff"
    );
    assert_eq!(
        format!(
            "{:?}",
            nbt::serde::from_value_ref::<serde_json::Value>(&value)
        ),
        format!("{:?}", nbt::serde::from_value::<serde_json::Value>(value)),
    );
}

#[test]
fn dynamic_types_are_cloned_out_of_the_tree() {
    let inner = compound! { "k" => List::from(vec![1i16]), "a" => Value::IntArray(vec![1, 2]) };
    let value = Value::from(compound! {
        "value" => Value::Compound(inner.clone()),
        "list" => List::List(vec![List::End, List::Int(vec![3])]),
        "ints" => Value::IntArray(vec![4]),
        "longs" => Value::LongArray(vec![5]),
    });

    #[derive(Deserialize, Debug, PartialEq)]
    struct Dynamic {
        value: Value,
        list: List,
        ints: nbt::IntArray,
        longs: nbt::LongArray,
    }

    let d: Dynamic = nbt::serde::from_value_ref(&value).unwrap();
    assert_eq!(d.value, Value::Compound(inner.clone()));
    assert_eq!(d.list, List::List(vec![List::End, List::Int(vec![3])]));
    assert_eq!(d.ints, nbt::IntArray(vec![4]));
    assert_eq!(d.longs, nbt::LongArray(vec![5]));
    assert_eq!(nbt::serde::from_value_ref::<Value>(&value).unwrap(), value);
    assert_eq!(
        nbt::serde::from_value_ref::<Compound>(&value).unwrap(),
        *value.as_compound().unwrap()
    );
}

fn nested_compounds(depth: usize) -> Value {
    let mut value = Value::Compound(Compound::new());
    for _ in 1..depth {
        value = compound! { "next" => value }.into();
    }
    value
}

#[derive(Deserialize, Debug)]
#[allow(dead_code)]
struct Node {
    next: Option<Box<Node>>,
}

#[test]
fn the_depth_limit_applies_as_to_an_owned_value() {
    const MAX: usize = nbt::serde::RECURSION_LIMIT;
    let at = nested_compounds(MAX);
    let past = nested_compounds(MAX + 1);

    assert!(nbt::serde::from_value_ref::<Node>(&at).is_ok());
    assert!(nbt::serde::from_value_ref::<Value>(&at).is_ok());
    assert!(nbt::serde::from_value_ref::<serde_json::Value>(&at).is_ok());

    let too_deep =
        |e: nbt::Error| matches!(e.kind(), ErrorKind::MaxDepthExceeded { max, .. } if *max == MAX);
    for (borrowed, owned) in [
        (
            nbt::serde::from_value_ref::<Node>(&past).map(drop),
            nbt::serde::from_value::<Node>(past.clone()).map(drop),
        ),
        (
            nbt::serde::from_value_ref::<Value>(&past).map(drop),
            nbt::serde::from_value::<Value>(past.clone()).map(drop),
        ),
        (
            nbt::serde::from_value_ref::<Compound>(&past).map(drop),
            nbt::serde::from_value::<Compound>(past.clone()).map(drop),
        ),
        (
            nbt::serde::from_value_ref::<serde_json::Value>(&past).map(drop),
            nbt::serde::from_value::<serde_json::Value>(past.clone()).map(drop),
        ),
    ] {
        let (borrowed, owned) = (borrowed.unwrap_err(), owned.unwrap_err());
        assert_eq!(borrowed.to_string(), owned.to_string());
        assert!(too_deep(borrowed));
    }

    let options = DecodeOptions::new().with_max_depth(MAX + 1);
    assert!(nbt::serde::from_value_ref_with::<Node>(&past, &options).is_ok());
    assert!(nbt::serde::from_value_ref_with::<Value>(&past, &options).is_ok());
    let options = DecodeOptions::new().with_max_depth(3);
    let err = nbt::serde::from_value_ref_with::<Value>(&at, &options).unwrap_err();
    assert!(matches!(
        err.kind(),
        ErrorKind::MaxDepthExceeded { max: 3, .. }
    ));
}

#[derive(Deserialize, Debug, PartialEq)]
struct Slot<'a> {
    id: &'a str,
    count: i8,
}

#[test]
fn references_are_deserializers() {
    let value = Value::from(compound! { "id" => "stone", "count" => 2i8 });
    let expected = Slot {
        id: "stone",
        count: 2,
    };
    assert_eq!(Slot::deserialize(&value).unwrap(), expected);
    assert_eq!(
        Slot::deserialize((&value).into_deserializer()).unwrap(),
        expected
    );

    let compound = value.as_compound().unwrap();
    assert_eq!(Slot::deserialize(compound).unwrap(), expected);
    assert_eq!(
        Slot::deserialize(compound.into_deserializer()).unwrap(),
        expected
    );
    assert_eq!(Compound::deserialize(compound).unwrap(), *compound);

    let list = List::Compound(vec![compound.clone()]);
    assert_eq!(Vec::<Slot>::deserialize(&list).unwrap(), [expected]);
    assert_eq!(
        Vec::<Slot>::deserialize((&list).into_deserializer())
            .unwrap()
            .len(),
        1
    );
    assert_eq!(List::deserialize(&list).unwrap(), list);

    let wrong = Value::from(compound! { "id" => 1, "count" => 2i8 });
    let err = serde_path_to_error::deserialize::<_, Slot>(&wrong).unwrap_err();
    assert_eq!(err.path().to_string(), "id");

    let deep = (0..nbt::serde::RECURSION_LIMIT).fold(List::Int(vec![]), |l, _| List::List(vec![l]));
    let err = serde_json::Value::deserialize(&deep).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::MaxDepthExceeded { .. }));
}
