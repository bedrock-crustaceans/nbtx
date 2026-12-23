use facet::Facet;
use nbt::{Encoding, Named, Value};

#[derive(Facet, Debug, PartialEq)]
struct Entity {
    id: i64,
    tick: i32,
    name: String,
}

fn main() -> nbt::Result<()> {
    let entity = Entity {
        id: 3,
        tick: 12,
        name: "zombie".into(),
    };

    for encoding in [
        Encoding::BigEndian,
        Encoding::LittleEndian,
        Encoding::NetworkLittleEndian,
    ] {
        let bytes = nbt::facet::to_vec(&entity, encoding)?;
        println!("{encoding:?}: {} bytes {bytes:02x?}", bytes.len());
        assert_eq!(nbt::facet::from_slice::<Entity>(&bytes, encoding)?, entity);
    }

    let le = nbt::facet::to_vec(&entity, Encoding::LittleEndian)?;
    if let Err(err) = nbt::facet::from_slice::<Entity>(&le, Encoding::BigEndian) {
        println!("little-endian bytes read as big-endian: {err}");
    }

    let named = Named::new("Entity", entity);
    let bytes = nbt::facet::to_vec(&named, Encoding::BigEndian)?;
    let back: Named<Value> = nbt::from_slice(&bytes, Encoding::BigEndian)?;
    println!("root name: {}", back.name);

    let mut stream = Vec::new();
    for tick in 0..3 {
        nbt::to_writer(
            &mut stream,
            &nbt::compound! { "tick" => tick },
            Encoding::NetworkLittleEndian,
        )?;
    }
    let mut input = stream.as_slice();
    while !input.is_empty() {
        let doc: Value = nbt::from_reader(&mut input, Encoding::NetworkLittleEndian)?;
        println!("streamed document: {doc:?}");
    }
    Ok(())
}
