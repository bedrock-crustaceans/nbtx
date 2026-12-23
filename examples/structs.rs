use std::collections::HashMap;

use facet::Facet;
use nbt::{BString, Encoding, IntArray, LongArray, Value};

#[derive(Facet, Debug, PartialEq)]
struct EveryTag {
    a_bool: bool,
    a_byte: i8,
    an_unsigned_byte: u8,
    a_short: i16,
    an_int: i32,
    a_long: i64,
    a_float: f32,
    a_double: f64,
    a_string: String,
    raw_bytes: BString,
    a_byte_array: Vec<u8>,
    an_int_array: IntArray,
    a_long_array: LongArray,
    a_list: Vec<String>,
    an_int_list: Vec<i32>,
    a_map: HashMap<String, i16>,
    a_compound: Position,
    an_option: Option<i32>,
}

#[derive(Facet, Debug, PartialEq)]
struct Position {
    x: f64,
    y: f64,
    z: f64,
}

#[derive(Facet, Debug, PartialEq)]
#[facet(nbt::variant_as(str))]
#[repr(u8)]
enum GameMode {
    #[facet(rename = "survival")]
    Survival,
    #[facet(rename = "creative")]
    Creative,
}

#[derive(Facet, Debug, PartialEq)]
#[facet(nbt::variant_as(u8))]
#[repr(u8)]
enum Difficulty {
    Peaceful = 0,
    Normal = 2,
}

#[derive(Facet, Debug, PartialEq)]
#[facet(rename_all = "PascalCase", deny_unknown_fields)]
struct Level {
    level_name: String,
    game_type: GameMode,
    difficulty: Difficulty,
    #[facet(nbt::lenient_width(i8))]
    spawn_y: i32,
    #[facet(default)]
    hardcore: bool,
    #[facet(skip)]
    cached: Option<String>,
}

fn main() -> nbt::Result<()> {
    let every = EveryTag {
        a_bool: true,
        a_byte: -3,
        an_unsigned_byte: 200,
        a_short: 300,
        an_int: 70_000,
        a_long: 5_000_000_000,
        a_float: 1.5,
        a_double: 2.25,
        a_string: "hello".into(),
        raw_bytes: BString::from(&b"\xffnot utf-8"[..]),
        a_byte_array: vec![0xde, 0xad],
        an_int_array: IntArray(vec![1, 2, 3]),
        a_long_array: LongArray(vec![-1, -2]),
        a_list: vec!["first".into(), "second".into()],
        an_int_list: vec![4, 5],
        a_map: HashMap::from([("stack".into(), 64)]),
        a_compound: Position {
            x: 0.5,
            y: 64.0,
            z: -0.5,
        },
        an_option: None,
    };

    let value = nbt::facet::to_value(&every)?;
    for (key, field) in value.as_compound().expect("structs are compounds") {
        println!("{key:<18} {}", field.tag());
    }
    let bytes = nbt::facet::to_vec(&every, Encoding::LittleEndian)?;
    assert_eq!(
        nbt::facet::from_slice::<EveryTag>(&bytes, Encoding::LittleEndian)?,
        every
    );

    let stored = Value::from(nbt::compound! {
        "LevelName" => "world",
        "GameType" => "creative",
        "Difficulty" => 2i8,
        "SpawnY" => 64i8,
    });
    let level: Level = nbt::facet::from_value(stored)?;
    println!("\n{level:?}");

    let unknown = nbt::compound! { "LevelName" => "world", "Seed" => 1i64 };
    let err = nbt::facet::from_value::<Level>(unknown.into()).unwrap_err();
    println!("deny_unknown_fields: {err}");
    Ok(())
}
