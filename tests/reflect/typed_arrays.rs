use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use facet::Facet;
use nbt::facet::{from_value, to_value};
use nbt::{
    ByteArray, Encoding, ErrorKind, IntArray, List, LongArray, Tag, Value, compound, from_slice,
    to_vec,
};

const ENCODINGS: [Encoding; 4] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
    Encoding::NetworkBigEndian,
];

#[track_caller]
fn round_trips<T>(value: &T, expected: &Value)
where
    T: for<'a> Facet<'a> + std::fmt::Debug + PartialEq,
{
    assert_eq!(&to_value(value).unwrap(), expected, "to_value");
    assert_eq!(
        &from_value::<T>(expected.clone()).unwrap(),
        value,
        "from_value"
    );
    for encoding in ENCODINGS {
        let bytes = nbt::facet::to_vec(value, encoding).unwrap();
        assert_eq!(bytes, to_vec(expected, encoding).unwrap(), "{encoding:?}");
        assert_eq!(
            &nbt::facet::from_slice::<T>(&bytes, encoding).unwrap(),
            value,
            "{encoding:?}"
        );
        assert_eq!(&from_slice::<Value>(&bytes, encoding).unwrap(), expected);
    }
    #[cfg(feature = "snbt")]
    {
        let text = nbt::facet::snbt::to_string(value).unwrap();
        assert_eq!(text, expected.to_string());
        assert_eq!(
            &nbt::facet::snbt::from_str::<T>(&text).unwrap(),
            value,
            "{text}"
        );
    }
}

#[track_caller]
fn mismatch<T: Facet<'static> + std::fmt::Debug>(doc: &Value, expected: Tag, found: Tag) {
    let is_mismatch = |err: &nbt::Error| {
        matches!(
            err.kind(),
            ErrorKind::UnexpectedType { expected: e, found: f, .. } if *e == expected && *f == found
        )
    };
    let err = from_value::<T>(doc.clone()).unwrap_err();
    assert!(is_mismatch(&err), "from_value: {err}");
    for encoding in ENCODINGS {
        let bytes = to_vec(doc, encoding).unwrap();
        let err = nbt::facet::from_slice::<T>(&bytes, encoding).unwrap_err();
        assert!(is_mismatch(&err), "{encoding:?}: {err}");
        assert!(err.offset().is_some(), "{encoding:?}: {err}");
    }
    #[cfg(feature = "snbt")]
    {
        let err = nbt::facet::snbt::from_str::<T>(&doc.to_string()).unwrap_err();
        assert!(is_mismatch(&err), "snbt: {err}");
    }
}

fn ints(items: &[i32]) -> Value {
    List::from(items.to_vec()).into()
}

fn longs(items: &[i64]) -> Value {
    List::from(items.to_vec()).into()
}

#[test]
fn integer_vectors_arrays_and_sets_are_lists() {
    round_trips(&vec![1i32, -2], &ints(&[1, -2]));
    round_trips(&vec![1i64, -2], &longs(&[1, -2]));
    round_trips(&[1i32, 2, 3], &ints(&[1, 2, 3]));
    round_trips(&[4i64], &longs(&[4]));
    round_trips(&BTreeSet::from([3i32, 1]), &ints(&[1, 3]));
    round_trips(&BTreeSet::from([5i64]), &longs(&[5]));
    let set: HashSet<i32> = HashSet::from([7]);
    round_trips(&set, &ints(&[7]));
    round_trips(&Vec::<i32>::new(), &Value::List(List::Int(vec![])));
    round_trips(&Vec::<i64>::new(), &Value::List(List::Long(vec![])));
}

#[test]
fn unsigned_byte_vectors_stay_byte_arrays() {
    round_trips(&vec![1u8, 255], &Value::ByteArray(vec![1, 255]));
    round_trips(&[9u8, 8], &Value::ByteArray(vec![9, 8]));
}

#[test]
fn signed_byte_vectors_are_lists() {
    round_trips(&vec![-1i8], &Value::List(List::Byte(vec![-1])));
    round_trips(&[1i8, 2], &Value::List(List::Byte(vec![1, 2])));
}

#[test]
fn wrappers_are_typed_arrays() {
    round_trips(&IntArray(vec![1, -2]), &Value::IntArray(vec![1, -2]));
    round_trips(
        &LongArray(vec![i64::MIN]),
        &Value::LongArray(vec![i64::MIN]),
    );
    round_trips(&ByteArray(vec![1, 255]), &Value::ByteArray(vec![1, 255]));
    round_trips(&ByteArray::new(), &Value::ByteArray(vec![]));
    round_trips(&IntArray::new(), &Value::IntArray(vec![]));
    round_trips(&LongArray::new(), &Value::LongArray(vec![]));
}

#[derive(Facet, Debug, PartialEq)]
#[facet(transparent)]
struct Uuid(IntArray);

#[derive(Facet, Debug, PartialEq)]
struct Nested {
    field: IntArray,
    long_field: LongArray,
    option: Option<IntArray>,
    none: Option<LongArray>,
    boxed: Box<LongArray>,
    many: Vec<IntArray>,
    fixed: [LongArray; 2],
    map: BTreeMap<String, IntArray>,
    hash: HashMap<String, LongArray>,
    newtype: Uuid,
    list: Vec<i32>,
    lists: Vec<Vec<i64>>,
}

fn nested() -> Nested {
    Nested {
        field: IntArray(vec![1]),
        long_field: LongArray(vec![2]),
        option: Some(IntArray(vec![3, 4])),
        none: None,
        boxed: Box::new(LongArray(vec![5])),
        many: vec![IntArray(vec![6]), IntArray(vec![])],
        fixed: [LongArray(vec![7]), LongArray(vec![8, 9])],
        map: BTreeMap::from([("a".to_owned(), IntArray(vec![10]))]),
        hash: HashMap::from([("b".to_owned(), LongArray(vec![11]))]),
        newtype: Uuid(IntArray(vec![1, 2, 3, 4])),
        list: vec![12],
        lists: vec![vec![13], vec![]],
    }
}

#[test]
fn wrappers_work_in_every_position() {
    let expected: Value = compound! {
        "field" => IntArray(vec![1]),
        "long_field" => LongArray(vec![2]),
        "option" => IntArray(vec![3, 4]),
        "boxed" => LongArray(vec![5]),
        "many" => List::IntArray(vec![vec![6], vec![]]),
        "fixed" => List::LongArray(vec![vec![7], vec![8, 9]]),
        "map" => compound! { "a" => IntArray(vec![10]) },
        "hash" => compound! { "b" => LongArray(vec![11]) },
        "newtype" => IntArray(vec![1, 2, 3, 4]),
        "list" => List::Int(vec![12]),
        "lists" => List::List(vec![List::Long(vec![13]), List::Long(vec![])]),
    }
    .into();
    round_trips(&nested(), &expected);
    #[cfg(feature = "snbt")]
    assert_eq!(
        nbt::facet::snbt::to_string(&nested().newtype).unwrap(),
        "[I;1,2,3,4]"
    );
}

#[test]
fn a_vec_of_ints_does_not_read_an_int_array() {
    mismatch::<Vec<i32>>(&Value::IntArray(vec![1]), Tag::List, Tag::IntArray);
    mismatch::<Vec<i64>>(&Value::LongArray(vec![1]), Tag::List, Tag::LongArray);
    mismatch::<[i32; 1]>(&Value::IntArray(vec![1]), Tag::List, Tag::IntArray);
    mismatch::<BTreeSet<i64>>(&Value::LongArray(vec![1]), Tag::List, Tag::LongArray);
    mismatch::<Vec<Value>>(&Value::IntArray(vec![1]), Tag::List, Tag::IntArray);
    mismatch::<Vec<i32>>(&Value::ByteArray(vec![1]), Tag::List, Tag::ByteArray);
    mismatch::<Vec<i32>>(&Value::Int(1), Tag::List, Tag::Int);
}

#[test]
fn a_wrapper_reads_only_its_own_array() {
    mismatch::<IntArray>(&ints(&[1]), Tag::IntArray, Tag::List);
    mismatch::<IntArray>(&Value::List(List::End), Tag::IntArray, Tag::List);
    mismatch::<IntArray>(&Value::LongArray(vec![1]), Tag::IntArray, Tag::LongArray);
    mismatch::<IntArray>(&Value::ByteArray(vec![1]), Tag::IntArray, Tag::ByteArray);
    mismatch::<LongArray>(&longs(&[1]), Tag::LongArray, Tag::List);
    mismatch::<LongArray>(&Value::IntArray(vec![1]), Tag::LongArray, Tag::IntArray);
    mismatch::<LongArray>(&Value::Long(1), Tag::LongArray, Tag::Long);
    let bytes = Value::List(List::Byte(vec![1]));
    mismatch::<ByteArray>(&bytes, Tag::ByteArray, Tag::List);
    mismatch::<ByteArray>(&Value::List(List::End), Tag::ByteArray, Tag::List);
    mismatch::<ByteArray>(&Value::IntArray(vec![1]), Tag::ByteArray, Tag::IntArray);
}

#[test]
fn a_byte_vector_does_not_read_the_other_byte_form() {
    let doc = Value::List(List::Byte(vec![1, 2]));
    mismatch::<Vec<u8>>(&doc, Tag::ByteArray, Tag::List);
    mismatch::<Vec<i8>>(&Value::ByteArray(vec![1, 2]), Tag::List, Tag::ByteArray);
    mismatch::<[u8; 2]>(&doc, Tag::ByteArray, Tag::List);
    mismatch::<Vec<u8>>(&Value::IntArray(vec![1]), Tag::ByteArray, Tag::IntArray);
}

#[test]
fn a_list_of_the_wrong_element_is_an_element_mismatch() {
    mismatch::<Vec<i32>>(&longs(&[1]), Tag::Int, Tag::Long);
    mismatch::<Vec<i64>>(&ints(&[1]), Tag::Long, Tag::Int);
}

#[test]
fn an_empty_list_of_any_element_fills_any_sequence() {
    for empty in [List::End, List::Byte(vec![]), List::Compound(vec![])] {
        let doc = Value::List(empty);
        for encoding in ENCODINGS {
            let bytes = to_vec(&doc, encoding).unwrap();
            assert!(
                nbt::facet::from_slice::<Vec<i32>>(&bytes, encoding)
                    .unwrap()
                    .is_empty()
            );
            assert!(
                nbt::facet::from_slice::<Vec<i64>>(&bytes, encoding)
                    .unwrap()
                    .is_empty()
            );
            assert!(
                nbt::facet::from_slice::<Vec<u8>>(&bytes, encoding)
                    .unwrap()
                    .is_empty()
            );
            assert!(
                nbt::facet::from_slice::<Vec<i8>>(&bytes, encoding)
                    .unwrap()
                    .is_empty()
            );
            assert!(
                nbt::facet::from_slice::<BTreeSet<i32>>(&bytes, encoding)
                    .unwrap()
                    .is_empty()
            );
            assert!(
                nbt::facet::from_slice::<Vec<String>>(&bytes, encoding)
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(
                nbt::facet::from_slice::<[i64; 0]>(&bytes, encoding).unwrap(),
                []
            );
            assert!(nbt::facet::from_slice::<IntArray>(&bytes, encoding).is_err());
        }
        assert!(from_value::<Vec<i32>>(doc.clone()).unwrap().is_empty());
        assert!(from_value::<Vec<u8>>(doc).unwrap().is_empty());
    }
    #[cfg(feature = "snbt")]
    assert!(
        nbt::facet::snbt::from_str::<Vec<i32>>("[]")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_bedrock_list_of_ints_survives_a_typed_round_trip() {
    #[derive(Facet, Debug, PartialEq)]
    struct PosTrack {
        pos: Vec<i32>,
        #[facet(rename = "lastOpenedWithVersion")]
        version: Vec<i32>,
    }
    let doc: Value = compound! {
        "pos" => List::Int(vec![1, 64, -3]),
        "lastOpenedWithVersion" => List::Int(vec![1, 21, 50, 7, 0]),
    }
    .into();
    for encoding in ENCODINGS {
        let bytes = to_vec(&doc, encoding).unwrap();
        let typed: PosTrack = nbt::facet::from_slice(&bytes, encoding).unwrap();
        assert_eq!(
            nbt::facet::to_vec(&typed, encoding).unwrap(),
            bytes,
            "{encoding:?}"
        );
    }
}

#[test]
fn long_lists_and_arrays_decode_whole() {
    let items: Vec<i32> = (0..100_000).collect();
    let longs_items: Vec<i64> = (0..50_000).map(|v| v * 1_000_000_007).collect();
    for encoding in ENCODINGS {
        let bytes = nbt::facet::to_vec(&items, encoding).unwrap();
        assert_eq!(
            nbt::facet::from_slice::<Vec<i32>>(&bytes, encoding).unwrap(),
            items
        );
        let bytes = nbt::facet::to_vec(&IntArray(items.clone()), encoding).unwrap();
        assert_eq!(
            nbt::facet::from_slice::<IntArray>(&bytes, encoding)
                .unwrap()
                .0,
            items
        );
        let bytes = nbt::facet::to_vec(&longs_items, encoding).unwrap();
        assert_eq!(
            nbt::facet::from_slice::<Vec<i64>>(&bytes, encoding).unwrap(),
            longs_items
        );
        let bytes = nbt::facet::to_vec(&LongArray(longs_items.clone()), encoding).unwrap();
        assert_eq!(
            nbt::facet::from_slice::<LongArray>(&bytes, encoding)
                .unwrap()
                .0,
            longs_items
        );
    }
}

#[test]
fn wrappers_charge_the_memory_budget() {
    let options = nbt::DecodeOptions::new().with_max_memory(1000);
    for encoding in ENCODINGS {
        let bytes = nbt::facet::to_vec(&IntArray(vec![1; 1000]), encoding).unwrap();
        let err = nbt::facet::from_slice_with::<IntArray>(&bytes, encoding, &options).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MaxMemoryExceeded { .. }),
            "{err}"
        );
        let bytes = nbt::facet::to_vec(&vec![1i64; 1000], encoding).unwrap();
        let err = nbt::facet::from_slice_with::<Vec<i64>>(&bytes, encoding, &options).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MaxMemoryExceeded { .. }),
            "{err}"
        );
    }
}

#[test]
fn lenient_width_reads_any_sequence_of_accepted_elements() {
    #[derive(Facet, Debug, PartialEq)]
    struct Widened {
        #[facet(nbt::lenient_width(i8, i16))]
        ids: Vec<i32>,
    }
    let expected = Widened { ids: vec![1, 2] };
    for doc in [
        ints(&[1, 2]),
        Value::IntArray(vec![1, 2]),
        Value::ByteArray(vec![1, 2]),
        Value::List(List::Byte(vec![1, 2])),
        Value::List(List::Short(vec![1, 2])),
    ] {
        let doc: Value = compound! { "ids" => doc }.into();
        assert_eq!(from_value::<Widened>(doc.clone()).unwrap(), expected);
        for encoding in ENCODINGS {
            let bytes = to_vec(&doc, encoding).unwrap();
            assert_eq!(
                nbt::facet::from_slice::<Widened>(&bytes, encoding).unwrap(),
                expected
            );
        }
    }
    let doc: Value = compound! { "ids" => Value::LongArray(vec![1]) }.into();
    let err = from_value::<Widened>(doc).unwrap_err();
    assert!(
        matches!(
            err.kind(),
            ErrorKind::UnexpectedType {
                expected: Tag::Int,
                found: Tag::Long,
                ..
            }
        ),
        "{err}"
    );
    let encoded = to_value(&expected).unwrap();
    assert_eq!(encoded.get("ids"), Some(&ints(&[1, 2])));
}

#[test]
fn lenient_width_is_refused_on_a_wrapper() {
    #[derive(Facet, Debug)]
    struct Bad {
        #[facet(nbt::lenient_width(i8))]
        _ids: IntArray,
    }
    let doc: Value = compound! { "_ids" => IntArray(vec![1]) }.into();
    let err = from_value::<Bad>(doc).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::InvalidAttribute { .. }),
        "{err}"
    );
}

#[test]
fn wrappers_have_the_usual_std_impls() {
    let mut array = IntArray::from(vec![3, 1, 2]);
    array.sort_unstable();
    assert_eq!(*array, [1, 2, 3]);
    array.push(4);
    assert_eq!(array.len(), 4);
    let as_slice: &[i32] = array.as_ref();
    assert_eq!(as_slice, [1, 2, 3, 4]);
    let collected: IntArray = (1..=4).collect();
    assert_eq!(collected, array);
    let mut extended = IntArray::default();
    extended.extend([1, 2, 3, 4]);
    assert_eq!(extended, array);
    assert_eq!(array.iter().sum::<i32>(), 10);
    assert_eq!((&array).into_iter().count(), 4);
    for v in &mut array {
        *v *= 2;
    }
    assert_eq!(Vec::from(array.clone()), [2, 4, 6, 8]);
    assert_eq!(array.clone().into_iter().max(), Some(8));
    assert_eq!(array.into_inner(), [2, 4, 6, 8]);

    let longs_array = LongArray::from([1, 2]);
    assert_eq!(longs_array, LongArray::from(&[1i64, 2][..]));
    assert_eq!(
        Value::from(longs_array.clone()),
        Value::LongArray(vec![1, 2])
    );
    let set: HashSet<LongArray> = HashSet::from([longs_array.clone(), longs_array]);
    assert_eq!(set.len(), 1);
    assert!(IntArray(vec![1]) < IntArray(vec![2]));
    assert_eq!(format!("{:?}", IntArray(vec![1])), "IntArray([1])");
}
