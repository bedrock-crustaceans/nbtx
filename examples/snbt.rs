use facet::Facet;
use nbt::{Encoding, Value};

#[derive(Facet, Debug, PartialEq)]
struct Recipe {
    name: String,
    ingredients: Vec<String>,
    counts: Vec<i32>,
}

fn main() -> nbt::Result<()> {
    let text = r#"{
        id: 'minecraft:diamond_sword',
        count: 1b,
        components: {damage: 4s, unbreakable: true, "minecraft:lore": ["sharp"]},
        owner: uuid("f81d4fae-7dec-11d0-a765-00a0c91e6bf6"),
        weights: [L; 0xFFul, -1L],
    }"#;
    let item: Value = nbt::snbt::from_str(text)?;
    println!("compact: {item}");
    println!("pretty:\n{item:#}");

    let bytes = nbt::to_vec(&item, Encoding::BigEndian)?;
    let from_binary: Value = nbt::from_slice(&bytes, Encoding::BigEndian)?;
    assert_eq!(from_binary.to_string(), item.to_string());

    let recipe = Recipe {
        name: "bread".into(),
        ingredients: vec!["wheat".into()],
        counts: vec![3],
    };
    let recipe_text = nbt::facet::snbt::to_string(&recipe)?;
    println!("struct: {recipe_text}");
    assert_eq!(nbt::facet::snbt::from_str::<Recipe>(&recipe_text)?, recipe);

    let err = nbt::snbt::from_str::<Value>("{unterminated: 1").unwrap_err();
    println!("error: {err}");
    Ok(())
}
