use nbt::{Compound, Encoding};

fn compound_of_unique_bytes(count: usize) -> Vec<u8> {
    let mut bytes = vec![10, 0, 0];
    for i in 0..count {
        let key = format!("k{i}");
        bytes.push(1);
        bytes.extend((key.len() as u16).to_le_bytes());
        bytes.extend(key.as_bytes());
        bytes.push(0);
    }
    bytes.push(0);
    bytes
}

#[test]
fn decoding_many_unique_keys_into_a_compound_keeps_every_key() {
    let count = 60_000;
    let bytes = compound_of_unique_bytes(count);

    let map: Compound = nbt::from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();

    assert_eq!(map.len(), count);
}

#[cfg(feature = "facet")]
#[test]
fn decoding_many_unique_keys_into_a_map_keeps_every_key() {
    let count = 60_000;
    let bytes = compound_of_unique_bytes(count);

    let map: std::collections::HashMap<String, i8> =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();

    assert_eq!(map.len(), count);
}
