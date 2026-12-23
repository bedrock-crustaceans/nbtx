use facet::Facet;
use nbt::{Compound, Encoding, List, Value, compound};

#[derive(Facet, Debug, PartialEq)]
struct Item {
    id: String,
    count: i8,
}

fn main() -> nbt::Result<()> {
    let mut chest = compound! {
        "id" => "minecraft:chest",
        "Lock" => "",
        "Items" => List::Compound(vec![
            compound! { "id" => "minecraft:apple", "count" => 3i8 },
            compound! { "id" => "minecraft:stone", "count" => 64i8 },
        ]),
    };

    chest.remove("Lock");
    chest.insert("CustomName", "Loot");
    if let Some(items) = chest.get_list_mut("Items") {
        items.push(compound! { "id" => "minecraft:torch", "count" => 16i8 })?;
    }

    let bytes = nbt::to_vec(&chest, Encoding::LittleEndian)?;
    let value: Value = nbt::from_slice(&bytes, Encoding::LittleEndian)?;

    let root = value.as_compound().expect("the root is a compound");
    println!("keys in order: {:?}", root.keys().collect::<Vec<_>>());
    println!("name: {:?}", root.get_str("CustomName"));

    let items = root
        .get_list("Items")
        .and_then(List::as_compounds)
        .unwrap_or_default();
    for item in items {
        let id = item.get_str("id").unwrap_or("?");
        let count = item.get_byte("count").unwrap_or(0);
        println!("  {count:>2} x {id}");
    }

    let typed: Vec<Item> = items
        .iter()
        .map(|c| nbt::facet::from_value(Value::from(c.clone())))
        .collect::<nbt::Result<_>>()?;
    println!("as structs: {typed:?}");

    let back: Compound = nbt::facet::to_value(&typed[0])?
        .into_compound()
        .expect("structs are compounds");
    assert_eq!(back, items[0]);

    let mixed = List::try_from(vec![Value::Int(1), Value::from("two")]);
    println!("lists hold one tag: {}", mixed.unwrap_err());
    Ok(())
}
