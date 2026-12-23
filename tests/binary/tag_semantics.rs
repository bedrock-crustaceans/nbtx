use crate::support::hex;
use bstr::BString;
use nbt::{Compound, Encoding, ErrorKind, List, Value, from_reader, to_vec};

fn compound(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Compound(
        entries
            .into_iter()
            .map(|(k, v)| (BString::from(k), v))
            .collect::<Compound>(),
    )
}

fn root(key: &str, v: Value) -> Value {
    Value::Compound(Compound::from([(BString::from(key), v)]))
}

fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.as_compound().unwrap().get(key).unwrap()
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

const ENCODINGS: [Encoding; 3] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
];

#[test]
fn tag_ids_are_fixed() {
    use nbt::Tag::*;
    for (tag, id) in [
        (End, 0u8),
        (Byte, 1),
        (Short, 2),
        (Int, 3),
        (Long, 4),
        (Float, 5),
        (Double, 6),
        (ByteArray, 7),
        (String, 8),
        (List, 9),
        (Compound, 10),
        (IntArray, 11),
        (LongArray, 12),
    ] {
        assert_eq!(tag as u8, id, "tag id mismatch for {tag}");
    }
}

#[test]
fn every_tag_type_roundtrips_in_all_variants() {
    let doc = compound([
        ("byte", Value::Byte(1)),
        ("short", Value::Short(1)),
        ("int", Value::Int(1)),
        ("long", Value::Long(1)),
        ("float", Value::Float(1.0)),
        ("double", Value::Double(1.0)),
        ("bytearray", Value::ByteArray(vec![1])),
        ("string", Value::String(BString::from("string"))),
        ("list", Value::List(List::Byte(vec![1]))),
        ("intarray", Value::IntArray(vec![1])),
    ]);

    for enc in ENCODINGS {
        let bytes = to_vec(&doc, enc).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, doc, "round-trip failed for {enc:?}");
    }
}

#[test]
fn every_tag_type_including_long_array_reencodes_identically() {
    let value = Value::Compound(Compound::from([
        (BString::from("a_byte"), Value::Byte(1)),
        (BString::from("b_short"), Value::Short(1)),
        (BString::from("c_int"), Value::Int(1)),
        (BString::from("d_long"), Value::Long(1)),
        (BString::from("e_float"), Value::Float(1.0)),
        (BString::from("f_double"), Value::Double(1.0)),
        (BString::from("g_bytearray"), Value::ByteArray(vec![1])),
        (BString::from("h_string"), Value::String("string".into())),
        (BString::from("i_list"), Value::List(List::Byte(vec![1]))),
        (BString::from("j_intarray"), Value::IntArray(vec![1])),
        (BString::from("k_longarray"), Value::LongArray(vec![1])),
    ]));

    for enc in ENCODINGS {
        let bytes = to_vec(&value, enc).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, value, "value equality after decode");
        assert_eq!(
            to_vec(&back, enc).unwrap(),
            bytes,
            "byte-identical re-encode"
        );
    }
}

#[test]
fn integer_tag_boundaries_roundtrip() {
    let value = Value::Compound(Compound::from([
        (BString::from("a"), Value::Byte(i8::MIN)),
        (BString::from("b"), Value::Byte(i8::MAX)),
        (BString::from("c"), Value::Short(i16::MIN)),
        (BString::from("d"), Value::Short(i16::MAX)),
        (BString::from("e"), Value::Int(i32::MIN)),
        (BString::from("f"), Value::Int(i32::MAX)),
        (BString::from("g"), Value::Long(i64::MIN)),
        (BString::from("h"), Value::Long(i64::MAX)),
    ]));

    for enc in ENCODINGS {
        let bytes = to_vec(&value, enc).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, value);
    }
}

#[test]
fn string_value_roundtrip() {
    let s = "the quick brown fox jumped over the lazy dog";
    let value = root("string", Value::String(s.into()));
    let bytes = to_vec(&value, Encoding::BigEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(get(&back, "string"), &Value::String(s.into()));
}

#[test]
fn strings_are_raw_bytes_with_no_utf8_validation() {
    let raw = BString::from(vec![0xffu8, 0xfe, 0x00, 0x80, b'a']);
    let doc = Value::Compound(Compound::from([(raw.clone(), Value::String(raw.clone()))]));
    let bytes = to_vec(&doc, Encoding::LittleEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
    assert_eq!(back, doc, "non-UTF-8 key/value must round-trip losslessly");
}

#[test]
fn array_tags_value_roundtrip() {
    let bytes_payload: Vec<u8> = (0..8192).map(|i| (i % 256) as u8).collect();
    let ints_payload: Vec<i32> = vec![1_234_567; 256];
    let value = Value::Compound(Compound::from([
        (BString::from("a"), Value::ByteArray(bytes_payload.clone())),
        (BString::from("b"), Value::IntArray(ints_payload.clone())),
    ]));

    for enc in ENCODINGS {
        let encoded = to_vec(&value, enc).unwrap();
        let back: Value = from_reader(&mut encoded.as_slice(), enc).unwrap();
        assert_eq!(get(&back, "a"), &Value::ByteArray(bytes_payload.clone()));
        assert_eq!(get(&back, "b"), &Value::IntArray(ints_payload.clone()));
    }
}

#[test]
fn float_equality_after_decode() {
    for &f in &[0.3_f32, f32::EPSILON, f32::MAX, f32::MIN_POSITIVE] {
        let value = root("f", Value::Float(f));
        let bytes = to_vec(&value, Encoding::LittleEndian).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
        assert_eq!(get(&back, "f"), &Value::Float(f));
    }
}

#[test]
fn double_value_roundtrip() {
    for &d in &[0.3_f64, f64::MAX, f64::MIN_POSITIVE, f64::INFINITY] {
        let value = root("d", Value::Double(d));
        let bytes = to_vec(&value, Encoding::LittleEndian).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
        assert_eq!(get(&back, "d").as_double().unwrap(), d);
    }
    let value = root("d", Value::Double(f64::NAN));
    let bytes = to_vec(&value, Encoding::LittleEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
    assert!(get(&back, "d").as_double().unwrap().is_nan());
}

#[test]
fn list_homogeneous_roundtrip() {
    let list = Value::List(List::String(vec![
        "test0".into(),
        "test1".into(),
        "test2".into(),
    ]));
    let value = root("list", list.clone());
    let bytes = to_vec(&value, Encoding::BigEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(get(&back, "list"), &list);
    assert_eq!(get(&back, "list").as_list().unwrap().len(), 3);
}

#[test]
fn list_heterogeneous_is_rejected_when_the_list_is_built() {
    let res = List::try_from(vec![Value::Byte(1), Value::Int(300)]);
    assert!(
        matches!(&res, Err(e) if matches!(e.kind(), ErrorKind::HeterogeneousList { .. })),
        "expected HeterogeneousList, got {res:?}"
    );
    let mut list = List::Byte(vec![1]);
    let refused = list.push(Value::Int(300)).unwrap_err();
    assert_eq!(
        refused.value,
        Value::Int(300),
        "push must hand back a foreign tag"
    );
    let value = root("list", Value::List(list));
    for enc in ENCODINGS {
        let bytes = to_vec(&value, enc).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, value);
    }
}

#[test]
fn list_of_int_is_distinct_from_int_array() {
    let list = compound([("v", Value::List(List::Int(vec![1, 2])))]);
    let array = compound([("v", Value::IntArray(vec![1, 2]))]);

    let lb = to_vec(&list, Encoding::BigEndian).unwrap();
    let ab = to_vec(&array, Encoding::BigEndian).unwrap();
    assert_ne!(lb, ab, "list-of-int and int-array must not encode alike");
    assert_eq!(lb[3], 9, "expected TAG_List (9) tag byte");
    assert_eq!(ab[3], 11, "expected TAG_IntArray (11) tag byte");

    assert_eq!(
        from_reader::<Value>(&mut lb.as_slice(), Encoding::BigEndian).unwrap(),
        list
    );
    assert_eq!(
        from_reader::<Value>(&mut ab.as_slice(), Encoding::BigEndian).unwrap(),
        array
    );
}

#[test]
fn empty_typed_list_preserves_element_type() {
    let mut buf = be::root_compound();
    be::entry_header(&mut buf, 9, b"list");
    buf.push(1);
    buf.extend_from_slice(&0i32.to_be_bytes());
    be::end(&mut buf);

    let back: Value = from_reader(&mut buf.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(get(&back, "list"), &Value::List(List::Byte(Vec::new())));

    let re = to_vec(&back, Encoding::BigEndian).unwrap();
    assert_eq!(
        re, buf,
        "empty list's element type (TAG_Byte) must survive a round-trip"
    );
}

#[test]
fn an_empty_end_list_is_distinct_from_an_empty_typed_list() {
    let mut buf = be::root_compound();
    be::entry_header(&mut buf, 9, b"list");
    buf.push(0);
    buf.extend_from_slice(&0i32.to_be_bytes());
    be::end(&mut buf);

    let back: Value = from_reader(&mut buf.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(get(&back, "list"), &Value::List(List::End));
    assert_ne!(
        get(&back, "list"),
        &Value::List(List::Byte(Vec::new())),
        "element type 0 and element type 1 are different values"
    );
    assert_eq!(to_vec(&back, Encoding::BigEndian).unwrap(), buf);
}

#[test]
fn compound_numeric_string_keys_roundtrip() {
    let mut map = Compound::new();
    for i in 0..10 {
        map.insert(
            BString::from(i.to_string()),
            Value::String(i.to_string().into()),
        );
    }
    let value = Value::Compound(map);
    let bytes = to_vec(&value, Encoding::BigEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    for i in 0..10 {
        assert_eq!(
            back.as_compound().unwrap().get(i.to_string()).unwrap(),
            &Value::String(i.to_string().into())
        );
    }
}

#[test]
fn compound_all_keys_present_after_roundtrip() {
    let mut map = Compound::new();
    for i in 0..10 {
        map.insert(
            BString::from(format!("hello{i}")),
            Value::String(i.to_string().into()),
        );
    }
    let value = Value::Compound(map);
    let bytes = to_vec(&value, Encoding::BigEndian).unwrap();
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    let c = back.as_compound().unwrap();
    assert_eq!(c.len(), 10);
    for i in 0..10 {
        assert!(c.contains_key(format!("hello{i}")));
    }
}

#[test]
fn compound_later_key_overwrites_in_memory() {
    let mut map = Compound::new();
    map.insert(BString::from("test1"), Value::String("test1".into()));
    map.insert(BString::from("test2"), Value::Int(2));
    map.insert(BString::from("test1"), Value::String("replacement".into()));
    assert_eq!(map.len(), 2);
    assert_eq!(
        map.get("test1").unwrap(),
        &Value::String("replacement".into())
    );
    assert_eq!(map.get("test2").unwrap(), &Value::Int(2));
}

#[test]
fn duplicate_compound_keys_are_errors_or_keep_the_last_value() {
    let mut buf = be::root_compound();
    for (key, v) in [(b"d", 1i32), (b"e", 3), (b"d", 2)] {
        be::entry_header(&mut buf, 3, key);
        buf.extend_from_slice(&v.to_be_bytes());
    }
    be::end(&mut buf);
    let err = from_reader::<Value>(&mut buf.as_slice(), Encoding::BigEndian).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::DuplicateKey { key, .. } if key == "d"));
    let back: Value = nbt::from_reader_with(
        &mut buf.as_slice(),
        Encoding::BigEndian,
        &nbt::DecodeOptions::new().with_allow_duplicate_keys(true),
    )
    .unwrap();
    assert_eq!(get(&back, "d"), &Value::Int(2));
    let keys: Vec<_> = back.as_compound().unwrap().keys().collect();
    assert_eq!(keys, ["d", "e"]);
}

#[test]
fn duplicate_compound_keys_collapse_to_one_entry() {
    let bytes = hex(concat!(
        "0a0000", "03010061", "01000000", "03010061", "02000000", "00"
    ));
    let err = from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::DuplicateKey { key, .. } if key == "a"));
    assert_eq!(err.offset(), Some(12));
    let v: Value = nbt::from_reader_with(
        &mut bytes.as_slice(),
        Encoding::LittleEndian,
        &nbt::DecodeOptions::new().with_allow_duplicate_keys(true),
    )
    .unwrap();
    assert_eq!(v, compound([("a", Value::Int(2))]));
}

#[test]
fn key_order_is_preserved() {
    let bytes = hex(concat!(
        "0a0000", "030100", "7a", "01000000", "030100", "61", "02000000", "030100", "6d",
        "03000000", "00"
    ));
    let v: Value = from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
    let Value::Compound(m) = &v else { panic!() };
    let keys: Vec<String> = m.keys().map(std::string::ToString::to_string).collect();
    assert_eq!(keys, vec!["z", "a", "m"], "on-disk key order must be kept");
    assert_eq!(
        to_vec(&v, Encoding::LittleEndian).unwrap(),
        bytes,
        "must re-encode byte-identically"
    );
}
