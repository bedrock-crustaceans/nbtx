use facet::Facet;
use nbt::Encoding;

#[derive(Facet, Debug, PartialEq)]
struct Player {
    name: String,
    level: i32,
    health: f32,
}

fn main() -> nbt::Result<()> {
    let player = Player {
        name: "Steve".into(),
        level: 42,
        health: 19.5,
    };

    let bytes = nbt::facet::to_vec(&player, Encoding::BigEndian)?;
    println!("{} bytes: {bytes:02x?}", bytes.len());

    let decoded: Player = nbt::facet::from_slice(&bytes, Encoding::BigEndian)?;
    println!("{decoded:?}");
    assert_eq!(decoded, player);
    Ok(())
}
