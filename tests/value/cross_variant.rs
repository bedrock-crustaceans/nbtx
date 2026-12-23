use crate::support::hex;
use bstr::BString;
use nbt::{Compound, Encoding, List, Named, Value, from_reader, to_vec};

const BIG_TEST_NBT: &[u8] = include_bytes!("../fixtures/bigtest.nbt");
const HELLO_WORLD_NBT: &[u8] = include_bytes!("../fixtures/hello_world.nbt");
const PLAYER_NAN_VALUE_NBT: &[u8] = include_bytes!("../fixtures/player_nan_value.nbt");
const SERVERS_DAT: &[u8] = include_bytes!("../../examples/servers.dat");

fn map(entries: &[(&str, Value)]) -> Compound {
    entries
        .iter()
        .map(|(k, v)| (BString::from(*k), v.clone()))
        .collect()
}

fn comp(entries: &[(&str, Value)]) -> Value {
    Value::Compound(map(entries))
}

fn representative_documents() -> Vec<(&'static str, Value)> {
    vec![
        ("scalar root", Value::Int(i32::MIN)),
        ("string root", Value::String(BString::from("hello"))),
        ("empty compound", comp(&[])),
        (
            "every tag",
            comp(&[
                ("byte", Value::Byte(-128)),
                ("short", Value::Short(-32768)),
                ("int", Value::Int(i32::MAX)),
                ("long", Value::Long(i64::MIN)),
                ("float", Value::Float(-0.0)),
                ("double", Value::Double(f64::MIN_POSITIVE)),
                ("bytes", Value::ByteArray(vec![0, 0x7f, 0x80, 0xff])),
                (
                    "string",
                    Value::String(BString::from(vec![0xffu8, 0x00, b'a'])),
                ),
                ("list", Value::List(List::Short(vec![1, -1]))),
                ("ints", Value::IntArray(vec![i32::MIN, 0, i32::MAX])),
                ("longs", Value::LongArray(vec![i64::MIN, 0, i64::MAX])),
            ]),
        ),
        (
            "empty containers",
            comp(&[
                ("ba", Value::ByteArray(vec![])),
                ("ia", Value::IntArray(vec![])),
                ("la", Value::LongArray(vec![])),
                ("li", Value::List(List::End)),
                ("co", comp(&[])),
            ]),
        ),
        (
            "nested",
            comp(&[(
                "a",
                Value::List(List::Compound(vec![map(&[(
                    "b",
                    Value::List(List::Long(vec![7])),
                )])])),
            )]),
        ),
    ]
}

#[test]
fn every_variant_decodes_a_document_to_the_same_value() {
    for (label, doc) in representative_documents() {
        let be: Value = from_reader(
            &mut to_vec(&doc, Encoding::BigEndian).unwrap().as_slice(),
            Encoding::BigEndian,
        )
        .unwrap();
        let le: Value = from_reader(
            &mut to_vec(&doc, Encoding::LittleEndian).unwrap().as_slice(),
            Encoding::LittleEndian,
        )
        .unwrap();
        let var: Value = from_reader(
            &mut to_vec(&doc, Encoding::NetworkLittleEndian)
                .unwrap()
                .as_slice(),
            Encoding::NetworkLittleEndian,
        )
        .unwrap();
        assert_eq!(be, doc, "{label}: big-endian");
        assert_eq!(le, doc, "{label}: little-endian");
        assert_eq!(var, doc, "{label}: varint");
        assert_eq!(be, le, "{label}: BE and LE disagree");
        assert_eq!(le, var, "{label}: LE and varint disagree");
    }
}

#[test]
fn the_variants_produce_different_bytes_for_the_same_document() {
    let doc = comp(&[("n", Value::Int(300)), ("s", Value::Short(300))]);
    let be = to_vec(&doc, Encoding::BigEndian).unwrap();
    let le = to_vec(&doc, Encoding::LittleEndian).unwrap();
    let var = to_vec(&doc, Encoding::NetworkLittleEndian).unwrap();
    assert_ne!(be, le, "BE and LE must differ in byte order");
    assert_ne!(
        le, var,
        "LE and varint must differ in their length prefixes"
    );
    assert_ne!(be, var);
    assert!(
        var.len() < le.len(),
        "varint {} vs le {}",
        var.len(),
        le.len()
    );
}

#[test]
fn hand_written_bytes_for_each_variant_decode_alike() {
    let expected = comp(&[
        ("a", Value::Int(300)),
        ("b", Value::Short(-2)),
        ("c", Value::String(BString::from("hi"))),
    ]);

    let be = hex(concat!(
        "0a 0000",
        "03 0001 61 0000012c",
        "02 0001 62 fffe",
        "08 0001 63 0002 6869",
        "00"
    ));
    let le = hex(concat!(
        "0a 0000",
        "03 0100 61 2c010000",
        "02 0100 62 feff",
        "08 0100 63 0200 6869",
        "00"
    ));
    let var = hex(concat!(
        "0a 00",
        "03 01 61 d804",
        "02 01 62 feff",
        "08 01 63 02 6869",
        "00"
    ));

    assert_eq!(
        from_reader::<Value>(&mut be.as_slice(), Encoding::BigEndian).unwrap(),
        expected
    );
    assert_eq!(
        from_reader::<Value>(&mut le.as_slice(), Encoding::LittleEndian).unwrap(),
        expected
    );
    assert_eq!(
        from_reader::<Value>(&mut var.as_slice(), Encoding::NetworkLittleEndian).unwrap(),
        expected
    );

    assert_eq!(to_vec(&expected, Encoding::BigEndian).unwrap(), be);
    assert_eq!(to_vec(&expected, Encoding::LittleEndian).unwrap(), le);
    assert_eq!(
        to_vec(&expected, Encoding::NetworkLittleEndian).unwrap(),
        var
    );
}

#[test]
fn a_document_survives_a_full_transcoding_cycle() {
    for (label, doc) in representative_documents() {
        let be = to_vec(&doc, Encoding::BigEndian).unwrap();

        let v1: Value = from_reader(&mut be.as_slice(), Encoding::BigEndian).unwrap();
        let le = to_vec(&v1, Encoding::LittleEndian).unwrap();
        let v2: Value = from_reader(&mut le.as_slice(), Encoding::LittleEndian).unwrap();
        let var = to_vec(&v2, Encoding::NetworkLittleEndian).unwrap();
        let v3: Value = from_reader(&mut var.as_slice(), Encoding::NetworkLittleEndian).unwrap();

        assert_eq!(
            to_vec(&v3, Encoding::BigEndian).unwrap(),
            be,
            "{label}: BE -> LE -> varint -> BE"
        );
    }
}

#[test]
fn fixtures_survive_a_full_transcoding_cycle() {
    for (label, fixture) in [
        ("bigtest", BIG_TEST_NBT),
        ("hello_world", HELLO_WORLD_NBT),
        ("player_nan_value", PLAYER_NAN_VALUE_NBT),
        ("servers.dat", SERVERS_DAT),
    ] {
        let v: Value = from_reader(&mut fixture.to_vec().as_slice(), Encoding::BigEndian).unwrap();
        let be = to_vec(&v, Encoding::BigEndian).unwrap();

        let le = to_vec(&v, Encoding::LittleEndian).unwrap();
        let via_le: Value = from_reader(&mut le.as_slice(), Encoding::LittleEndian).unwrap();
        let var = to_vec(&via_le, Encoding::NetworkLittleEndian).unwrap();
        let via_var: Value =
            from_reader(&mut var.as_slice(), Encoding::NetworkLittleEndian).unwrap();

        assert_eq!(
            to_vec(&via_var, Encoding::BigEndian).unwrap(),
            be,
            "{label}: transcoding through LE and varint changed the document"
        );
    }
}

#[test]
fn a_nan_in_a_fixture_keeps_its_bits_across_variants() {
    fn nan_bits(v: &Value) -> Vec<u64> {
        match v {
            Value::Double(d) if d.is_nan() => vec![d.to_bits()],
            Value::Float(f) if f.is_nan() => vec![u64::from(f.to_bits())],
            Value::List(List::Float(items)) => items
                .iter()
                .filter(|f| f.is_nan())
                .map(|f| u64::from(f.to_bits()))
                .collect(),
            Value::List(List::Double(items)) => items
                .iter()
                .filter(|d| d.is_nan())
                .map(|d| d.to_bits())
                .collect(),
            Value::List(List::List(items)) => items
                .iter()
                .flat_map(|l| nan_bits(&Value::List(l.clone())))
                .collect(),
            Value::List(List::Compound(items)) => items
                .iter()
                .flat_map(|m| nan_bits(&Value::Compound(m.clone())))
                .collect(),
            Value::List(_) => Vec::new(),
            Value::Compound(entries) => entries.values().flat_map(nan_bits).collect(),
            _ => Vec::new(),
        }
    }

    let original: Value = from_reader(
        &mut PLAYER_NAN_VALUE_NBT.to_vec().as_slice(),
        Encoding::BigEndian,
    )
    .unwrap();
    let expected = nan_bits(&original);
    assert!(
        !expected.is_empty(),
        "the fixture must actually contain a NaN"
    );

    for (label, bytes) in [
        ("LE", to_vec(&original, Encoding::LittleEndian).unwrap()),
        (
            "varint",
            to_vec(&original, Encoding::NetworkLittleEndian).unwrap(),
        ),
    ] {
        let back: Value = if label == "LE" {
            from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap()
        } else {
            from_reader(&mut bytes.as_slice(), Encoding::NetworkLittleEndian).unwrap()
        };
        assert_eq!(nan_bits(&back), expected, "{label}: NaN bits changed");
    }
}

#[test]
fn a_named_root_transcodes_across_variants() {
    let doc = Named::new(
        "a rather long root name",
        comp(&[("x", Value::Int(1_000_000))]),
    );
    let be = to_vec(&doc, Encoding::BigEndian).unwrap();
    let le = to_vec(&doc, Encoding::LittleEndian).unwrap();
    let var = to_vec(&doc, Encoding::NetworkLittleEndian).unwrap();

    let a: Named<Value> = from_reader(&mut be.as_slice(), Encoding::BigEndian).unwrap();
    let b: Named<Value> = from_reader(&mut le.as_slice(), Encoding::LittleEndian).unwrap();
    let c: Named<Value> = from_reader(&mut var.as_slice(), Encoding::NetworkLittleEndian).unwrap();
    assert_eq!(a, b);
    assert_eq!(b, c);
    assert_eq!(a.name, "a rather long root name");
    assert_eq!(&be[3..26], b"a rather long root name");
    assert_eq!(&le[3..26], b"a rather long root name");
    assert_eq!(&var[2..25], b"a rather long root name");
}

#[cfg(feature = "facet")]
#[test]
fn the_value_and_struct_paths_agree_in_every_variant() {
    #[derive(facet::Facet, Debug, PartialEq)]
    struct S {
        a: i32,
        b: String,
        c: Vec<i64>,
        d: nbt::LongArray,
    }
    let s = S {
        a: -7,
        b: "text".to_owned(),
        c: vec![1, -2],
        d: nbt::LongArray(vec![3]),
    };
    let as_value = comp(&[
        ("a", Value::Int(-7)),
        ("b", Value::String(BString::from("text"))),
        ("c", Value::List(nbt::List::Long(vec![1, -2]))),
        ("d", Value::LongArray(vec![3])),
    ]);

    for encoding in [
        Encoding::BigEndian,
        Encoding::LittleEndian,
        Encoding::NetworkLittleEndian,
    ] {
        assert_eq!(
            nbt::facet::to_vec(&s, encoding).unwrap(),
            to_vec(&as_value, encoding).unwrap(),
            "{encoding:?}: struct and Value must encode identically"
        );
        let bytes = nbt::facet::to_vec(&s, encoding).unwrap();
        assert_eq!(
            from_reader::<Value>(&mut bytes.as_slice(), encoding).unwrap(),
            as_value
        );
        assert_eq!(
            nbt::facet::from_reader::<S>(&mut bytes.as_slice(), encoding).unwrap(),
            s
        );
    }
}

#[cfg(feature = "snbt")]
#[test]
fn the_textual_codec_agrees_with_all_three_binary_variants() {
    for (label, doc) in representative_documents() {
        let via_be: Value = from_reader(
            &mut to_vec(&doc, Encoding::BigEndian).unwrap().as_slice(),
            Encoding::BigEndian,
        )
        .unwrap();
        if label == "every tag" {
            let err = nbt::snbt::to_string(&doc).unwrap_err();
            assert!(
                matches!(err.kind(), nbt::ErrorKind::NotSnbt { .. }),
                "{err}"
            );
            assert_eq!(via_be, doc);
            continue;
        }
        let snbt = match nbt::snbt::to_string(&doc) {
            Ok(s) => s,
            Err(e) => panic!("{label}: {e}"),
        };
        let via_text: Value = nbt::snbt::from_str(&snbt).unwrap();
        assert_eq!(via_text, via_be, "{label}: SNBT and big-endian disagree");
    }
}

#[cfg(feature = "snbt")]
#[test]
fn bigtest_agrees_across_all_four_representations() {
    let original: Value =
        from_reader(&mut BIG_TEST_NBT.to_vec().as_slice(), Encoding::BigEndian).unwrap();
    let via_le: Value = from_reader(
        &mut to_vec(&original, Encoding::LittleEndian)
            .unwrap()
            .as_slice(),
        Encoding::LittleEndian,
    )
    .unwrap();
    let via_var: Value = from_reader(
        &mut to_vec(&original, Encoding::NetworkLittleEndian)
            .unwrap()
            .as_slice(),
        Encoding::NetworkLittleEndian,
    )
    .unwrap();
    let via_snbt: Value = nbt::snbt::from_str(&nbt::snbt::to_string(&original).unwrap()).unwrap();

    assert_eq!(via_le, original);
    assert_eq!(via_var, original);
    assert_eq!(via_snbt, original);
}
