use std::error::Error;

use nbt::{Encoding, Value, compound};

fn read_level_dat(file: &[u8]) -> Result<(u32, Value), Box<dyn Error>> {
    let (header, payload) = file.split_at_checked(8).ok_or("level.dat is too short")?;
    let version = u32::from_le_bytes(header[..4].try_into()?);
    let len = u32::from_le_bytes(header[4..].try_into()?) as usize;
    if len != payload.len() {
        return Err("level.dat length does not match its header".into());
    }
    Ok((version, nbt::from_slice(payload, Encoding::LittleEndian)?))
}

fn write_level_dat(version: u32, root: &Value) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut file = vec![0; 8];
    nbt::to_writer(&mut file, root, Encoding::LittleEndian)?;
    let len = u32::try_from(file.len() - 8)?;
    file[..4].copy_from_slice(&version.to_le_bytes());
    file[4..8].copy_from_slice(&len.to_le_bytes());
    Ok(file)
}

fn main() -> Result<(), Box<dyn Error>> {
    let original = write_level_dat(
        10,
        &compound! { "LevelName" => "My World", "GameType" => 0, "RandomSeed" => 42i64 }.into(),
    )?;

    if let Err(err) = nbt::from_slice::<Value>(&original, Encoding::LittleEndian) {
        println!("without skipping the header: {err}");
    }

    let (version, mut root) = read_level_dat(&original)?;
    println!("storage version {version}: {:?}", root.get("LevelName"));

    if let Value::Compound(level) = &mut root {
        level.insert("LevelName", "Renamed World");
        level.insert("GameType", 1);
    }
    let saved = write_level_dat(version, &root)?;
    let (_, back) = read_level_dat(&saved)?;
    println!("saved: {:?}", back.get("LevelName"));
    assert_eq!(back, root);
    Ok(())
}
