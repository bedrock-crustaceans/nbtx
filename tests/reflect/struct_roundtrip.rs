use crate::support::hex;
use bstr::BString;
use facet::Facet;
use nbt::{Compound, ErrorKind};
use nbt::{Encoding, Value, from_reader, to_vec};

const BIG_TEST_NBT: &[u8] = include_bytes!("../fixtures/bigtest.nbt");
const PLAYER_NAN_VALUE_NBT: &[u8] = include_bytes!("../fixtures/player_nan_value.nbt");
const SERVERS_DAT: &[u8] = include_bytes!("../../examples/servers.dat");

const ENCODINGS: [Encoding; 3] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
];

#[test]
fn read_write_option() {
    #[derive(Facet, Debug, PartialEq)]
    struct Optional {
        optional: Option<i32>,
        required: String,
    }

    for enc in ENCODINGS {
        let none = Optional {
            optional: None,
            required: "This is None".to_owned(),
        };
        let bytes = nbt::facet::to_vec(&none, enc).unwrap();
        let back: Optional = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, none);

        let some = Optional {
            optional: Some(42),
            required: "This is Some".to_owned(),
        };
        let bytes = nbt::facet::to_vec(&some, enc).unwrap();
        let back: Optional = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, some);
    }
}

#[test]
fn derive_tag_convention() {
    #[derive(Facet, Debug, PartialEq)]
    struct Inner {
        n: i32,
    }

    #[derive(Facet, Debug, PartialEq)]
    struct AllKinds {
        flag: bool,
        b: i8,
        s: i16,
        i: i32,
        l: i64,
        f: f32,
        d: f64,
        text: String,
        bytes: Vec<u8>,
        ints: Vec<i32>,
        longs: Vec<i64>,
        int_array: nbt::IntArray,
        long_array: nbt::LongArray,
        list: Vec<String>,
        nested: Inner,
        dynamic: Value,
    }

    let data = AllKinds {
        flag: true,
        b: -1,
        s: 2,
        i: 3,
        l: 4,
        f: 1.5,
        d: 2.5,
        text: "hello".to_owned(),
        bytes: vec![0, 0x7f, 0x80, 0xff],
        ints: vec![1, -2, 3],
        longs: vec![10, 20],
        int_array: nbt::IntArray(vec![4, -5]),
        long_array: nbt::LongArray(vec![30]),
        list: vec!["a".to_owned(), "bb".to_owned()],
        nested: Inner { n: 99 },
        dynamic: Value::Compound(Compound::from([("x", Value::Byte(7))])),
    };

    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&data, enc).unwrap();
        let back: AllKinds = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, data);

        let value: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        let c = value.as_compound().unwrap();
        assert!(c[&BString::from("flag")].is_byte());
        assert!(c[&BString::from("bytes")].is_byte_array());
        assert_eq!(c["ints"], Value::List(nbt::List::Int(vec![1, -2, 3])));
        assert_eq!(c["longs"], Value::List(nbt::List::Long(vec![10, 20])));
        assert_eq!(c["int_array"], Value::IntArray(vec![4, -5]));
        assert_eq!(c["long_array"], Value::LongArray(vec![30]));
        assert!(c[&BString::from("list")].is_list());
        assert!(c[&BString::from("nested")].is_compound());
        assert!(c[&BString::from("dynamic")].is_compound());
    }
}

#[test]
fn bstring_field_roundtrips_as_string() {
    #[derive(Facet, Debug, PartialEq)]
    struct Holder {
        text: BString,
    }

    let raw = BString::from(vec![0x68, 0xff, 0xfe, 0x00, 0x69]);
    assert!(std::str::from_utf8(raw.as_ref()).is_err());
    let holder = Holder { text: raw.clone() };

    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&holder, enc).unwrap();
        let back: Holder = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, holder);

        let value: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        let field = &value.as_compound().unwrap()[&BString::from("text")];
        assert!(field.is_string(), "BString field must be a String tag");
        assert_eq!(field.as_bstr().unwrap(), &raw);
    }
}

#[test]
fn read_write_bigtest_struct() {
    #[derive(Facet, Debug, PartialEq)]
    struct Food {
        name: String,
        value: f32,
    }

    #[derive(Facet, Debug, PartialEq)]
    struct Nested {
        egg: Food,
        ham: Food,
    }

    #[derive(Facet, Debug, PartialEq)]
    struct ListCompound {
        #[facet(rename = "created-on")]
        created_on: i64,
        name: String,
    }

    #[derive(Facet, Debug, PartialEq)]
    struct AllTypes {
        #[facet(rename = "nested compound test")]
        nested: Nested,
        #[facet(rename = "intTest")]
        int_test: i32,
        #[facet(rename = "byteTest")]
        byte_test: i8,
        #[facet(rename = "stringTest")]
        string_test: String,
        #[facet(rename = "listTest (long)")]
        long_list_test: [i64; 5],
        #[facet(rename = "doubleTest")]
        double_test: f64,
        #[facet(rename = "floatTest")]
        float_test: f32,
        #[facet(rename = "longTest")]
        long_test: i64,
        #[facet(rename = "listTest (compound)")]
        compound_list_test: [ListCompound; 2],
        #[facet(
            rename = "byteArrayTest (the first 1000 values of (n*n*255+n*7)%100, starting with n=0 (0, 62, 34, 16, 8, ...))"
        )]
        byte_array_test: Vec<u8>,
        #[facet(rename = "shortTest")]
        short_test: i16,
    }

    let decoded: AllTypes =
        nbt::facet::from_reader(&mut BIG_TEST_NBT.to_vec().as_slice(), Encoding::BigEndian)
            .unwrap();

    let encoded = nbt::facet::to_vec(&decoded, Encoding::BigEndian).unwrap();
    let decoded2: AllTypes =
        nbt::facet::from_reader(&mut encoded.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(decoded, decoded2);

    let value: Value =
        from_reader(&mut BIG_TEST_NBT.to_vec().as_slice(), Encoding::BigEndian).unwrap();
    let net = to_vec(&value, Encoding::NetworkLittleEndian).unwrap();
    let value2: Value = from_reader(&mut net.as_slice(), Encoding::NetworkLittleEndian).unwrap();
    assert_eq!(value, value2);
}

#[test]
fn read_write_player() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(rename_all = "PascalCase")]
    struct Player {
        pos: [f64; 3],
        motion: [f64; 3],
        on_ground: bool,
        death_time: i16,
        air: i16,
        health: i16,
        fall_distance: f32,
        attack_time: i16,
        hurt_time: i16,
        fire: i16,
        rotation: [f32; 2],
    }

    let decoded: Player = nbt::facet::from_reader(
        &mut PLAYER_NAN_VALUE_NBT.to_vec().as_slice(),
        Encoding::BigEndian,
    )
    .unwrap();
    let encoded = nbt::facet::to_vec(&decoded, Encoding::BigEndian).unwrap();
    let decoded2: Player =
        nbt::facet::from_reader(&mut encoded.as_slice(), Encoding::BigEndian).unwrap();
    let encoded2 = nbt::facet::to_vec(&decoded2, Encoding::BigEndian).unwrap();
    assert_eq!(encoded, encoded2);
}

#[test]
fn servers_dat_struct_decode() {
    #[derive(Facet, Debug, Clone)]
    struct ServerDat {
        servers: Vec<ServerDatItem>,
    }

    #[derive(Facet, Debug, Clone)]
    #[facet(rename_all = "camelCase")]
    struct ServerDatItem {
        icon: Option<String>,
        ip: String,
        name: String,
        accept_textures: Option<bool>,
    }

    let server_dat: ServerDat =
        nbt::facet::from_reader(&mut SERVERS_DAT.to_vec().as_slice(), Encoding::BigEndian).unwrap();
    assert!(!server_dat.servers.is_empty());
}

#[test]
fn unit_enum_field_roundtrips() {
    #[derive(Facet, Debug, Clone, PartialEq)]
    #[facet(nbt::variant_as(str))]
    #[repr(u8)]
    enum Mode {
        Survival,
        Creative,
        Adventure,
    }

    #[derive(Facet, Debug, Clone, PartialEq)]
    struct Settings {
        mode: Mode,
    }

    let value = Settings {
        mode: Mode::Creative,
    };

    for enc in ENCODINGS {
        let bytes = nbt::facet::to_vec(&value, enc).unwrap();
        let back: Settings = nbt::facet::from_reader(&mut bytes.as_slice(), enc).unwrap();
        assert_eq!(back, value);

        let dynamic: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
        let mode = dynamic.as_compound().unwrap().get("mode").unwrap();
        assert_eq!(mode.as_bstr().unwrap(), "Creative");
    }
}

#[test]
fn bool_is_true_for_any_non_zero_byte() {
    #[derive(Facet, Debug)]
    struct S {
        a: bool,
    }
    for (byte, expected) in [("00", false), ("01", true), ("02", true), ("ff", true)] {
        let bytes = hex(&format!("0a0000010100 61{byte}00").replace(' ', ""));
        let s: S = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
        assert_eq!(s.a, expected, "byte {byte}");
    }
}

#[test]
fn unknown_compound_key_is_rejected_with_deny_unknown_fields() {
    #[derive(Facet, Debug)]
    #[facet(deny_unknown_fields)]
    struct S {
        a: i32,
    }
    let bytes = hex(concat!(
        "0a0000", "03010061", "01000000", "03010062", "02000000", "00"
    ));
    let err = nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::LittleEndian)
        .expect_err("the unmatched key 'b' must be rejected");
    match err.kind() {
        ErrorKind::UnknownField {
            field, container, ..
        } => {
            assert_eq!(field, "b");
            assert_eq!(*container, Some("S"));
        }
        other => panic!("expected UnknownField, got {other:?}"),
    }
}

#[test]
fn unknown_compound_key_is_skipped_by_default() {
    #[derive(Facet, Debug)]
    struct S {
        a: i32,
    }
    let bytes = hex(concat!(
        "0a0000", "03010061", "01000000", "03010062", "02000000", "00"
    ));
    let s: S = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::LittleEndian)
        .expect("the unmatched key 'b' must be skipped");
    assert_eq!(s.a, 1);
}

#[test]
fn unknown_keys_skip_nested_payloads() {
    #[derive(Facet, Debug)]
    struct S {
        #[facet(rename = "a")]
        a: i32,
    }
    let bytes = hex(concat!(
        "0a0000", "0a", "010075", "09", "01006c", "0a", "02000000", "03", "01007a", "07000000",
        "00", "03", "01007a", "08000000", "00", "00", "03", "010061", "01000000", "00"
    ));
    let s: S = nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
    assert_eq!(s.a, 1, "the key after the skipped one must still decode");
}

#[test]
fn a_duplicate_key_is_an_error_for_structs_and_maps() {
    use std::collections::HashMap;

    #[derive(Facet, Debug)]
    struct S {
        d: i32,
    }

    let bytes = hex(concat!(
        "0a0000", "03", "0001", "64", "00000001", "03", "0001", "64", "00000002", "00"
    ));

    let err = nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::BigEndian).unwrap_err();
    assert!(matches!(err.kind(), nbt::ErrorKind::DuplicateKey { key, .. } if key == "d"));
    assert_eq!(err.offset(), Some(12));

    let err =
        nbt::facet::from_reader::<HashMap<String, i32>>(&mut bytes.as_slice(), Encoding::BigEndian)
            .unwrap_err();
    assert!(matches!(err.kind(), nbt::ErrorKind::DuplicateKey { key, .. } if key == "d"));
    assert_eq!(err.offset(), Some(12));

    let options = nbt::DecodeOptions::new().with_allow_duplicate_keys(true);
    let m: HashMap<String, i32> =
        nbt::facet::from_reader_with(&mut bytes.as_slice(), Encoding::BigEndian, &options).unwrap();
    assert_eq!(m.get("d"), Some(&2), "the last duplicate wins when allowed");
}
