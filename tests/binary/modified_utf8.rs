#[cfg(feature = "facet")]
use std::collections::BTreeMap;

use nbt::{Encoding, Value, from_reader, to_vec};

const TEXT: &str = "\0\u{1F600}";
const JAVA_WRITE_UTF: [u8; 10] = [0x00, 0x08, 0xC0, 0x80, 0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80];

fn string_root(payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![8, 0, 0];
    bytes.extend(payload);
    bytes
}

#[cfg(feature = "facet")]
#[test]
fn big_endian_strings_are_written_as_java_modified_utf8() {
    assert_eq!(
        nbt::facet::to_vec(&TEXT.to_string(), Encoding::BigEndian).unwrap(),
        string_root(&JAVA_WRITE_UTF)
    );
}

#[cfg(feature = "facet")]
#[test]
fn big_endian_strings_read_java_modified_utf8() {
    let text: String = nbt::facet::from_reader(
        &mut string_root(&JAVA_WRITE_UTF).as_slice(),
        Encoding::BigEndian,
    )
    .unwrap();
    assert_eq!(text, TEXT);
}

#[cfg(feature = "facet")]
#[test]
fn big_endian_map_keys_use_java_modified_utf8() {
    let map = BTreeMap::from([(TEXT.to_string(), 1i8)]);
    let bytes = nbt::facet::to_vec(&map, Encoding::BigEndian).unwrap();
    assert_eq!(&bytes[3..6], &[1, 0x00, 0x08]);
    assert_eq!(&bytes[6..14], &JAVA_WRITE_UTF[2..]);
    let back: BTreeMap<String, i8> =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, map);
}

#[cfg(feature = "facet")]
#[test]
fn big_endian_strings_still_read_plain_utf8() {
    let mut payload = vec![0x00, 0x05, 0x00];
    payload.extend(&TEXT.as_bytes()[1..]);
    let text: String =
        nbt::facet::from_reader(&mut string_root(&payload).as_slice(), Encoding::BigEndian)
            .unwrap();
    assert_eq!(text, TEXT);
}

#[cfg(feature = "facet")]
#[test]
fn little_endian_strings_stay_plain_utf8() {
    let bytes = nbt::facet::to_vec(&TEXT.to_string(), Encoding::LittleEndian).unwrap();
    assert_eq!(&bytes[3..5], &[5, 0]);
    assert_eq!(&bytes[5..], TEXT.as_bytes());
    let text: String =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
    assert_eq!(text, TEXT);
}

#[test]
fn big_endian_values_keep_raw_bytes() {
    let value: Value = from_reader(
        &mut string_root(&JAVA_WRITE_UTF).as_slice(),
        Encoding::BigEndian,
    )
    .unwrap();
    assert_eq!(
        to_vec(&value, Encoding::BigEndian).unwrap(),
        string_root(&JAVA_WRITE_UTF)
    );
}

#[test]
fn big_endian_values_hold_utf8() {
    let value: Value = from_reader(
        &mut string_root(&JAVA_WRITE_UTF).as_slice(),
        Encoding::BigEndian,
    )
    .unwrap();
    assert_eq!(value.as_str(), Some(TEXT));
    let le = to_vec(&value, Encoding::LittleEndian).unwrap();
    assert_eq!(&le[5..], TEXT.as_bytes());
}

#[cfg(feature = "facet")]
#[test]
fn big_endian_keys_and_root_names_are_converted_too() {
    let doc = nbt::Named::new(TEXT, BTreeMap::from([(TEXT.to_string(), 1i8)]));
    let bytes = nbt::facet::to_vec(&doc, Encoding::BigEndian).unwrap();
    assert_eq!(&bytes[1..11], &JAVA_WRITE_UTF);
    assert_eq!(bytes[11], 1);
    assert_eq!(&bytes[12..22], &JAVA_WRITE_UTF);

    let value: nbt::Named<Value> = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(value.name, TEXT);
    assert_eq!(value.value.get(TEXT), Some(&Value::Byte(1)));
    let back: nbt::Named<BTreeMap<String, i8>> =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, doc);
    assert_eq!(
        nbt::facet::from_value::<BTreeMap<String, i8>>(value.value).unwrap(),
        doc.value
    );
}

#[cfg(feature = "facet")]
#[test]
fn big_endian_bytes_that_are_not_text_pass_through_raw() {
    let raw = nbt::BString::from(&b"\xff\xfe"[..]);
    let bytes = nbt::facet::to_vec(&raw, Encoding::BigEndian).unwrap();
    assert_eq!(&bytes[3..], &[0, 2, 0xff, 0xfe]);
    let back: nbt::BString =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, raw);
}
