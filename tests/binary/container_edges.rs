use bstr::BString;
use nbt::{Compound, Encoding, ErrorKind, List, Tag, Value, from_reader, to_vec};

const ENCODINGS: [Encoding; 3] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
];

fn map(entries: &[(&str, Value)]) -> Compound {
    entries
        .iter()
        .map(|(k, v)| (BString::from(*k), v.clone()))
        .collect()
}

fn comp(entries: &[(&str, Value)]) -> Value {
    Value::Compound(map(entries))
}

#[track_caller]
fn roundtrips(label: &str, doc: &Value) {
    for encoding in ENCODINGS {
        let bytes = to_vec(doc, encoding).unwrap_or_else(|e| panic!("{label} / {encoding:?}: {e}"));
        let back: Value = from_reader(&mut bytes.as_slice(), encoding)
            .unwrap_or_else(|e| panic!("{label} / {encoding:?}: {e}"));
        assert_eq!(&back, doc, "{label} / {encoding:?}");
        assert_eq!(
            to_vec(&back, encoding).unwrap(),
            bytes,
            "{label}: re-encode differed"
        );
    }
}

#[test]
fn a_list_of_lists_may_hold_differently_typed_inner_lists() {
    let doc = comp(&[(
        "l",
        Value::List(List::List(vec![
            List::Byte(vec![1, 2]),
            List::String(vec![BString::from("x")]),
            List::End,
        ])),
    )]);
    roundtrips("list of lists", &doc);

    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    assert_eq!(bytes[3], 9, "the entry is a TAG_List");
    assert_eq!(bytes[7], 9, "its element type is TAG_List too");
}

#[test]
fn a_list_of_compounds_may_hold_different_key_sets() {
    let doc = comp(&[(
        "l",
        Value::List(List::Compound(vec![
            map(&[("a", Value::Int(1))]),
            map(&[("b", Value::Long(2)), ("c", Value::Byte(3))]),
            map(&[]),
        ])),
    )]);
    roundtrips("list of compounds", &doc);
}

#[test]
fn lists_of_typed_arrays_roundtrip() {
    for (label, doc) in [
        (
            "byte arrays",
            Value::List(List::ByteArray(vec![vec![1, 2], vec![], vec![0xff]])),
        ),
        (
            "int arrays",
            Value::List(List::IntArray(vec![vec![-1], vec![1, 2, 3]])),
        ),
        (
            "long arrays",
            Value::List(List::LongArray(vec![vec![i64::MIN], vec![]])),
        ),
    ] {
        roundtrips(label, &comp(&[("l", doc)]));
    }
}

#[test]
fn a_list_of_empty_lists_keeps_its_own_element_type() {
    let doc = comp(&[("l", Value::List(List::List(vec![List::End, List::End])))]);
    roundtrips("list of empty lists", &doc);

    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    assert_eq!(bytes[7], 9, "the outer element type is still TAG_List");
    assert_eq!(
        bytes[12], 0,
        "the first inner list's element type is TAG_End"
    );
}

#[test]
fn alternating_lists_and_compounds_roundtrip() {
    let doc = comp(&[(
        "a",
        Value::List(List::Compound(vec![map(&[(
            "b",
            Value::List(List::Compound(vec![map(&[(
                "c",
                Value::List(List::Double(vec![1.5])),
            )])])),
        )])])),
    )]);
    roundtrips("alternating containers", &doc);
}

#[test]
fn a_heterogeneous_list_is_caught_wherever_the_odd_element_sits() {
    for bad_at in [1usize, 5, 9] {
        let mut items: Vec<Value> = (0..10).map(Value::Byte).collect();
        items[bad_at] = Value::Int(0);
        let res = List::try_from(items);
        assert!(
            matches!(&res, Err(e) if matches!(e.kind(), ErrorKind::HeterogeneousList { .. })),
            "an Int at index {bad_at} must be caught, got {res:?}"
        );
    }
}

#[test]
fn a_heterogeneous_list_nested_deep_is_still_rejected() {
    let mut inner = List::Byte(vec![1]);
    let pushed = inner.push(Value::Short(2)).unwrap_err();
    assert_eq!(
        (pushed.value, pushed.expected),
        (Value::Short(2), Tag::Byte)
    );
    let built = List::try_from(vec![Value::Byte(1), Value::Short(2)]).unwrap_err();
    assert!(matches!(built.kind(), ErrorKind::HeterogeneousList { .. }));
    let doc = comp(&[(
        "outer",
        Value::List(List::Compound(vec![map(&[("inner", Value::List(inner))])])),
    )]);
    roundtrips("nested list after a refused push", &doc);
}

#[test]
fn containers_of_different_tags_may_not_share_a_list() {
    let doc = List::try_from(vec![Value::List(List::End), comp(&[])]);
    match doc.unwrap_err().into_kind() {
        ErrorKind::HeterogeneousList {
            expected, found, ..
        } => {
            assert_eq!(expected, nbt::Tag::List);
            assert_eq!(found, nbt::Tag::Compound);
        }
        other => panic!("expected HeterogeneousList, got {other:?}"),
    }
    let arrays = List::try_from(vec![Value::IntArray(vec![1]), Value::LongArray(vec![1])]);
    assert!(matches!(
        arrays.unwrap_err().kind(),
        ErrorKind::HeterogeneousList { .. }
    ));
}

#[test]
fn a_single_element_list_is_valid_for_every_tag() {
    for element in [
        Value::Byte(1),
        Value::Short(1),
        Value::Int(1),
        Value::Long(1),
        Value::Float(1.0),
        Value::Double(1.0),
        Value::ByteArray(vec![1]),
        Value::String(BString::from("s")),
        Value::List(List::Int(vec![1])),
        comp(&[("k", Value::Int(1))]),
        Value::IntArray(vec![1]),
        Value::LongArray(vec![1]),
    ] {
        let tag = element.tag() as u8;
        let list = List::try_from(vec![element]).expect("one element is homogeneous");
        let doc = comp(&[("l", Value::List(list))]);
        roundtrips(&format!("singleton list of tag {tag}"), &doc);
        assert_eq!(
            to_vec(&doc, Encoding::BigEndian).unwrap()[7],
            tag,
            "the element type byte must be the element's own tag"
        );
    }
}

#[test]
fn compound_keys_may_be_empty_or_contain_nul_bytes() {
    let doc = Value::Compound(Compound::from([
        (BString::from(""), Value::Int(1)),
        (BString::from(vec![b'a', 0x00, b'b']), Value::Int(2)),
        (BString::from(vec![0x00]), Value::Int(3)),
    ]));
    roundtrips("awkward keys", &doc);

    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    let map = back.as_compound().unwrap();
    assert_eq!(map.len(), 3, "all three keys must be distinct");
    assert_eq!(map.get(""), Some(&Value::Int(1)));
    assert_eq!(map.get(vec![b'a', 0x00, b'b']), Some(&Value::Int(2)));
}

#[test]
fn keys_differing_only_after_a_nul_stay_distinct() {
    let doc = Value::Compound(Compound::from([
        (BString::from(vec![b'k', 0x00, b'1']), Value::Byte(1)),
        (BString::from(vec![b'k', 0x00, b'2']), Value::Byte(2)),
    ]));
    let bytes = to_vec(&doc, Encoding::LittleEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
    assert_eq!(back.as_compound().unwrap().len(), 2);
    assert_eq!(back, doc);
}

#[test]
fn a_duplicate_of_a_different_tag_is_an_error_or_replaces_the_first() {
    let mut buf = vec![10u8, 0x00, 0x00];
    buf.extend_from_slice(&[3, 0x00, 0x01, b'd']);
    buf.extend_from_slice(&1i32.to_be_bytes());
    buf.extend_from_slice(&[10, 0x00, 0x01, b'd']);
    buf.extend_from_slice(&[4, 0x00, 0x01, b'x']);
    buf.extend_from_slice(&9i64.to_be_bytes());
    buf.push(0);
    buf.extend_from_slice(&[1, 0x00, 0x05, b'a', b'f', b't', b'e', b'r', 7]);
    buf.push(0);

    let err = from_reader::<Value>(&mut buf.as_slice(), Encoding::BigEndian).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::DuplicateKey { key, .. } if key == "d"));
    assert_eq!(err.offset(), Some(12));
    let back: Value = nbt::from_reader_with(
        &mut buf.as_slice(),
        Encoding::BigEndian,
        &nbt::DecodeOptions::new().with_allow_duplicate_keys(true),
    )
    .unwrap();
    let map = back.as_compound().unwrap();
    assert_eq!(map.get("d").map(Value::tag), Some(nbt::Tag::Compound));
    assert_eq!(
        map.get("after"),
        Some(&Value::Byte(7)),
        "the key after the duplicate must still decode"
    );
    assert_eq!(map.len(), 2);
}

#[test]
fn the_duplicate_rule_applies_inside_nested_compounds() {
    let mut buf = vec![10u8, 0x00, 0x00];
    buf.extend_from_slice(&[9, 0x00, 0x01, b'l', 10]);
    buf.extend_from_slice(&1i32.to_be_bytes());
    for n in [1i32, 2] {
        buf.extend_from_slice(&[3, 0x00, 0x01, b'd']);
        buf.extend_from_slice(&n.to_be_bytes());
    }
    buf.push(0);
    buf.push(0);

    let err = from_reader::<Value>(&mut buf.as_slice(), Encoding::BigEndian).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::DuplicateKey { key, .. } if key == "d"));
    assert_eq!(err.offset(), Some(21));
    let back: Value = nbt::from_reader_with(
        &mut buf.as_slice(),
        Encoding::BigEndian,
        &nbt::DecodeOptions::new().with_allow_duplicate_keys(true),
    )
    .unwrap();
    let list = back.as_compound().unwrap()[&BString::from("l")]
        .as_list()
        .unwrap();
    let inner = list.get_cloned(0).unwrap().into_compound().unwrap();
    assert_eq!(inner.len(), 1);
    assert_eq!(inner.get("d"), Some(&Value::Int(2)));
}

#[test]
fn containers_larger_than_the_preallocation_cap_roundtrip() {
    let doc = comp(&[
        (
            "bytes",
            Value::ByteArray((0..10_000).map(|i| (i % 251) as u8).collect()),
        ),
        ("ints", Value::IntArray((0..5_000).collect())),
        (
            "longs",
            Value::LongArray((0..5_000).map(i64::from).collect()),
        ),
        (
            "list",
            Value::List(List::Short((0..5_000i32).map(|i| i as i16).collect())),
        ),
    ]);
    roundtrips("large containers", &doc);
}

#[test]
fn a_compound_with_a_thousand_keys_roundtrips() {
    let mut map = Compound::new();
    for i in 0..1_000 {
        map.insert(BString::from(format!("key{i:04}")), Value::Int(i));
    }
    let doc = Value::Compound(map);
    roundtrips("wide compound", &doc);

    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back.as_compound().unwrap().len(), 1_000);
}

#[test]
fn a_key_at_the_string_length_limit_roundtrips() {
    let key = BString::from(vec![b'k'; i16::MAX as usize]);
    let doc = Value::Compound(Compound::from([(key, Value::Byte(1))]));
    roundtrips("max-length key", &doc);

    let key = BString::from(vec![b'k'; u16::MAX as usize]);
    let doc = Value::Compound(Compound::from([(key.clone(), Value::Byte(1))]));
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back.as_compound().unwrap().get(&key), Some(&Value::Byte(1)));
}

#[test]
fn a_document_one_container_below_the_depth_limit_roundtrips() {
    let mut inner = Value::Byte(1);
    for _ in 0..nbt::DecodeOptions::DEFAULT_MAX_DEPTH - 2 {
        inner = Value::List(List::try_from(vec![inner]).expect("a singleton"));
    }
    let doc = comp(&[("deep", inner)]);

    let bytes = to_vec(&doc, Encoding::BigEndian)
        .expect("a document below DecodeOptions::DEFAULT_MAX_DEPTH must encode");
    let back: Value =
        from_reader(&mut bytes.as_slice(), Encoding::BigEndian).expect("...and decode");
    assert_eq!(back, doc);
    assert_eq!(to_vec(&back, Encoding::BigEndian).unwrap(), bytes);
}

#[test]
fn nested_empty_compounds_roundtrip() {
    let doc = comp(&[("a", comp(&[("b", comp(&[("c", comp(&[]))]))]))]);
    roundtrips("nested empties", &doc);

    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    assert_eq!(bytes[bytes.len() - 4..], [0, 0, 0, 0]);
    assert_eq!(bytes[bytes.len() - 5], b'c');
}

#[test]
fn all_five_empty_containers_keep_their_tags() {
    let doc = comp(&[
        ("ba", Value::ByteArray(vec![])),
        ("ia", Value::IntArray(vec![])),
        ("la", Value::LongArray(vec![])),
        ("li", Value::List(List::End)),
        ("co", comp(&[])),
    ]);
    roundtrips("empty containers", &doc);

    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    let map = back.as_compound().unwrap();
    assert!(map[&BString::from("ba")].is_byte_array());
    assert!(map[&BString::from("ia")].is_int_array());
    assert!(map[&BString::from("la")].is_long_array());
    assert!(map[&BString::from("li")].is_list());
    assert!(map[&BString::from("co")].is_compound());
}

#[test]
fn empty_containers_nested_inside_a_list_roundtrip() {
    roundtrips(
        "empty list in list",
        &comp(&[("l", Value::List(List::List(vec![List::End])))]),
    );
    roundtrips(
        "empty compound in list",
        &comp(&[("l", Value::List(List::Compound(vec![map(&[])])))]),
    );
}

#[test]
fn wide_compounds_find_duplicates_and_keep_their_order() {
    for width in [15usize, 16, 17, 40] {
        let mut buf = vec![10u8, 0x00, 0x00];
        for i in 0..width {
            let key = format!("k{i}");
            buf.extend_from_slice(&[3, 0x00, u8::try_from(key.len()).unwrap()]);
            buf.extend_from_slice(key.as_bytes());
            buf.extend_from_slice(&i32::try_from(i).unwrap().to_be_bytes());
        }
        buf.extend_from_slice(&[10, 0x00, 0x02, b'k', b'3']);
        buf.extend_from_slice(&[1, 0x00, 0x01, b'x', 5, 0]);
        buf.push(0);

        let err = nbt::from_slice::<Value>(&buf, Encoding::BigEndian).unwrap_err();
        assert!(matches!(err.kind(), ErrorKind::DuplicateKey { key, .. } if key == "k3"));
        let back: Value = nbt::from_slice_with(
            &buf,
            Encoding::BigEndian,
            &nbt::DecodeOptions::new().with_allow_duplicate_keys(true),
        )
        .unwrap();
        let map = back.as_compound().unwrap();
        assert_eq!(map.len(), width);
        let keys: Vec<String> = map.keys().map(ToString::to_string).collect();
        let expected: Vec<String> = (0..width).map(|i| format!("k{i}")).collect();
        assert_eq!(keys, expected);
        assert_eq!(
            map.get_compound("k3").and_then(|c| c.get_byte("x")),
            Some(5)
        );
        assert_eq!(
            map.get_int(format!("k{}", width - 1)),
            Some(i32::try_from(width - 1).unwrap())
        );
    }
}
