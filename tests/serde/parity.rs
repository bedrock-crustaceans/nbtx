#![cfg(feature = "facet")]

use std::collections::BTreeMap;

use facet::Facet;
use nbt::{Compound, IntArray, LongArray, Value, compound};
use serde::{Deserialize, Serialize};

use crate::ENCODINGS;

#[derive(Facet, Serialize, Deserialize, Debug, PartialEq)]
#[facet(nbt::variant_as(str))]
#[repr(u8)]
enum Mode {
    Survival,
    Creative,
}

#[derive(Facet, Serialize, Deserialize, Debug, PartialEq)]
struct Item {
    id: String,
    count: i8,
    tag: Option<Compound>,
}

#[derive(Facet, Serialize, Deserialize, Debug, PartialEq)]
#[facet(rename_all = "PascalCase")]
#[serde(rename_all = "PascalCase")]
struct Player {
    name: String,
    level: i32,
    health: f32,
    alive: bool,
    port: u16,
    xp: u64,
    bytes: Vec<u8>,
    pos: [f64; 3],
    list: Vec<i32>,
    strings: Vec<String>,
    nested: Vec<Vec<i16>>,
    uuid: IntArray,
    seeds: LongArray,
    attrs: BTreeMap<String, i64>,
    nick: Option<String>,
    title: Option<String>,
    mode: Mode,
    inventory: Vec<Item>,
    extra: Value,
}

fn player() -> Player {
    Player {
        name: "Steve \u{1F600}\0".into(),
        level: 42,
        health: 19.5,
        alive: true,
        port: 65535,
        xp: u64::MAX,
        bytes: vec![0, 255],
        pos: [1.0, 2.0, 3.0],
        list: vec![1, -1],
        strings: vec!["a".into()],
        nested: vec![vec![1], vec![2, 3]],
        uuid: IntArray(vec![1, 2, 3, 4]),
        seeds: LongArray(vec![-5]),
        attrs: BTreeMap::from([("k".into(), 7)]),
        nick: Some("s".into()),
        title: None,
        mode: Mode::Creative,
        inventory: vec![
            Item {
                id: "minecraft:apple".into(),
                count: 3,
                tag: None,
            },
            Item {
                id: "minecraft:stick".into(),
                count: 1,
                tag: Some(compound! { "d" => 1i16 }),
            },
        ],
        extra: compound! { "x" => Value::IntArray(vec![]) }.into(),
    }
}

#[test]
fn facet_and_serde_write_the_same_bytes_and_read_each_other() {
    let player = player();
    for encoding in ENCODINGS {
        let facet = nbt::facet::to_vec(&player, encoding).unwrap();
        let serde = nbt::serde::to_vec(&player, encoding).unwrap();
        assert_eq!(facet, serde, "{encoding:?}");
        assert_eq!(
            nbt::facet::from_slice::<Player>(&serde, encoding).unwrap(),
            player
        );
        assert_eq!(
            nbt::serde::from_slice::<Player>(&facet, encoding).unwrap(),
            player
        );
    }
    let facet = nbt::facet::to_value(&player).unwrap();
    assert_eq!(nbt::serde::to_value(&player).unwrap(), facet);
    assert_eq!(crate::from_value::<Player>(facet.clone()).unwrap(), player);
    assert_eq!(nbt::facet::from_value::<Player>(facet).unwrap(), player);
    #[cfg(feature = "snbt")]
    assert_eq!(
        nbt::serde::snbt::to_string(&player).unwrap(),
        nbt::facet::snbt::to_string(&player).unwrap()
    );
}

#[test]
fn facet_and_serde_report_the_same_mismatches() {
    let doc = Value::from(compound! { "Name" => 1 });
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        let facet = nbt::facet::from_slice::<Player>(&bytes, encoding).unwrap_err();
        let serde = nbt::serde::from_slice::<Player>(&bytes, encoding).unwrap_err();
        assert_eq!(facet.to_string(), serde.to_string(), "{encoding:?}");
    }
}

#[test]
fn empty_sequences_decode_either_way() {
    #[derive(Facet, Serialize, Deserialize, Debug, PartialEq, Default)]
    struct Empty {
        bytes: Vec<u8>,
        ints: Vec<i32>,
        items: Vec<Item>,
    }
    for encoding in ENCODINGS {
        let facet = nbt::facet::to_vec(&Empty::default(), encoding).unwrap();
        let serde = nbt::serde::to_vec(&Empty::default(), encoding).unwrap();
        assert_eq!(
            nbt::serde::from_slice::<Empty>(&facet, encoding).unwrap(),
            Empty::default()
        );
        assert_eq!(
            nbt::facet::from_slice::<Empty>(&serde, encoding).unwrap(),
            Empty::default()
        );
    }
}
