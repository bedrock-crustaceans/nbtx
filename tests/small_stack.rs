use std::hash::{BuildHasher, RandomState};

use nbt::{
    Compound, DecodeOptions, EncodeOptions, Encoding, Error, ErrorKind, List, Value, from_reader,
    from_slice, from_slice_with, to_vec, to_vec_with,
};

const WINDOWS_MAIN_THREAD_STACK: usize = 1 << 20;
const MAX: usize = DecodeOptions::DEFAULT_MAX_DEPTH;
const ENCODINGS: [Encoding; 4] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
    Encoding::NetworkBigEndian,
];

fn on_small_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(WINDOWS_MAIN_THREAD_STACK)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

fn assert_too_deep<T: std::fmt::Debug>(result: Result<T, Error>) {
    let err = result.unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::MaxDepthExceeded { max: MAX, .. }),
        "{err}"
    );
}

fn nested_lists(depth: usize) -> Value {
    let mut list = List::End;
    for _ in 1..depth {
        list = List::List(vec![list]);
    }
    Value::List(list)
}

fn nested_compounds(depth: usize) -> Value {
    let mut map = Compound::new();
    for _ in 1..depth {
        let mut outer = Compound::new();
        outer.insert("c", map);
        map = outer;
    }
    Value::Compound(map)
}

fn alternating(depth: usize) -> Value {
    let mut value = Value::Compound(Compound::new());
    for level in 1..depth {
        value = match value {
            Value::Compound(map) if level % 2 == 1 => Value::List(List::Compound(vec![map])),
            other => {
                let mut map = Compound::new();
                map.insert("v", other);
                Value::Compound(map)
            }
        };
    }
    value
}

fn values(depth: usize) -> [Value; 3] {
    [
        nested_lists(depth),
        nested_compounds(depth),
        alternating(depth),
    ]
}

fn refused(value: &Value) {
    let raised = EncodeOptions::new().with_max_depth(MAX + 1);
    for encoding in ENCODINGS {
        assert_too_deep(to_vec(value, encoding));
        let bytes = to_vec_with(value, encoding, &raised).unwrap();
        assert_too_deep(from_slice::<Value>(&bytes, encoding));
        assert_too_deep(from_reader::<Value>(bytes.as_slice(), encoding));
    }
}

#[test]
fn values_at_max_depth_decode_and_encode_on_a_one_mib_stack() {
    on_small_stack(|| {
        for value in values(MAX) {
            for encoding in ENCODINGS {
                let bytes = to_vec(&value, encoding).unwrap();
                assert_eq!(from_slice::<Value>(&bytes, encoding).unwrap(), value);
                assert_eq!(
                    from_reader::<Value>(bytes.as_slice(), encoding).unwrap(),
                    value
                );
            }
        }
    });
}

#[test]
fn values_at_max_depth_drop_clone_compare_hash_and_format_on_a_one_mib_stack() {
    on_small_stack(|| {
        for value in values(MAX) {
            let copy = value.clone();
            assert_eq!(copy, value);
            let hasher = RandomState::new();
            assert_eq!(hasher.hash_one(&copy), hasher.hash_one(&value));
            assert!(!format!("{value:?}").is_empty());
            drop(copy);
        }
    });
}

#[test]
fn values_past_max_depth_are_refused_on_every_path() {
    on_small_stack(|| {
        for value in values(MAX + 1) {
            refused(&value);
        }
    });
}

#[test]
fn a_raised_limit_far_past_the_default_needs_no_larger_stack_for_values() {
    on_small_stack(|| {
        let depth = 100_000;
        let decode = DecodeOptions::new().with_max_depth(depth);
        let encode = EncodeOptions::new().with_max_depth(depth);
        let mut bytes = vec![10, 0, 0];
        for _ in 1..depth {
            bytes.extend([10, 1, 0, b'c']);
        }
        bytes.extend(std::iter::repeat_n(0, depth));
        let tree: Value = from_slice_with(&bytes, Encoding::LittleEndian, &decode).unwrap();
        let encoded = to_vec_with(&tree, Encoding::LittleEndian, &encode).unwrap();
        assert_eq!(encoded, bytes);
        tree.clone().drop_iterative();
        tree.drop_iterative();
    });
}

#[test]
fn deep_values_of_any_shape_are_freed_with_drop_iterative() {
    on_small_stack(|| {
        let depth = 100_000;
        let decode = DecodeOptions::new().with_max_depth(depth + 2);
        let mut lists = vec![9, 0, 0];
        for _ in 1..depth {
            lists.extend([9, 1, 0, 0, 0]);
        }
        lists.extend([10, 1, 0, 0, 0, 0]);
        let tree: Value = from_slice_with(&lists, Encoding::LittleEndian, &decode).unwrap();
        let Value::List(list) = tree else {
            panic!("expected a list root");
        };
        list.drop_iterative();

        let mut alternating = vec![10, 0, 0];
        for _ in 0..depth / 2 {
            alternating.extend([9, 1, 0, b'l', 10, 1, 0, 0, 0]);
        }
        alternating.extend(std::iter::repeat_n(0, depth / 2 + 1));
        let tree: Compound =
            from_slice_with(&alternating, Encoding::LittleEndian, &decode).unwrap();
        tree.drop_iterative();
    });
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_at_max_depth_round_trips_on_a_one_mib_stack() {
    on_small_stack(|| {
        for value in values(MAX) {
            let text = nbt::snbt::to_string(&value).unwrap();
            assert_eq!(nbt::snbt::from_str::<Value>(&text).unwrap(), value);
            let pretty = nbt::snbt::to_string_pretty(&value).unwrap();
            assert_eq!(nbt::snbt::from_str::<Value>(&pretty).unwrap(), value);
        }
    });
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_past_max_depth_is_refused_on_a_one_mib_stack() {
    on_small_stack(|| {
        for value in values(MAX + 1) {
            let text = nbt::snbt::to_string(&value).unwrap();
            assert_too_deep(nbt::snbt::from_str::<Value>(&text));
        }
    });
}

#[cfg(feature = "facet")]
mod typed {
    use std::collections::BTreeMap;

    use facet::Facet;
    use nbt::facet::{from_value, to_value};

    use super::*;

    #[derive(Facet, Debug, PartialEq)]
    struct Deep {
        a: Option<Box<Deep>>,
    }

    impl Deep {
        fn new(depth: usize) -> Self {
            let mut deep = Deep { a: None };
            for _ in 1..depth {
                deep = Deep {
                    a: Some(Box::new(deep)),
                };
            }
            deep
        }
    }

    #[derive(Facet, Debug, PartialEq)]
    struct DeepList {
        a: Option<Vec<DeepList>>,
    }

    impl DeepList {
        fn new(depth: usize) -> Self {
            let mut deep = DeepList {
                a: depth.is_multiple_of(2).then(Vec::new),
            };
            for _ in 1..depth.div_ceil(2) {
                deep = DeepList {
                    a: Some(vec![deep]),
                };
            }
            deep
        }
    }

    #[derive(Facet, Debug, PartialEq)]
    struct DeepMap {
        a: Option<BTreeMap<String, DeepMap>>,
    }

    impl DeepMap {
        fn new(depth: usize) -> Self {
            let mut deep = DeepMap {
                a: depth.is_multiple_of(2).then(BTreeMap::new),
            };
            for _ in 1..depth.div_ceil(2) {
                deep = DeepMap {
                    a: Some(BTreeMap::from([("m".to_owned(), deep)])),
                };
            }
            deep
        }
    }

    #[derive(Facet, Debug, Clone, Copy, PartialEq)]
    #[facet(nbt::variant_as(u8))]
    #[repr(u8)]
    enum Color {
        Red,
        Green,
    }

    #[derive(Facet, Debug, PartialEq)]
    struct DeepEnum {
        color: Color,
        a: Option<Box<DeepEnum>>,
    }

    impl DeepEnum {
        fn new(depth: usize) -> Self {
            let mut deep = DeepEnum {
                color: Color::Red,
                a: None,
            };
            for level in 1..depth {
                let color = if level % 2 == 0 {
                    Color::Red
                } else {
                    Color::Green
                };
                deep = DeepEnum {
                    color,
                    a: Some(Box::new(deep)),
                };
            }
            deep
        }
    }

    fn round_trips<T>(value: &T)
    where
        T: for<'a> Facet<'a> + std::fmt::Debug + PartialEq,
    {
        let tree = to_value(value).unwrap();
        assert_eq!(&from_value::<T>(tree.clone()).unwrap(), value);
        for encoding in ENCODINGS {
            let bytes = nbt::facet::to_vec(value, encoding).unwrap();
            assert_eq!(to_vec(&tree, encoding).unwrap(), bytes);
            assert_eq!(
                &nbt::facet::from_slice::<T>(&bytes, encoding).unwrap(),
                value
            );
            assert_eq!(
                &nbt::facet::from_reader::<T>(bytes.as_slice(), encoding).unwrap(),
                value
            );
            assert_eq!(from_slice::<Value>(&bytes, encoding).unwrap(), tree);
        }
    }

    fn refused_typed<T>(value: &T)
    where
        T: for<'a> Facet<'a> + std::fmt::Debug,
    {
        let raised = EncodeOptions::new().with_max_depth(MAX + 1);
        assert_too_deep(to_value(value));
        let tree = nbt::facet::to_value_with(value, &raised).unwrap();
        assert_too_deep(from_value::<T>(tree));
        for encoding in ENCODINGS {
            assert_too_deep(nbt::facet::to_vec(value, encoding));
            let bytes = nbt::facet::to_vec_with(value, encoding, &raised).unwrap();
            assert_too_deep(nbt::facet::from_slice::<T>(&bytes, encoding));
            assert_too_deep(nbt::facet::from_reader::<T>(bytes.as_slice(), encoding));
            assert_too_deep(from_slice::<Value>(&bytes, encoding));
        }
    }

    #[test]
    fn values_at_max_depth_convert_on_a_one_mib_stack() {
        on_small_stack(|| {
            for value in values(MAX) {
                assert_eq!(to_value(&value).unwrap(), value);
                assert_eq!(from_value::<Value>(value.clone()).unwrap(), value);
            }
        });
    }

    #[test]
    fn values_past_max_depth_are_refused_on_every_typed_path() {
        on_small_stack(|| {
            for value in values(MAX + 1) {
                refused_typed(&value);
            }
        });
    }

    #[test]
    fn recursive_structs_at_max_depth_round_trip_on_a_one_mib_stack() {
        on_small_stack(|| {
            round_trips(&Deep::new(MAX));
            round_trips(&DeepList::new(MAX));
            round_trips(&DeepMap::new(MAX));
            round_trips(&DeepEnum::new(MAX));
        });
    }

    #[test]
    fn recursive_structs_past_max_depth_are_refused_on_every_path() {
        on_small_stack(|| {
            refused_typed(&Deep::new(MAX + 1));
            refused_typed(&DeepList::new(MAX + 1));
            refused_typed(&DeepMap::new(MAX + 1));
            refused_typed(&DeepEnum::new(MAX + 1));
        });
    }

    #[test]
    fn a_raised_limit_far_past_the_default_needs_no_larger_stack() {
        on_small_stack(|| {
            let depth = 100_000;
            let decode = DecodeOptions::new().with_max_depth(depth);
            let encode = EncodeOptions::new().with_max_depth(depth);
            let deep = Deep::new(depth);
            let bytes = nbt::facet::to_vec_with(&deep, Encoding::LittleEndian, &encode).unwrap();
            let back: Deep =
                nbt::facet::from_slice_with(&bytes, Encoding::LittleEndian, &decode).unwrap();
            let tree: Value =
                nbt::from_slice_with(&bytes, Encoding::LittleEndian, &decode).unwrap();
            let encoded = nbt::to_vec_with(&tree, Encoding::LittleEndian, &encode).unwrap();
            assert_eq!(encoded, bytes);
            let copy = tree.clone();
            let converted: Deep = nbt::facet::from_value_with(copy, &decode).unwrap();
            let again = nbt::facet::to_value_with(&converted, &encode).unwrap();
            std::mem::forget((deep, back, converted));
            tree.drop_iterative();
            again.drop_iterative();
        });
    }

    #[cfg(feature = "snbt")]
    #[test]
    fn typed_snbt_at_max_depth_round_trips_on_a_one_mib_stack() {
        on_small_stack(|| {
            let deep = Deep::new(MAX);
            let text = nbt::facet::snbt::to_string(&deep).unwrap();
            assert_eq!(nbt::facet::snbt::from_str::<Deep>(&text).unwrap(), deep);
        });
    }

    #[cfg(feature = "snbt")]
    #[test]
    fn typed_snbt_past_max_depth_is_refused_on_a_one_mib_stack() {
        on_small_stack(|| {
            for value in values(MAX + 1) {
                let text = nbt::snbt::to_string(&value).unwrap();
                assert_too_deep(nbt::facet::snbt::from_str::<Deep>(&text));
            }
            assert_too_deep(nbt::facet::snbt::to_string(&Deep::new(MAX + 1)));
        });
    }
}

const DISCARDED: usize = 100_000;

fn deep_options() -> DecodeOptions {
    DecodeOptions::new().with_max_depth(DISCARDED + 8)
}

fn deep_list_payload() -> Vec<u8> {
    let mut payload = Vec::new();
    for _ in 1..DISCARDED {
        payload.extend([9, 0, 0, 0, 1]);
    }
    payload.extend([0, 0, 0, 0, 0]);
    payload
}

fn deep_entry(key: u8) -> Vec<u8> {
    let mut entry = vec![9, 0, 1, key];
    entry.extend(deep_list_payload());
    entry
}

fn discards_binary(bytes: Vec<u8>) {
    on_small_stack(move || {
        from_slice_with::<Value>(&bytes, Encoding::BigEndian, &deep_options()).unwrap_err();
    });
}

#[test]
fn trailing_data_discards_a_deep_root() {
    let mut bytes = vec![9, 0, 0];
    bytes.extend(deep_list_payload());
    bytes.push(0);
    discards_binary(bytes);
}

#[test]
fn an_error_discards_deep_siblings() {
    let mut in_small = vec![10, 0, 0];
    in_small.extend(deep_entry(b'a'));
    in_small.push(77);
    discards_binary(in_small);

    let mut in_large = vec![10, 0, 0];
    for key in 0..20 {
        in_large.extend([1, 0, 1, key, 0]);
    }
    in_large.extend(deep_entry(b'a'));
    in_large.push(77);
    discards_binary(in_large);

    let mut in_list = vec![9, 0, 0, 9, 0, 0, 0, 2];
    in_list.extend(deep_list_payload());
    in_list.push(77);
    discards_binary(in_list);

    let mut in_nested = vec![10, 0, 0, 10, 0, 1, b'n'];
    in_nested.extend(deep_entry(b'a'));
    in_nested.push(77);
    discards_binary(in_nested);
}

#[test]
fn a_repeated_key_discards_the_deep_value_it_replaces() {
    let mut bytes = vec![10, 0, 0];
    bytes.extend(deep_entry(b'a'));
    bytes.extend([1, 0, 1, b'a', 5, 0]);
    on_small_stack(move || {
        let options = deep_options().with_allow_duplicate_keys(true);
        let value: Value = from_slice_with(&bytes, Encoding::BigEndian, &options).unwrap();
        assert_eq!(value.get("a"), Some(&Value::Byte(5)));
        #[cfg(feature = "facet")]
        {
            #[derive(facet::Facet)]
            struct Empty {}
            nbt::facet::from_slice_with::<Empty>(&bytes, Encoding::BigEndian, &options).unwrap();
        }
    });
}

#[cfg(feature = "snbt")]
#[test]
fn snbt_discards_deep_values() {
    let deep = "[".repeat(DISCARDED) + &"]".repeat(DISCARDED);
    on_small_stack(move || {
        for text in [
            format!("{deep}x"),
            format!("{{a:{deep},b:?}}"),
            format!("{{a:{deep}?"),
            format!("[{deep},?]"),
            format!("[1,{deep},?]"),
        ] {
            nbt::snbt::from_str_with::<Value>(&text, &deep_options()).unwrap_err();
        }
        nbt::snbt::from_str_with::<Compound>(&deep, &deep_options()).unwrap_err();
        let tight = deep_options().with_max_memory(DISCARDED * size_of::<Value>() - 1);
        nbt::snbt::from_str_with::<Value>(&deep, &tight).unwrap_err();

        let options = deep_options().with_allow_duplicate_keys(true);
        let text = format!("{{a:{deep},a:1}}");
        let value: Value = nbt::snbt::from_str_with(&text, &options).unwrap();
        assert_eq!(value.get("a"), Some(&Value::Int(1)));
        #[cfg(feature = "serde")]
        {
            #[derive(serde::Deserialize)]
            struct Empty {}
            let text = format!("{{a:{deep}}}");
            nbt::serde::snbt::from_str_with::<Empty>(&text, &deep_options()).unwrap();
        }
    });
}
