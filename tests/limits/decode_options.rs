#[cfg(feature = "facet")]
use std::collections::HashMap;

#[cfg(feature = "facet")]
use facet::Facet;
use nbt::{Compound, DecodeOptions, Encoding, ErrorKind, Value, from_reader_with, from_slice_with};
#[cfg(feature = "facet")]
use nbt::{from_reader, from_slice};

fn options(max_bytes: usize, max_memory: usize, max_depth: usize) -> DecodeOptions {
    DecodeOptions::new()
        .with_max_bytes(max_bytes)
        .with_max_memory(max_memory)
        .with_max_depth(max_depth)
}

fn list_of_empty_compounds(count: u32) -> Vec<u8> {
    let mut bytes = vec![9, 0, 0, 10];
    bytes.extend(count.to_le_bytes());
    bytes.extend(std::iter::repeat_n(0u8, count as usize));
    bytes
}

fn nested_lists(depth: usize) -> Vec<u8> {
    let mut bytes = vec![9, 0, 0];
    for _ in 1..depth {
        bytes.push(9);
        bytes.extend(1u32.to_le_bytes());
    }
    bytes.push(1);
    bytes.extend(0u32.to_le_bytes());
    bytes
}

#[test]
fn input_past_max_bytes_is_refused() {
    let bytes = list_of_empty_compounds(100);
    let result = from_reader_with::<Value>(
        &mut bytes.as_slice(),
        Encoding::LittleEndian,
        &options(50, usize::MAX, 64),
    );
    let err = result.expect_err("input past the limit");
    assert!(
        matches!(err.kind(), ErrorKind::MaxBytesExceeded { max: 50, .. }),
        "{err}"
    );
    assert!(err.offset().is_some(), "{err}");
}

#[cfg(feature = "facet")]
#[test]
fn values_past_max_memory_are_refused() {
    let bytes = list_of_empty_compounds(1000);
    let as_value = from_reader_with::<Value>(
        &mut bytes.as_slice(),
        Encoding::LittleEndian,
        &options(usize::MAX, 1000, 64),
    );
    let err = as_value.expect_err("too much memory");
    assert!(
        matches!(err.kind(), ErrorKind::MaxMemoryExceeded { max: 1000, .. }),
        "{err}"
    );
    assert!(err.offset().is_some(), "{err}");

    let as_maps = nbt::facet::from_slice_with::<Vec<HashMap<String, i8>>>(
        &bytes,
        Encoding::LittleEndian,
        &options(usize::MAX, 1000, 64),
    );
    let err = as_maps.expect_err("too much memory");
    assert!(
        matches!(err.kind(), ErrorKind::MaxMemoryExceeded { max: 1000, .. }),
        "{err}"
    );
}

#[cfg(feature = "facet")]
#[test]
fn six_megabytes_of_empty_compounds_hit_the_default_memory_limit() {
    let bytes = list_of_empty_compounds(6_000_000);
    for result in [
        from_slice::<Value>(&bytes, Encoding::LittleEndian).map(drop),
        nbt::facet::from_slice::<Vec<Compound>>(&bytes, Encoding::LittleEndian).map(drop),
        from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian).map(drop),
    ] {
        let err = result.expect_err("amplified allocation");
        assert!(
            matches!(err.kind(), ErrorKind::MaxMemoryExceeded { .. }),
            "{err}"
        );
    }
}

#[cfg(feature = "facet")]
#[test]
fn large_structs_count_their_size_against_the_memory_limit() {
    #[derive(Facet, Default)]
    #[facet(default)]
    struct Big {
        a: Option<[i64; 32]>,
    }
    let bytes = list_of_empty_compounds(100);
    let err = nbt::facet::from_slice_with::<Vec<Big>>(
        &bytes,
        Encoding::LittleEndian,
        &options(usize::MAX, 100 * size_of::<Big>() - 1, 64),
    )
    .map(drop)
    .expect_err("100 structs exceed the limit");
    assert!(
        matches!(err.kind(), ErrorKind::MaxMemoryExceeded { .. }),
        "{err}"
    );
}

#[cfg(feature = "facet")]
#[test]
fn a_large_array_fits_the_default_limits() {
    #[derive(Facet)]
    struct Arrays {
        bytes: Vec<u8>,
        ints: nbt::IntArray,
        list: Vec<i32>,
    }
    let arrays = Arrays {
        bytes: vec![1; 24 << 20],
        ints: nbt::IntArray(vec![2; 4 << 20]),
        list: vec![3; 4 << 20],
    };
    for encoding in [Encoding::LittleEndian, Encoding::NetworkLittleEndian] {
        let bytes = nbt::facet::to_vec(&arrays, encoding).unwrap();
        let back: Arrays = nbt::facet::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back.bytes.len(), 24 << 20);
        assert_eq!(back.ints.len(), 4 << 20);
        assert_eq!(back.list.len(), 4 << 20);
        let value: Value = from_slice(&bytes, encoding).unwrap();
        assert_eq!(
            value
                .get("list")
                .and_then(Value::as_list)
                .and_then(nbt::List::as_ints)
                .map(<[i32]>::len),
            Some(4 << 20)
        );
        assert_eq!(
            value
                .get("ints")
                .and_then(Value::as_int_array)
                .map(<[i32]>::len),
            Some(4 << 20)
        );
    }
}

#[test]
fn a_length_prefix_beyond_the_input_fails_before_allocating() {
    let mut bytes = vec![11u8, 0, 0];
    bytes.extend(i32::MAX.to_le_bytes());
    let err = from_slice_with::<Value>(
        &bytes,
        Encoding::LittleEndian,
        &options(usize::MAX, usize::MAX, 64),
    )
    .expect_err("truncated");
    assert!(matches!(err.kind(), ErrorKind::UnexpectedEof), "{err}");
}

#[test]
fn nesting_past_max_depth_is_refused() {
    let limits = options(usize::MAX, usize::MAX, 8);
    assert!(
        from_reader_with::<Value>(
            &mut nested_lists(8).as_slice(),
            Encoding::LittleEndian,
            &limits
        )
        .is_ok()
    );
    let err = from_reader_with::<Value>(
        &mut nested_lists(9).as_slice(),
        Encoding::LittleEndian,
        &limits,
    )
    .expect_err("nesting past the limit");
    assert!(
        matches!(err.kind(), ErrorKind::MaxDepthExceeded { max: 8, .. }),
        "{err}"
    );
    assert!(err.offset().is_some(), "{err}");
}

#[test]
fn a_document_within_its_limits_decodes() {
    let bytes = list_of_empty_compounds(10);
    let value = from_reader_with::<Value>(
        &mut bytes.as_slice(),
        Encoding::LittleEndian,
        &options(bytes.len(), 10 * size_of::<Compound>(), 2),
    );
    assert!(value.is_ok(), "{value:?}");
}

#[test]
fn the_plain_functions_use_bounded_defaults() {
    let defaults = DecodeOptions::default();
    assert_eq!(defaults, DecodeOptions::new());
    assert_eq!(defaults.max_bytes(), DecodeOptions::DEFAULT_MAX_BYTES);
    assert_eq!(defaults.max_memory(), DecodeOptions::DEFAULT_MAX_MEMORY);
    assert_eq!(defaults.max_depth(), None);
}

#[test]
fn varint_decoding_honours_the_limits_too() {
    let mut bytes = vec![9u8, 0, 10, 40];
    bytes.extend([0u8; 20]);
    let result = from_reader_with::<Value>(
        &mut bytes.as_slice(),
        Encoding::NetworkLittleEndian,
        &options(usize::MAX, 10, 64),
    );
    let err = result.expect_err("too much memory");
    assert!(
        matches!(err.kind(), ErrorKind::MaxMemoryExceeded { max: 10, .. }),
        "{err}"
    );
}

#[test]
fn builders_set_one_limit_each_and_getters_read_them_back() {
    let options = DecodeOptions::new()
        .with_max_bytes(1)
        .with_max_memory(2)
        .with_max_depth(3);
    assert_eq!(
        (
            options.max_bytes(),
            options.max_memory(),
            options.max_depth()
        ),
        (1, 2, Some(3))
    );

    assert!(!options.allow_duplicate_keys());
    assert!(
        options
            .with_allow_duplicate_keys(true)
            .allow_duplicate_keys()
    );

    let only_depth = DecodeOptions::new().with_max_depth(7);
    assert_eq!(only_depth.max_bytes(), DecodeOptions::DEFAULT_MAX_BYTES);
    assert_eq!(only_depth.max_memory(), DecodeOptions::DEFAULT_MAX_MEMORY);
    assert_eq!(only_depth.max_depth(), Some(7));
}

#[test]
fn the_default_constants_have_their_documented_values() {
    assert_eq!(DecodeOptions::DEFAULT_MAX_BYTES, 64 << 20);
    assert_eq!(DecodeOptions::DEFAULT_MAX_MEMORY, 128 << 20);
    assert_eq!(DecodeOptions::DEFAULT_MAX_DEPTH, 512);
}

#[test]
fn default_equals_new_and_options_are_copy_eq_and_hash() {
    let options = DecodeOptions::new();
    assert_eq!(DecodeOptions::default(), options);
    let copy = options;
    assert_eq!(copy, options);
    assert_ne!(options, options.with_max_depth(1));
    let set: std::collections::HashSet<_> = [options, copy, options.with_max_bytes(1)].into();
    assert_eq!(set.len(), 2);
}

#[test]
fn encodings_are_copy_eq_hash_and_debug() {
    let all = [
        Encoding::BigEndian,
        Encoding::LittleEndian,
        Encoding::NetworkLittleEndian,
    ];
    let set: std::collections::HashSet<_> = all.into_iter().collect();
    assert_eq!(set.len(), 3);
    assert_eq!(
        format!("{:?}", Encoding::NetworkLittleEndian),
        "NetworkLittleEndian"
    );
}

#[test]
fn a_zero_depth_limit_refuses_any_container_root() {
    let bytes = [10, 0, 0, 0];
    let err = from_slice_with::<Value>(&bytes, Encoding::BigEndian, &options(1 << 20, 1 << 20, 0))
        .unwrap_err();
    assert!(
        matches!(err.kind(), nbt::ErrorKind::MaxDepthExceeded { .. }),
        "{err}"
    );
}

#[test]
fn a_zero_byte_limit_refuses_any_input() {
    let bytes = [10, 0, 0, 0];
    assert!(
        from_slice_with::<Value>(&bytes, Encoding::BigEndian, &options(0, 1 << 20, 8)).is_err()
    );
}

#[cfg(feature = "facet")]
#[test]
fn repeated_facet_map_keys_count_against_the_memory_limit() {
    let mut bytes = vec![10, 0, 0];
    for _ in 0..1000 {
        bytes.extend([1, 1, 0, b'k', 1]);
    }
    bytes.push(0);
    let decode = |max_memory| {
        nbt::facet::from_slice_with::<HashMap<String, i8>>(
            &bytes,
            Encoding::LittleEndian,
            &options(usize::MAX, max_memory, 64).with_allow_duplicate_keys(true),
        )
    };
    let err = decode(8 << 10).expect_err("every repeat uses memory");
    assert!(
        matches!(err.kind(), ErrorKind::MaxMemoryExceeded { .. }),
        "{err}"
    );
    assert_eq!(decode(1 << 20).unwrap()["k"], 1);
}

#[cfg(feature = "serde")]
mod serde_sizes {
    use super::*;
    use serde::Deserialize;
    use std::collections::BTreeMap;

    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Big {
        a: [i64; 32],
    }

    #[derive(Deserialize)]
    struct Holder {
        big: Big,
    }

    const LIMIT: usize = 100 * size_of::<Big>() - 1;

    fn map_of_empty_compounds(len: u8) -> Vec<u8> {
        let mut bytes = vec![10, 0, 0];
        for i in 0..len {
            bytes.extend([10, 1, 0, i, 0]);
        }
        bytes.push(0);
        bytes
    }

    fn assert_too_large<T>(result: nbt::Result<T>) {
        let err = result.map(drop).expect_err("the values exceed the limit");
        assert!(
            matches!(err.kind(), ErrorKind::MaxMemoryExceeded { .. }),
            "{err}"
        );
    }

    #[test]
    fn large_elements_and_map_values_are_counted() {
        let list = list_of_empty_compounds(100);
        let map = map_of_empty_compounds(100);
        for duplicates in [false, true] {
            let options = options(usize::MAX, LIMIT, 64).with_allow_duplicate_keys(duplicates);
            let e = Encoding::LittleEndian;
            assert_too_large(nbt::serde::from_slice_with::<Vec<Big>>(&list, e, &options));
            assert_too_large(nbt::serde::from_slice_with::<BTreeMap<String, Big>>(
                &map, e, &options,
            ));
            assert_too_large(nbt::serde::from_slice_with::<BTreeMap<String, Vec<Big>>>(
                &[&[10, 0, 0, 9, 1, 0, b'v'], &list[3..], &[0]].concat(),
                e,
                &options,
            ));
        }
    }

    #[cfg(feature = "snbt")]
    #[test]
    fn large_elements_and_map_values_are_counted_in_text() {
        let options = options(usize::MAX, LIMIT, 64);
        let list = format!("[{}{{}}]", "{},".repeat(99));
        let map: String = (0..100).map(|i| format!("k{i}:{{}},")).collect();
        assert_too_large(nbt::serde::snbt::from_str_with::<Vec<Big>>(&list, &options));
        assert_too_large(nbt::serde::snbt::from_str_with::<BTreeMap<String, Big>>(
            &format!("{{{map}}}"),
            &options,
        ));
    }

    #[test]
    fn struct_fields_are_not_counted_twice() {
        let bytes = [10, 0, 0, 10, 3, 0, b'b', b'i', b'g', 0, 0];
        for duplicates in [false, true] {
            let options = options(usize::MAX, 200, 64).with_allow_duplicate_keys(duplicates);
            let holder: Holder =
                nbt::serde::from_slice_with(&bytes, Encoding::LittleEndian, &options).unwrap();
            assert_eq!(holder.big.a, [0; 32]);
        }
    }

    #[test]
    fn converting_a_value_in_memory_has_no_memory_limit() {
        let value = nbt::Value::from(nbt::List::from(vec![Compound::new(); 100]));
        let options = options(usize::MAX, 0, 64);
        let borrowed: Vec<Big> = nbt::serde::from_value_ref_with(&value, &options).unwrap();
        let owned: Vec<Big> = nbt::serde::from_value_with(value, &options).unwrap();
        assert_eq!(borrowed.len(), owned.len());
    }
}
