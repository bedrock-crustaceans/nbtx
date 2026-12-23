use bstr::BString;
use nbt::{Compound, List, Tag, Value};

fn all_variants() -> Vec<Value> {
    vec![
        Value::Byte(1),
        Value::Short(2),
        Value::Int(3),
        Value::Long(4),
        Value::Float(5.0),
        Value::Double(6.0),
        Value::ByteArray(vec![7]),
        Value::String(BString::from("8")),
        Value::List(List::Byte(vec![9])),
        Value::Compound(Compound::from([(BString::from("k"), Value::Byte(10))])),
        Value::IntArray(vec![11]),
        Value::LongArray(vec![12]),
    ]
}

fn matching_predicates(v: &Value) -> Vec<u8> {
    let checks: [(u8, bool); 12] = [
        (1, v.is_byte()),
        (2, v.is_short()),
        (3, v.is_int()),
        (4, v.is_long()),
        (5, v.is_float()),
        (6, v.is_double()),
        (7, v.is_byte_array()),
        (8, v.is_string()),
        (9, v.is_list()),
        (10, v.is_compound()),
        (11, v.is_int_array()),
        (12, v.is_long_array()),
    ];
    checks
        .iter()
        .filter(|(_, hit)| *hit)
        .map(|(id, _)| *id)
        .collect()
}

fn matching_accessors(v: &Value) -> Vec<u8> {
    let checks: [(u8, bool); 12] = [
        (1, v.as_byte().is_some()),
        (2, v.as_short().is_some()),
        (3, v.as_int().is_some()),
        (4, v.as_long().is_some()),
        (5, v.as_float().is_some()),
        (6, v.as_double().is_some()),
        (7, v.as_byte_array().is_some()),
        (8, v.as_bstr().is_some()),
        (9, v.as_list().is_some()),
        (10, v.as_compound().is_some()),
        (11, v.as_int_array().is_some()),
        (12, v.as_long_array().is_some()),
    ];
    checks
        .iter()
        .filter(|(_, hit)| *hit)
        .map(|(id, _)| *id)
        .collect()
}

#[test]
fn each_is_predicate_matches_exactly_one_variant() {
    for v in all_variants() {
        assert_eq!(
            matching_predicates(&v),
            vec![v.tag() as u8],
            "{v:?}: exactly one is_* predicate must hold, and it must be its own"
        );
    }
}

#[test]
fn each_as_accessor_matches_exactly_one_variant() {
    for v in all_variants() {
        assert_eq!(
            matching_accessors(&v),
            vec![v.tag() as u8],
            "{v:?}: exactly one as_* accessor must return Some"
        );
    }
}

#[test]
fn as_accessors_return_the_real_payload() {
    assert_eq!(Value::Byte(-1).as_byte(), Some(-1i8));
    assert_eq!(Value::Short(-2).as_short(), Some(-2i16));
    assert_eq!(Value::Int(-3).as_int(), Some(-3i32));
    assert_eq!(Value::Long(-4).as_long(), Some(-4i64));
    assert_eq!(Value::Float(1.5).as_float(), Some(1.5f32));
    assert_eq!(Value::Double(2.5).as_double(), Some(2.5f64));
    assert_eq!(
        Value::String(BString::from("hi")).as_bstr(),
        Some(BString::from("hi").as_ref())
    );
    assert_eq!(
        Value::ByteArray(vec![1, 2]).as_byte_array(),
        Some(&[1u8, 2][..])
    );
    assert_eq!(
        Value::IntArray(vec![1, 2]).as_int_array(),
        Some(&[1i32, 2][..])
    );
    assert_eq!(
        Value::LongArray(vec![1, 2]).as_long_array(),
        Some(&[1i64, 2][..])
    );
    assert_eq!(Value::List(List::Byte(vec![1])).as_list().unwrap().len(), 1);
    assert_eq!(
        Value::Compound(Compound::new())
            .as_compound()
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn into_accessors_return_the_value_unchanged_on_a_mismatch() {
    assert_eq!(Value::Int(7).into_int(), Ok(7));
    assert_eq!(Value::Byte(7).into_int(), Err(Value::Byte(7)));

    let original = Value::Compound(Compound::from([(BString::from("k"), Value::Long(9))]));
    let Err(returned) = original.clone().into_list() else {
        panic!("a Compound must not convert into a List");
    };
    assert_eq!(returned, original);
}

#[test]
fn each_into_accessor_succeeds_only_for_its_own_variant() {
    for v in all_variants() {
        let d = v.tag() as u8;
        let results: [(u8, bool); 12] = [
            (1, v.clone().into_byte().is_ok()),
            (2, v.clone().into_short().is_ok()),
            (3, v.clone().into_int().is_ok()),
            (4, v.clone().into_long().is_ok()),
            (5, v.clone().into_float().is_ok()),
            (6, v.clone().into_double().is_ok()),
            (7, v.clone().into_byte_array().is_ok()),
            (8, v.clone().into_bstring().is_ok()),
            (9, v.clone().into_list().is_ok()),
            (10, v.clone().into_compound().is_ok()),
            (11, v.clone().into_int_array().is_ok()),
            (12, v.clone().into_long_array().is_ok()),
        ];
        let hits: Vec<u8> = results
            .iter()
            .filter(|(_, ok)| *ok)
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(hits, vec![d], "{v:?}: exactly one into_* must succeed");
    }
}

#[test]
fn tag_matches_the_wire_numbering() {
    let expected = [
        Tag::Byte,
        Tag::Short,
        Tag::Int,
        Tag::Long,
        Tag::Float,
        Tag::Double,
        Tag::ByteArray,
        Tag::String,
        Tag::List,
        Tag::Compound,
        Tag::IntArray,
        Tag::LongArray,
    ];
    for (v, ty) in all_variants().iter().zip(expected) {
        assert_eq!(v.tag() as u8, ty as u8, "{v:?} vs {ty}");
    }
    assert_eq!(Tag::End as u8, 0);
    assert!(all_variants().iter().all(|v| v.tag() as u8 != 0));
}

#[test]
fn tag_displays_a_name_for_every_tag() {
    let names = [
        (Tag::End, "end"),
        (Tag::Byte, "byte"),
        (Tag::Short, "short"),
        (Tag::Int, "int"),
        (Tag::Long, "long"),
        (Tag::Float, "float"),
        (Tag::Double, "double"),
        (Tag::ByteArray, "byte array"),
        (Tag::String, "string"),
        (Tag::List, "list"),
        (Tag::Compound, "compound"),
        (Tag::IntArray, "int array"),
        (Tag::LongArray, "long array"),
    ];
    for (ty, name) in names {
        assert_eq!(ty.to_string(), name);
    }
}

#[test]
fn partial_eq_against_rust_scalars_is_tag_aware() {
    assert!(Value::Byte(1) == 1i8);
    assert!(Value::Short(1) == 1i16);
    assert!(Value::Int(1) == 1i32);
    assert!(Value::Long(1) == 1i64);
    assert!(Value::Float(1.5) == 1.5f32);
    assert!(Value::Double(1.5) == 1.5f64);

    assert!(Value::Int(1) != 2i32);
    assert!(Value::Int(1) != 1i64);
    assert!(Value::Long(1) != 1i32);
    assert!(Value::Float(1.0) != 1.0f64);
}

#[test]
fn partial_eq_compares_like_with_like() {
    let bytes: &[u8] = &[1, 2];
    let ints: &[i32] = &[1, 2];
    let longs: &[i64] = &[1, 2];
    let items = List::Byte(vec![1]);

    assert!(Value::ByteArray(vec![1, 2]) == bytes);
    assert!(Value::ByteArray(vec![1, 2]) == vec![1u8, 2]);
    assert!(Value::ByteArray(vec![1, 2]) == nbt::ByteArray(vec![1, 2]));
    assert!(Value::IntArray(vec![1, 2]) == nbt::IntArray(vec![1, 2]));
    assert!(Value::LongArray(vec![1, 2]) == nbt::LongArray(vec![1, 2]));
    assert!(Value::List(List::Int(vec![1, 2])) == ints);
    assert!(Value::List(List::Long(vec![1, 2])) == longs);
    assert!(Value::List(List::Byte(vec![1, -1])) == vec![1i8, -1]);
    assert!(Value::List(List::Double(vec![f64::NAN])) == vec![f64::NAN]);
    assert!(List::Short(vec![3]) == vec![3i16]);

    assert!(Value::IntArray(vec![1, 2]) != ints);
    assert!(Value::LongArray(vec![1, 2]) != longs);
    assert!(Value::List(List::Int(vec![1, 2])) != nbt::IntArray(vec![1, 2]));
    assert!(Value::List(List::Byte(vec![1, 2])) != bytes);
    assert!(Value::ByteArray(vec![1, 2]) != vec![1i8, 2]);
    assert!(Value::List(List::End) != Vec::<i32>::new());
    assert!(Value::List(List::Byte(vec![1])) == items);
    let list_ref = &Value::List(List::Byte(vec![1]));
    assert!(list_ref == items);
    assert!(Value::String(BString::from("hi")) == "hi");

    assert!(Value::IntArray(vec![1, 2]) != items);
    assert!(Value::ByteArray(vec![1, 2]) != ints);
    assert!(Value::String(BString::from("hi")) != "ho");
}

#[test]
fn partial_eq_against_a_bare_compound() {
    let map = Compound::from([(BString::from("k"), Value::Int(1))]);
    assert!(Value::Compound(map.clone()) == map);
    assert!(Value::Int(1) != map);
}

#[test]
fn partial_eq_works_through_references() {
    let v = Value::Int(5);
    let r: &Value = &v;
    assert!(r == 5i32);
    assert!(r != 6i32);

    let mut owned = Value::String(BString::from("hi"));
    let m: &mut Value = &mut owned;
    assert!(m == "hi");

    let list = Value::List(List::Byte(vec![1, 2]));
    assert!(
        list.as_list()
            .unwrap()
            .iter_cloned()
            .all(|item| item.is_byte())
    );
}

#[test]
fn value_equality_never_crosses_tags() {
    let ints = Value::IntArray(vec![1]);
    let list = Value::List(List::Int(vec![1]));
    assert_ne!(ints, list);
    assert_ne!(list, ints);
    assert_ne!(Value::Byte(0), Value::Short(0));
    assert_ne!(Value::Float(1.0), Value::Double(1.0));
    assert_ne!(
        Value::ByteArray(vec![b'h', b'i']),
        Value::String(BString::from("hi"))
    );
}

#[test]
fn nan_equals_itself_so_value_can_be_eq() {
    assert_eq!(Value::Double(f64::NAN), Value::Double(f64::NAN));
    assert_eq!(Value::Float(f32::NAN), Value::Float(f32::NAN));

    let quiet = Value::Double(f64::NAN);
    let odd = Value::Double(f64::from_bits(0x7ff8_0000_0001_2345));
    assert_eq!(quiet, odd);
    assert_ne!(
        quiet.as_double().unwrap().to_bits(),
        odd.as_double().unwrap().to_bits(),
        "equal, but not the same bits"
    );

    assert_eq!(Value::Double(f64::NAN), f64::NAN);
    assert_eq!(Value::Float(f32::NAN), f32::NAN);
    assert_eq!(&Value::Float(f32::NAN), f32::NAN);
    assert_ne!(Value::Double(f64::NAN), Value::Double(1.0));
    assert_ne!(Value::Double(f64::NAN), 1.0f64);
    assert_eq!(
        Value::List(List::Float(vec![f32::NAN])),
        Value::List(List::Float(vec![f32::NAN]))
    );
}

#[test]
fn hash_agrees_with_equality_for_signed_zero() {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn digest(v: &Value) -> u64 {
        let mut h = DefaultHasher::new();
        v.hash(&mut h);
        h.finish()
    }

    assert_eq!(Value::Float(0.0), Value::Float(-0.0));
    assert_eq!(digest(&Value::Float(0.0)), digest(&Value::Float(-0.0)));
    assert_eq!(Value::Double(0.0), Value::Double(-0.0));
    assert_eq!(digest(&Value::Double(0.0)), digest(&Value::Double(-0.0)));

    let a = Value::Compound(Compound::from([(BString::from("k"), Value::Int(1))]));
    let b = Value::Compound(Compound::from([(BString::from("k"), Value::Int(1))]));
    assert_eq!(a, b);
    assert_eq!(digest(&a), digest(&b));

    let quiet = Value::Double(f64::NAN);
    let odd = Value::Double(f64::from_bits(0x7ff8_0000_0001_2345));
    assert_eq!(quiet, odd);
    assert_eq!(digest(&quiet), digest(&odd));
}

#[test]
fn value_can_key_a_hash_map_and_a_hash_set() {
    use std::collections::{HashMap, HashSet};

    let mut counts: HashMap<Value, u32> = HashMap::new();
    for v in [
        Value::Int(1),
        Value::Int(1),
        Value::Long(1),
        Value::String(BString::from("a")),
        Value::List(List::Byte(vec![1])),
        Value::Compound(Compound::from([(BString::from("k"), Value::Int(1))])),
    ] {
        *counts.entry(v).or_default() += 1;
    }
    assert_eq!(counts[&Value::Int(1)], 2);
    assert_eq!(counts[&Value::Long(1)], 1);
    assert_eq!(counts.len(), 5);

    let rebuilt = Value::Compound(Compound::from([(BString::from("k"), Value::Int(1))]));
    assert_eq!(counts[&rebuilt], 1);

    let mut set: HashSet<Value> = HashSet::new();
    assert!(set.insert(Value::Double(f64::NAN)));
    assert!(!set.insert(Value::Double(f64::NAN)));
    assert!(set.contains(&Value::Double(f64::from_bits(0x7ff8_0000_0001_2345))));
    assert!(set.insert(Value::Float(0.0)));
    assert!(!set.insert(Value::Float(-0.0)));
    assert_eq!(set.len(), 2);
}

#[test]
fn hash_digests_whole_documents_and_separates_the_tags() {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn digest(v: &Value) -> u64 {
        let mut h = DefaultHasher::new();
        v.hash(&mut h);
        h.finish()
    }

    let doc = Value::Compound(Compound::from([
        (BString::from("a"), Value::Int(1)),
        (BString::from("b"), Value::List(List::Byte(vec![2]))),
    ]));
    assert_eq!(digest(&doc), digest(&doc.clone()));

    assert_ne!(digest(&Value::Int(1)), digest(&Value::Long(1)));
    assert_ne!(digest(&Value::Byte(1)), digest(&Value::Short(1)));
    assert_ne!(
        digest(&Value::IntArray(vec![1, 2])),
        digest(&Value::IntArray(vec![2, 1]))
    );
}

#[test]
fn from_conversions_all_produce_a_string_tag() {
    assert_eq!(Value::from("hi"), Value::String(BString::from("hi")));
    assert_eq!(
        Value::from(String::from("hi")),
        Value::String(BString::from("hi"))
    );
    assert_eq!(
        Value::from(BString::from("hi")),
        Value::String(BString::from("hi"))
    );
    let raw = BString::from(vec![0xffu8, 0xfe]);
    assert!(Value::from(raw.clone()).is_string());
    assert_eq!(Value::from(raw.clone()).as_bstr(), Some(raw.as_ref()));
}

#[test]
fn clone_is_deep() {
    let original = Value::Compound(Compound::from([(
        BString::from("l"),
        Value::List(List::Compound(vec![Compound::from([(
            BString::from("n"),
            Value::Int(1),
        )])])),
    )]));
    let mut copy = original.clone();
    assert_eq!(copy, original);

    let Value::Compound(map) = &mut copy else {
        unreachable!()
    };
    map.insert(BString::from("added"), Value::Byte(1));
    assert_ne!(copy, original);
    assert_eq!(original.as_compound().unwrap().len(), 1);
}

#[test]
fn compound_supports_the_map_operations_the_codecs_rely_on() {
    let mut m = Compound::new();
    assert!(m.is_empty());
    assert!(m.insert(BString::from("a"), Value::Int(1)).is_none());
    assert_eq!(
        m.insert(BString::from("a"), Value::Int(2)),
        Some(Value::Int(1))
    );
    assert_eq!(m.len(), 1);
    assert!(m.contains_key("a"));
    assert_eq!(m.get("a"), Some(&Value::Int(2)));
    assert_eq!(m.get("missing"), None);

    m.entry("a").or_insert(Value::Int(99));
    assert_eq!(m.get("a"), Some(&Value::Int(2)));

    let raw = BString::from(vec![0xffu8, 0x00, 0xfe]);
    m.insert(raw.clone(), Value::Byte(1));
    assert_eq!(m.get(&raw), Some(&Value::Byte(1)));
}

#[test]
fn clearing_a_compound_empties_it_at_any_size() {
    for len in [1, 100] {
        let mut m: Compound = (0..len).map(|i| (i.to_string(), Value::Int(i))).collect();
        m.clear();
        assert!(m.is_empty(), "{len}");
        assert_eq!(m.get("0"), None, "{len}");
    }
}

#[test]
fn compound_mutable_getters_edit_nested_containers() {
    let mut m = nbt::compound! {
        "list" => nbt::List::from(vec![1, 2]),
        "compound" => nbt::compound! { "a" => 1 },
    };
    m.get_list_mut("list").unwrap().push(3).unwrap();
    m.get_compound_mut("compound").unwrap().insert("b", 2);
    assert_eq!(m.get_list("list"), Some(&nbt::List::from(vec![1, 2, 3])));
    assert_eq!(m.get_compound("compound").unwrap().get_int("b"), Some(2));
    assert!(m.get_list_mut("compound").is_none());
    assert!(m.get_compound_mut("list").is_none());
}

#[test]
fn compound_entries_expose_their_key() {
    use nbt::compound::Entry;

    let mut m = nbt::compound! { "present" => 1 };
    let entry = m.entry("present");
    assert_eq!(entry.key(), "present");
    let Entry::Occupied(occupied) = entry else {
        panic!("the key is present");
    };
    assert_eq!(occupied.key(), "present");

    let entry = m.entry("absent");
    assert_eq!(entry.key(), "absent");
    let Entry::Vacant(vacant) = entry else {
        panic!("the key is absent");
    };
    assert_eq!(vacant.key(), "absent");
    assert_eq!(vacant.into_key(), "absent");
    assert_eq!(m.len(), 1);
}

#[test]
fn compound_debug_lists_its_entries() {
    let m = nbt::compound! { "a" => 1, "b" => "x" };
    assert_eq!(format!("{m:?}"), r#"{"a": Int(1), "b": String("x")}"#);
}

#[test]
fn compound_preserves_insertion_order() {
    let mut m = Compound::new();
    for k in ["z", "a", "m"] {
        m.insert(BString::from(k), Value::Int(0));
    }
    let keys: Vec<String> = m.keys().map(ToString::to_string).collect();
    assert_eq!(
        keys,
        ["z", "a", "m"],
        "insertion order must not be sorted away"
    );
}

#[test]
fn compound_remove_and_reinsert_keep_order() {
    let mut m = Compound::new();
    for k in ["z", "a", "m", "b"] {
        m.insert(k, Value::Int(0));
    }
    assert_eq!(m.remove("a"), Some(Value::Int(0)));
    m.insert("z", Value::Int(1));
    let keys: Vec<String> = m.keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["z", "m", "b"]);
    assert_eq!(m["z"], 1i32);
}

#[test]
fn debug_output_names_the_variant_and_its_payload() {
    assert_eq!(format!("{:?}", Value::Byte(1)), "Byte(1)");
    assert_eq!(
        format!("{:?}", Value::IntArray(vec![1, 2])),
        "IntArray([1, 2])"
    );
    assert!(format!("{:?}", Value::String(BString::from("hi"))).contains("hi"));
    let raw = format!("{:?}", Value::String(BString::from(vec![0xffu8])));
    assert!(raw.starts_with("String("));
}

#[test]
fn hash_ignores_compound_key_order_because_equality_does() {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn digest(v: &Value) -> u64 {
        let mut h = DefaultHasher::new();
        v.hash(&mut h);
        h.finish()
    }

    let ab = Compound::from_iter([
        (BString::from("a"), Value::Int(1)),
        (BString::from("b"), Value::String("x".into())),
    ]);
    let ba = Compound::from_iter([
        (BString::from("b"), Value::String("x".into())),
        (BString::from("a"), Value::Int(1)),
    ]);
    assert_eq!(Value::Compound(ab.clone()), Value::Compound(ba.clone()));
    assert_eq!(
        digest(&Value::Compound(ab.clone())),
        digest(&Value::Compound(ba.clone()))
    );

    let in_list_ab = Value::List(List::Compound(vec![ab.clone()]));
    let in_list_ba = Value::List(List::Compound(vec![ba.clone()]));
    assert_eq!(in_list_ab, in_list_ba);
    assert_eq!(digest(&in_list_ab), digest(&in_list_ba));

    let nested_ab = Value::Compound(Compound::from_iter([(
        BString::from("inner"),
        Value::Compound(ab),
    )]));
    let nested_ba = Value::Compound(Compound::from_iter([(
        BString::from("inner"),
        Value::Compound(ba),
    )]));
    assert_eq!(nested_ab, nested_ba);
    assert_eq!(digest(&nested_ab), digest(&nested_ba));

    let other = Value::Compound(Compound::from_iter([
        (BString::from("a"), Value::Int(2)),
        (BString::from("b"), Value::String("x".into())),
    ]));
    assert_ne!(digest(&nested_ab), digest(&other));
}

#[test]
fn from_impls_cover_scalars_bool_and_arrays() {
    assert_eq!(Value::from(1i8), Value::Byte(1));
    assert_eq!(Value::from(2i16), Value::Short(2));
    assert_eq!(Value::from(3i32), Value::Int(3));
    assert_eq!(Value::from(4i64), Value::Long(4));
    assert_eq!(Value::from(1.5f32), Value::Float(1.5));
    assert_eq!(Value::from(2.5f64), Value::Double(2.5));
    assert_eq!(Value::from(true), Value::Byte(1));
    assert_eq!(Value::from(false), Value::Byte(0));
    assert_eq!(Value::from(vec![1u8, 2]), Value::ByteArray(vec![1, 2]));
    assert_eq!(Value::from(&[1u8, 2][..]), Value::ByteArray(vec![1, 2]));
    assert_eq!(Value::from([1u8, 2]), Value::ByteArray(vec![1, 2]));
    assert_eq!(Value::from(vec![1i8]), Value::List(List::Byte(vec![1])));
    assert_eq!(Value::from(vec![1i16]), Value::List(List::Short(vec![1])));
    assert_eq!(Value::from(vec![1i32]), Value::List(List::Int(vec![1])));
    assert_eq!(Value::from(vec![1i64]), Value::List(List::Long(vec![1])));
    assert_eq!(Value::from([1.0f32]), Value::List(List::Float(vec![1.0])));
    assert_eq!(
        Value::from(&[1.0f64][..]),
        Value::List(List::Double(vec![1.0]))
    );
    assert_eq!(
        Value::from(vec!["a"]),
        Value::List(List::String(vec!["a".into()]))
    );
    assert_eq!(
        Value::from(vec![vec![1u8]]),
        Value::List(List::ByteArray(vec![vec![1]]))
    );
    assert_eq!(
        Value::from(vec![nbt::IntArray(vec![1])]),
        Value::List(List::IntArray(vec![vec![1]]))
    );
    assert_eq!(
        Value::from(nbt::ByteArray(vec![1])),
        Value::ByteArray(vec![1])
    );
    assert_eq!(
        Value::from(nbt::IntArray(vec![1])),
        Value::IntArray(vec![1])
    );
    assert_eq!(
        Value::from(nbt::LongArray(vec![1])),
        Value::LongArray(vec![1])
    );
    assert_eq!(
        Value::from(List::Int(vec![1])),
        Value::List(List::Int(vec![1]))
    );
}

#[test]
fn derived_accessors_widen_and_decode() {
    assert_eq!(Value::Byte(2).as_bool(), Some(true));
    assert_eq!(Value::Byte(0).as_bool(), Some(false));
    assert_eq!(Value::Int(2).as_bool(), None);
    assert_eq!(Value::Short(-3).as_i64(), Some(-3));
    assert_eq!(Value::Long(7).as_i64(), Some(7));
    assert_eq!(Value::Float(1.5).as_f64(), Some(1.5));
    assert_eq!(Value::Double(1.5).as_f64(), Some(1.5));
    assert_eq!(Value::Byte(-2).as_f64(), Some(-2.0));
    assert_eq!(Value::Short(3).as_f64(), Some(3.0));
    assert_eq!(Value::Int(1).as_f64(), Some(1.0));
    assert_eq!(Value::Long(i64::MAX).as_f64(), Some(2f64.powi(63)));
    assert_eq!(Value::from("1").as_f64(), None);
    assert_eq!(Value::from("hi").as_str(), Some("hi"));
    assert_eq!(Value::from(BString::from(vec![0xffu8])).as_str(), None);
}

#[test]
fn mutable_accessors_edit_in_place() {
    let mut v = Value::Int(1);
    *v.as_int_mut().unwrap() += 1;
    assert_eq!(v, 2i32);
    assert!(v.as_byte_mut().is_none());

    let mut arr = Value::IntArray(vec![1]);
    arr.as_int_array_mut().unwrap().push(2);
    assert_eq!(arr, nbt::IntArray(vec![1, 2]));
}

#[test]
fn compound_values_support_get_index_and_typed_getters() {
    let mut v = Value::from_iter([("a", Value::Int(1)), ("b", Value::from("x"))]);
    assert_eq!(v.get("a"), Some(&Value::Int(1)));
    assert_eq!(v.get("zz"), None);
    *v.get_mut("a").unwrap() = Value::Int(5);

    let c = v.as_compound().unwrap();
    assert_eq!(c["a"], 5i32);
    assert_eq!(c.get_int("a"), Some(5));
    assert_eq!(c.get_i64("a"), Some(5));
    assert_eq!(c.get_str("b"), Some("x"));
    assert_eq!(c.get_byte("a"), None);
    assert!(Value::Int(1).get("a").is_none());
}

#[test]
fn compound_macro_builds_an_ordered_compound() {
    let c = nbt::compound! { "b" => 1i32, "a" => "x" };
    let keys: Vec<String> = c.keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["b", "a"]);
    assert_eq!(c.get_int("b"), Some(1));
    assert_eq!(c.get_str("a"), Some("x"));
}

#[cfg(feature = "snbt")]
#[test]
fn display_and_from_str_round_trip_through_snbt() {
    let v = Value::from_iter([("a", Value::Int(1)), ("b", Value::from("x"))]);
    let text = v.to_string();
    let back: Value = text.parse().unwrap();
    assert_eq!(back, v);
    assert_eq!(Value::Int(5).to_string(), "5");
}

#[test]
fn get_index_of_follows_the_entry_order() {
    for len in [3usize, 16, 17, 40] {
        let mut c: Compound = (0..len).map(|i| (format!("k{i}"), i as i32)).collect();
        assert_eq!(c.get_index_of("k2"), Some(2));
        assert_eq!(c.get_index_of("missing"), None);
        c.remove("k1");
        for (i, key) in c.keys().enumerate() {
            assert_eq!(c.get_index_of(key), Some(i));
        }
    }
}
