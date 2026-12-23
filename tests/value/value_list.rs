use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use bstr::BString;
use nbt::{Compound, ErrorKind, List, Tag, Value};

fn compound(key: &str, value: Value) -> Compound {
    Compound::from_iter([(BString::from(key), value)])
}

fn all_variants() -> Vec<List> {
    vec![
        List::Byte(vec![1]),
        List::Short(vec![2]),
        List::Int(vec![3]),
        List::Long(vec![4]),
        List::Float(vec![5.0]),
        List::Double(vec![6.0]),
        List::ByteArray(vec![vec![7]]),
        List::String(vec![BString::from("8")]),
        List::List(vec![List::Byte(vec![9])]),
        List::Compound(vec![compound("k", Value::Byte(10))]),
        List::IntArray(vec![vec![11]]),
        List::LongArray(vec![vec![12]]),
    ]
}

fn hash_of<T: Hash>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

#[test]
fn element_type_matches_the_wire_tag() {
    assert_eq!(List::End.element_tag(), Tag::End);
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
    for (list, tag) in all_variants().iter().zip(expected) {
        assert_eq!(list.element_tag(), tag, "{list:?}");
    }
}

#[test]
fn an_empty_typed_list_keeps_its_element_type() {
    let empty = List::Byte(Vec::new());
    assert_eq!(empty.element_tag(), Tag::Byte);
    assert!(empty.is_empty());
    assert_eq!(empty.len(), 0);
}

#[test]
fn len_and_is_empty_count_elements() {
    assert_eq!(List::End.len(), 0);
    assert!(List::End.is_empty());

    let list = List::Int(vec![1, 2, 3]);
    assert_eq!(list.len(), 3);
    assert!(!list.is_empty());
}

#[test]
fn try_from_types_a_homogeneous_vec() {
    let list = List::try_from(vec![Value::Byte(1), Value::Byte(2)]).expect("homogeneous");
    assert_eq!(list, List::Byte(vec![1, 2]));
    assert_eq!(list.element_tag(), Tag::Byte);
}

#[test]
fn try_from_an_empty_vec_is_the_end_list() {
    let list = List::try_from(Vec::<Value>::new()).expect("empty is fine");
    assert_eq!(list, List::End);
    assert_eq!(list.element_tag(), Tag::End);
}

#[test]
fn try_from_a_mixed_vec_is_heterogeneous() {
    let err = List::try_from(vec![
        Value::Byte(1),
        Value::Byte(2),
        Value::String(BString::from("x")),
        Value::Int(9),
    ])
    .expect_err("a mixture cannot be a list");
    match err.kind() {
        ErrorKind::HeterogeneousList {
            expected, found, ..
        } => {
            assert_eq!(*expected, Tag::Byte, "the first element's tag");
            assert_eq!(*found, Tag::String, "the *first* tag that differed");
        }
        other => panic!("expected HeterogeneousList, got {other:?}"),
    }
}

#[test]
fn try_from_types_nested_lists_independently() {
    let list = List::try_from(vec![
        Value::from(List::Byte(vec![1])),
        Value::from(List::String(vec![BString::from("x")])),
        Value::from(List::End),
    ])
    .expect("all three are lists");
    assert_eq!(
        list,
        List::List(vec![
            List::Byte(vec![1]),
            List::String(vec![BString::from("x")]),
            List::End,
        ])
    );
}

#[test]
fn push_onto_end_adopts_the_element_type() {
    let mut list = List::End;
    list.push(Value::Short(7)).expect("adopts Short");
    assert_eq!(list.element_tag(), Tag::Short);
    list.push(Value::Short(8)).expect("same type");
    assert_eq!(list, List::Short(vec![7, 8]));
}

#[test]
fn push_of_a_foreign_tag_is_rejected() {
    let mut list = List::Byte(vec![1]);
    let err = list
        .push(Value::Int(2))
        .expect_err("an Int is not a Byte element");
    assert_eq!(err.value, Value::Int(2));
    assert_eq!(err.expected, Tag::Byte);
    match nbt::Error::from(err).kind() {
        ErrorKind::HeterogeneousList {
            expected, found, ..
        } => {
            assert_eq!(*expected, Tag::Byte);
            assert_eq!(*found, Tag::Int);
        }
        other => panic!("expected HeterogeneousList, got {other:?}"),
    }
    assert_eq!(list, List::Byte(vec![1]), "the push left no trace");
}

#[test]
fn default_is_the_end_list() {
    let mut list = List::default();
    assert_eq!(list, List::End);
    list.push(Value::Double(1.5)).expect("adopts Double");
    assert_eq!(list, List::Double(vec![1.5]));
}

#[test]
fn get_cloned_boxes_one_element_back_into_a_value() {
    let list = List::Long(vec![10, 20, 30]);
    assert_eq!(list.get_cloned(0), Some(Value::Long(10)));
    assert_eq!(list.get_cloned(2), Some(Value::Long(30)));
    assert_eq!(list.get_cloned(3), None);
    assert_eq!(List::End.get_cloned(0), None);
}

#[test]
fn get_cloned_boxes_container_elements_too() {
    let list = List::List(vec![List::Byte(vec![1])]);
    assert_eq!(list.get_cloned(0), Some(Value::from(List::Byte(vec![1]))));

    let map = compound("k", Value::Byte(1));
    let list = List::Compound(vec![map.clone()]);
    assert_eq!(list.get_cloned(0), Some(Value::Compound(map)));
}

#[test]
fn iter_and_into_iter_agree() {
    let list = List::Int(vec![1, 2, 3]);
    let expected = vec![Value::Int(1), Value::Int(2), Value::Int(3)];

    assert_eq!(list.iter_cloned().collect::<Vec<_>>(), expected);
    assert_eq!(list.iter_cloned().len(), 3, "the iterator knows its length");
    assert_eq!(list.into_iter().collect::<Vec<_>>(), expected);
}

#[test]
fn the_end_list_iterates_empty() {
    assert_eq!(List::End.iter_cloned().count(), 0);
    assert_eq!(List::End.into_iter().count(), 0);
}

#[test]
fn iter_cloned_matches_into_iter() {
    for list in all_variants() {
        let cloned: Vec<Value> = list.iter_cloned().collect();
        assert_eq!(
            cloned,
            list.clone().into_iter().collect::<Vec<_>>(),
            "{list:?}"
        );
    }
}

#[test]
fn both_list_iterators_are_double_ended_and_fused() {
    let list = List::String(vec![
        BString::from("a"),
        BString::from("b"),
        BString::from("c"),
    ]);
    let forwards: Vec<Value> = list.iter_cloned().collect();
    let mut backwards = forwards.clone();
    backwards.reverse();

    assert_eq!(list.iter_cloned().rev().collect::<Vec<_>>(), backwards);
    assert_eq!(
        list.clone().into_iter().rev().collect::<Vec<_>>(),
        backwards
    );

    let mut it = list.iter_cloned();
    assert_eq!(it.next(), Some(Value::String(BString::from("a"))));
    assert_eq!(it.next_back(), Some(Value::String(BString::from("c"))));
    assert_eq!(it.len(), 1);
    assert_eq!(it.next_back(), Some(Value::String(BString::from("b"))));
    assert_eq!(it.next(), None);
    assert_eq!(it.next_back(), None, "and stays exhausted");

    let mut owned = List::End.into_iter();
    assert_eq!(owned.next(), None);
    assert_eq!(owned.next_back(), None);
}

#[test]
fn collected_values_round_trip_through_try_from() {
    for list in all_variants() {
        let values: Vec<Value> = list.clone().into_iter().collect();
        let back = List::try_from(values).expect("still homogeneous");
        assert_eq!(back, list, "{list:?}");
    }
}

#[test]
fn exactly_one_accessor_matches_each_variant() {
    for (i, list) in all_variants().iter().enumerate() {
        let hits: [bool; 12] = [
            list.as_bytes().is_some(),
            list.as_shorts().is_some(),
            list.as_ints().is_some(),
            list.as_longs().is_some(),
            list.as_floats().is_some(),
            list.as_doubles().is_some(),
            list.as_byte_arrays().is_some(),
            list.as_strings().is_some(),
            list.as_lists().is_some(),
            list.as_compounds().is_some(),
            list.as_int_arrays().is_some(),
            list.as_long_arrays().is_some(),
        ];
        let matched: Vec<usize> = hits
            .iter()
            .enumerate()
            .filter(|(_, hit)| **hit)
            .map(|(j, _)| j)
            .collect();
        assert_eq!(matched, vec![i], "{list:?}");
    }
}

#[test]
fn into_accessors_return_the_payload_or_the_list() {
    assert_eq!(List::Int(vec![1, 2]).into_ints(), Ok(vec![1, 2]));
    assert_eq!(
        List::Int(vec![1, 2]).into_bytes(),
        Err(List::Int(vec![1, 2]))
    );
}

#[test]
fn an_empty_list_of_any_tag_has_no_elements_of_every_type() {
    for tag in [Tag::End, Tag::Byte, Tag::Compound] {
        let list = List::empty(tag);
        assert_eq!(list.as_ints(), Some(&[][..]));
        assert_eq!(list.as_compounds(), Some(&[][..]));
        assert_eq!(list.clone().into_strings(), Ok(Vec::new()));
        assert_ne!(list, Vec::<i32>::new());
        assert!(list.clone().as_ints_mut().is_none());
    }
}

#[test]
fn from_vec_builds_the_matching_variant() {
    assert_eq!(List::from(vec![1_i8]), List::Byte(vec![1]));
    assert_eq!(List::from(vec![1_i16]), List::Short(vec![1]));
    assert_eq!(List::from(vec![1_i32]), List::Int(vec![1]));
    assert_eq!(List::from(vec![1_i64]), List::Long(vec![1]));
    assert_eq!(List::from(vec![1.0_f32]), List::Float(vec![1.0]));
    assert_eq!(List::from(vec![1.0_f64]), List::Double(vec![1.0]));
    assert_eq!(
        List::from(vec![BString::from("a")]),
        List::String(vec![BString::from("a")])
    );
    assert_eq!(
        List::from(vec![compound("k", Value::Byte(1))]),
        List::Compound(vec![compound("k", Value::Byte(1))])
    );
    assert_eq!(List::from(vec![List::End]), List::List(vec![List::End]));
    assert_eq!(List::from([1_i8, 2]), List::Byte(vec![1, 2]));
    assert_eq!(
        List::from(&["a"][..]),
        List::String(vec![BString::from("a")])
    );
    assert_eq!(List::from(vec![vec![1_u8]]), List::ByteArray(vec![vec![1]]));
    assert_eq!(
        List::from(vec![nbt::ByteArray(vec![1])]),
        List::ByteArray(vec![vec![1]])
    );
    assert_eq!(
        List::from(vec![nbt::LongArray(vec![1])]),
        List::LongArray(vec![vec![1]])
    );
}

#[test]
fn a_list_converts_into_a_value() {
    let value = Value::from(List::Byte(vec![1, 2]));
    assert!(value.is_list(), "a typed list is a `List` tag");
    assert_eq!(value.into_list().expect("a list").len(), 2);
}

#[test]
fn end_is_not_an_empty_typed_list() {
    assert_ne!(List::End, List::Int(Vec::new()));
    assert_ne!(List::Byte(Vec::new()), List::Int(Vec::new()));
    assert_ne!(
        hash_of(&List::End),
        hash_of(&List::Int(Vec::new())),
        "the element type is hashed, so empty lists do not all collide"
    );
}

#[test]
fn different_element_types_are_never_equal() {
    for (i, lhs) in all_variants().iter().enumerate() {
        for (j, rhs) in all_variants().iter().enumerate() {
            assert_eq!(i == j, lhs == rhs, "{lhs:?} vs {rhs:?}");
        }
    }
}

#[test]
fn float_equality_is_total() {
    let nan = List::Float(vec![f32::NAN]);
    assert_eq!(nan, nan.clone(), "Eq must be reflexive");
    assert_eq!(hash_of(&nan), hash_of(&List::Float(vec![f32::NAN])));
    assert_eq!(
        nan,
        List::Float(vec![f32::from_bits(0x7fc0_0001)]),
        "every NaN payload is one class"
    );

    let zero = List::Double(vec![0.0]);
    let neg_zero = List::Double(vec![-0.0]);
    assert_eq!(zero, neg_zero);
    assert_eq!(
        hash_of(&zero),
        hash_of(&neg_zero),
        "equal values must hash alike"
    );

    assert_ne!(List::Float(vec![1.0]), List::Float(vec![2.0]));
    assert_ne!(List::Double(vec![1.0]), nan_double());
}

fn nan_double() -> List {
    List::Double(vec![f64::NAN])
}

#[test]
fn order_and_length_matter() {
    assert_ne!(List::Int(vec![1, 2]), List::Int(vec![2, 1]));
    assert_ne!(List::Int(vec![1]), List::Int(vec![1, 1]));
}

#[test]
fn a_list_can_key_a_hash_map() {
    let mut map = std::collections::HashMap::new();
    map.insert(List::Compound(vec![compound("k", Value::Float(-0.0))]), 1);
    assert_eq!(
        map.get(&List::Compound(vec![compound("k", Value::Float(0.0))])),
        Some(&1),
        "`-0.0` and `0.0` are the same key, as they are in `Value`"
    );
}

#[test]
fn variable_length_elements_do_not_collide_on_their_boundaries() {
    let pairs: Vec<(List, List)> = vec![
        (
            List::ByteArray(vec![vec![1, 2], vec![]]),
            List::ByteArray(vec![vec![1], vec![2]]),
        ),
        (
            List::String(vec![BString::from("ab")]),
            List::String(vec![BString::from("a"), BString::from("b")]),
        ),
        (
            List::IntArray(vec![vec![1, 2]]),
            List::IntArray(vec![vec![1], vec![2]]),
        ),
        (
            List::LongArray(vec![vec![1, 2]]),
            List::LongArray(vec![vec![1], vec![2]]),
        ),
        (
            List::List(vec![List::Int(vec![1, 2])]),
            List::List(vec![List::Int(vec![1]), List::Int(vec![2])]),
        ),
        (
            List::Compound(vec![compound("ab", Value::Byte(1))]),
            List::Compound(vec![
                compound("a", Value::Byte(1)),
                compound("b", Value::Byte(1)),
            ]),
        ),
    ];

    for (lhs, rhs) in pairs {
        assert_ne!(lhs, rhs, "the two lists are not equal to begin with");
        assert_ne!(
            hash_of(&lhs),
            hash_of(&rhs),
            "{lhs:?} and {rhs:?} must not hash alike"
        );
    }
}

#[test]
fn value_payloads_do_not_collide_on_their_boundaries() {
    let pairs: Vec<(Value, Value)> = vec![
        (
            Value::Compound(compound("a", Value::String(BString::from("bc")))),
            Value::Compound(compound("ab", Value::String(BString::from("c")))),
        ),
        (
            Value::Compound(compound(
                "a",
                Value::Compound(compound("b", Value::Byte(1))),
            )),
            Value::Compound(compound("ab", Value::Byte(1))),
        ),
    ];

    for (lhs, rhs) in pairs {
        assert_ne!(lhs, rhs);
        assert_ne!(
            hash_of(&lhs),
            hash_of(&rhs),
            "{lhs:?} and {rhs:?} must not hash alike"
        );
    }
}

#[test]
fn equal_values_still_hash_alike_with_the_separators_in_place() {
    for list in all_variants() {
        assert_eq!(
            hash_of(&list),
            hash_of(&list.clone()),
            "{list:?} must hash to itself"
        );
        assert_eq!(
            hash_of(&Value::List(list.clone())),
            hash_of(&Value::List(list.clone())),
        );
    }

    assert_eq!(
        hash_of(&List::Double(vec![-0.0, f64::NAN])),
        hash_of(&List::Double(vec![
            0.0,
            f64::from_bits(0x7ff8_0000_dead_beef)
        ])),
    );
    assert_eq!(
        hash_of(&List::Compound(vec![compound("k", Value::Float(-0.0))])),
        hash_of(&List::Compound(vec![compound("k", Value::Float(0.0))])),
    );
}

#[test]
fn empty_builds_the_typed_empty_list_and_pop_takes_the_last_element() {
    assert_eq!(List::empty(Tag::End), List::End);
    assert_eq!(List::empty(Tag::Short), List::Short(Vec::new()));

    let mut list = List::Int(vec![1, 2]);
    assert_eq!(list.pop(), Some(Value::Int(2)));
    assert_eq!(list.pop(), Some(Value::Int(1)));
    assert_eq!(list.pop(), None);
    assert_eq!(list.element_tag(), Tag::Int);
}
