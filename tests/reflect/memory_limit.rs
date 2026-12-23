use std::collections::BTreeMap;

use facet::Facet;
use nbt::{Compound, DecodeOptions, Encoding, Error, ErrorKind, Value, compound};

#[derive(Facet, Debug)]
struct Large {
    #[facet(default)]
    cells: [[i64; 32]; 32],
}

#[derive(Facet, Debug)]
struct Items {
    items: Vec<Large>,
}

#[derive(Facet, Debug)]
struct Flattened {
    #[facet(flatten)]
    items: Items,
}

#[derive(Facet, Debug)]
struct Boxes {
    items: Vec<Box<Large>>,
}

#[derive(Facet, Debug)]
struct Entries {
    items: BTreeMap<String, Large>,
}

fn assert_too_large<T: std::fmt::Debug>(result: Result<T, Error>, max: usize) {
    let err = result.map(|_| ()).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::MaxMemoryExceeded { max: m, .. } if *m == max),
        "{err}"
    );
}

#[test]
fn every_typed_path_applies_the_memory_limit() {
    const MAX: usize = 1 << 20;
    let options = DecodeOptions::new().with_max_memory(MAX);
    let last_wins = options.with_allow_duplicate_keys(true);
    let list: Value = compound! { "items" => vec![Compound::new(); 1000] }.into();
    let map: Value = compound! {
        "items" => (0..1000).map(|i| (i.to_string(), Compound::new())).collect::<Compound>()
    }
    .into();

    let encoding = Encoding::LittleEndian;
    let bytes = nbt::to_vec(&list, encoding).unwrap();
    assert_too_large(
        nbt::facet::from_slice_with::<Items>(&bytes, encoding, &options),
        MAX,
    );
    assert_too_large(
        nbt::facet::from_slice_with::<Items>(&bytes, encoding, &last_wins),
        MAX,
    );
    assert_too_large(
        nbt::facet::from_slice_with::<Boxes>(&bytes, encoding, &last_wins),
        MAX,
    );
    assert_too_large(
        nbt::facet::from_slice_with::<Flattened>(&bytes, encoding, &options),
        MAX,
    );
    assert_too_large(
        nbt::facet::from_value_with::<Items>(list.clone(), &options),
        MAX,
    );
    assert_too_large(nbt::facet::from_value_with::<Boxes>(list, &options), MAX);

    let bytes = nbt::to_vec(&map, encoding).unwrap();
    assert_too_large(
        nbt::facet::from_slice_with::<Entries>(&bytes, encoding, &options),
        MAX,
    );
    assert_too_large(
        nbt::facet::from_slice_with::<Entries>(&bytes, encoding, &last_wins),
        MAX,
    );
    assert_too_large(nbt::facet::from_value_with::<Entries>(map, &options), MAX);
}

#[test]
fn a_flattened_field_shares_the_limit_of_its_document() {
    #[derive(Facet, Debug)]
    struct Shared {
        first: Vec<Large>,
        #[facet(flatten)]
        rest: Items,
    }
    let doc = compound! {
        "first" => vec![Compound::new(); 10],
        "items" => vec![Compound::new(); 10],
    };
    let bytes = nbt::to_vec(&doc, Encoding::LittleEndian).unwrap();
    let decode = |max| {
        let options = DecodeOptions::new().with_max_memory(max);
        nbt::facet::from_slice_with::<Shared>(&bytes, Encoding::LittleEndian, &options)
    };
    let half = 10 * size_of::<Large>();
    assert!(decode(2 * half + 4096).is_ok());
    assert_too_large(decode(half + 4096), half + 4096);
}

#[cfg(feature = "snbt")]
#[test]
fn typed_snbt_applies_the_memory_limit() {
    const MAX: usize = 1 << 20;
    let options = DecodeOptions::new().with_max_memory(MAX);
    let text = format!("{{items:[{}]}}", vec!["{}"; 1000].join(","));
    assert_too_large(
        nbt::facet::snbt::from_str_with::<Items>(&text, &options),
        MAX,
    );
}
