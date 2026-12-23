use std::collections::BTreeMap;

use nbt::{Encoding, IntArray, Value};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct Player {
    name: String,
    #[serde(rename = "UUID")]
    uuid: IntArray,
    pos: [f64; 3],
    health: f32,
    game_mode: GameMode,
    inventory: Vec<Item>,
    abilities: BTreeMap<String, bool>,
    spawn_dimension: Option<String>,
    extra: Value,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
enum GameMode {
    Survival,
    Creative,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Item {
    id: String,
    #[serde(rename = "Count")]
    count: i8,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "PascalCase")]
struct PlayerView<'a> {
    name: &'a str,
    inventory: Vec<ItemView<'a>>,
}

#[derive(Deserialize, Debug)]
struct ItemView<'a> {
    id: &'a str,
}

fn main() -> nbt::Result<()> {
    let player = Player {
        name: "Steve".into(),
        uuid: IntArray(vec![1, 2, 3, 4]),
        pos: [0.5, 64.0, -12.5],
        health: 20.0,
        game_mode: GameMode::Creative,
        inventory: vec![Item {
            id: "minecraft:diamond_sword".into(),
            count: 1,
        }],
        abilities: BTreeMap::from([("flying".into(), true)]),
        spawn_dimension: None,
        extra: nbt::compound! { "seen" => 3i16 }.into(),
    };

    let bytes = nbt::serde::to_vec(&player, Encoding::BigEndian)?;
    let back: Player = nbt::serde::from_slice(&bytes, Encoding::BigEndian)?;
    assert_eq!(back, player);

    let view: PlayerView = nbt::serde::from_slice(&bytes, Encoding::BigEndian)?;
    assert!(bytes.as_ptr_range().contains(&view.name.as_ptr()));
    println!(
        "{} holds {} (borrowed from the input)",
        view.name, view.inventory[0].id
    );

    let value: Value = nbt::serde::from_slice(&bytes, Encoding::BigEndian)?;
    assert_eq!(value, nbt::serde::to_value(&player)?);
    println!("UUID tag: {:?}", value.get("UUID").map(Value::tag));
    Ok(())
}
