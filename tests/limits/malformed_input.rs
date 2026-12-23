use crate::support::hex;
use bstr::BString;
use nbt::{Compound, Encoding, List, Value, from_reader, to_vec};

fn compound(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Compound(
        entries
            .into_iter()
            .map(|(k, v)| (BString::from(k), v))
            .collect::<Compound>(),
    )
}

mod be {
    pub fn str_payload(out: &mut Vec<u8>, s: &[u8]) {
        out.extend_from_slice(&(s.len() as u16).to_be_bytes());
        out.extend_from_slice(s);
    }
    pub fn root_compound() -> Vec<u8> {
        let mut v = vec![10u8];
        str_payload(&mut v, b"");
        v
    }
    pub fn entry_header(out: &mut Vec<u8>, tag: u8, key: &[u8]) {
        out.push(tag);
        str_payload(out, key);
    }
    pub fn end(out: &mut Vec<u8>) {
        out.push(0);
    }
}

#[test]
fn unknown_tag_id_is_rejected_little_endian() {
    let bytes = hex(concat!("0a0000", "0d", "010061", "00"));
    assert!(from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian).is_err());
}

#[test]
fn every_out_of_range_tag_id_is_rejected() {
    for bad in [13u8, 14, 200, 255] {
        let mut buf = be::root_compound();
        be::entry_header(&mut buf, bad, b"x");
        be::end(&mut buf);
        let res: Result<Value, _> = from_reader(&mut buf.as_slice(), Encoding::BigEndian);
        assert!(res.is_err(), "tag id {bad} must be rejected");
    }
}

#[test]
fn invalid_list_element_type_is_rejected() {
    let bytes = hex(concat!("0a0000", "09", "010061", "0d", "00000000", "00"));
    assert!(from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian).is_err());
}

#[test]
fn empty_list_of_tag_end_is_accepted_but_a_non_empty_one_is_not() {
    let empty = hex(concat!("0a0000", "09", "010061", "00", "00000000", "00"));
    let v: Value = from_reader(&mut empty.as_slice(), Encoding::LittleEndian).unwrap();
    assert_eq!(
        v,
        compound([("a", Value::List(List::End))]),
        "an empty TAG_End list is legal"
    );

    let nonempty = hex(concat!("0a0000", "09", "010061", "00", "01000000", "00"));
    assert!(from_reader::<Value>(&mut nonempty.as_slice(), Encoding::LittleEndian).is_err());
}

#[test]
fn non_empty_list_of_tag_end_is_rejected() {
    let mut buf = be::root_compound();
    be::entry_header(&mut buf, 9, b"l");
    buf.push(0);
    buf.extend_from_slice(&3i32.to_be_bytes());
    be::end(&mut buf);
    let res: Result<Value, _> = from_reader(&mut buf.as_slice(), Encoding::BigEndian);
    assert!(res.is_err(), "non-empty list of TAG_End must be rejected");
}

#[test]
fn list_of_tag_end_with_one_element_is_rejected() {
    let mut buf = be::root_compound();
    be::entry_header(&mut buf, 9, b"list");
    buf.push(0);
    buf.extend_from_slice(&1i32.to_be_bytes());
    be::end(&mut buf);
    let res: Result<Value, _> = from_reader(&mut buf.as_slice(), Encoding::BigEndian);
    assert!(res.is_err(), "non-empty list of TAG_End must be rejected");
}

#[test]
fn lone_tag_end_byte_is_rejected() {
    assert!(from_reader::<Value>(&mut [0x00u8].as_slice(), Encoding::LittleEndian).is_err());
}

#[test]
fn tag_end_at_the_root_is_rejected() {
    let res: Result<Value, _> = from_reader(&mut [0u8, 0, 0].as_slice(), Encoding::BigEndian);
    assert!(res.is_err(), "TAG_End root must be rejected");
}

#[test]
fn truncated_payload_is_rejected() {
    let bytes = hex(concat!("0a0000", "03", "010061", "0100"));
    assert!(from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian).is_err());
}

#[test]
fn negative_array_and_list_lengths_are_rejected() {
    for tag in ["07", "0b", "0c"] {
        let bytes = hex(&format!("0a0000{tag}010061ffffffff00"));
        assert!(
            from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian).is_err(),
            "tag {tag}: negative length must error"
        );
    }
    let list = hex(concat!("0a0000", "09", "010061", "02", "ffffffff", "00"));
    assert!(from_reader::<Value>(&mut list.as_slice(), Encoding::LittleEndian).is_err());
}

#[test]
fn negative_byte_array_length_is_rejected() {
    let mut buf = be::root_compound();
    be::entry_header(&mut buf, 7, b"a");
    buf.extend_from_slice(&(-5i32).to_be_bytes());
    be::end(&mut buf);
    let res: Result<Value, _> = from_reader(&mut buf.as_slice(), Encoding::BigEndian);
    assert!(res.is_err(), "negative ByteArray length must be rejected");
}

#[test]
fn negative_array_length_is_rejected_before_allocating() {
    let mut buf = be::root_compound();
    be::entry_header(&mut buf, 7, b"a");
    buf.extend_from_slice(&(-5i32).to_be_bytes());
    be::end(&mut buf);
    let res: Result<Value, _> = from_reader(&mut buf.as_slice(), Encoding::BigEndian);
    assert!(res.is_err(), "negative array length must be rejected");
}

#[test]
fn every_truncation_point_errors() {
    let full = to_vec(
        &compound([
            ("s", Value::String(BString::from("hello"))),
            ("ia", Value::IntArray(vec![1, 2, 3])),
            ("l", Value::List(List::Long(vec![7]))),
        ]),
        Encoding::BigEndian,
    )
    .unwrap();
    for cut in 1..full.len() {
        let res: Result<Value, _> = from_reader(&mut &full[..cut], Encoding::BigEndian);
        assert!(res.is_err(), "truncation at {cut} must error");
    }
}

#[test]
fn truncated_input_never_panics() {
    let value = compound([
        ("s", Value::String("hello".into())),
        ("a", Value::IntArray(vec![1, 2, 3, 4])),
    ]);
    let bytes = to_vec(&value, Encoding::BigEndian).unwrap();
    for cut in 0..bytes.len() {
        let _res: Result<Value, _> = from_reader(&mut &bytes[..cut], Encoding::BigEndian);
    }
    let res: Result<Value, _> = from_reader(&mut [99u8, 0, 0].as_slice(), Encoding::BigEndian);
    assert!(res.is_err());
}
