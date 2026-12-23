#[cfg(feature = "facet")]
use facet::Facet;
use nbt::{Compound, Encoding, Named, Value, from_reader, to_vec};

const BIG_TEST_NBT: &[u8] = include_bytes!("fixtures/bigtest.nbt");
const HELLO_WORLD_NBT: &[u8] = include_bytes!("fixtures/hello_world.nbt");
const PLAYER_NAN_VALUE_NBT: &[u8] = include_bytes!("fixtures/player_nan_value.nbt");
const SERVERS_DAT: &[u8] = include_bytes!("../examples/servers.dat");

#[test]
fn fixtures_reencode_byte_identically() {
    for (label, fixture) in [
        ("servers.dat", SERVERS_DAT),
        ("player_nan_value.nbt", PLAYER_NAN_VALUE_NBT),
    ] {
        let value: Value =
            from_reader(&mut fixture.to_vec().as_slice(), Encoding::BigEndian).unwrap();
        let encoded = to_vec(&value, Encoding::BigEndian).unwrap();
        assert_eq!(
            encoded.as_slice(),
            fixture,
            "{label} did not re-encode byte-identically"
        );
    }
}

#[test]
fn fixtures_reencode_stably() {
    for fixture in [HELLO_WORLD_NBT, BIG_TEST_NBT, PLAYER_NAN_VALUE_NBT] {
        let v1: Value = from_reader(&mut fixture.to_vec().as_slice(), Encoding::BigEndian).unwrap();
        let e1 = to_vec(&v1, Encoding::BigEndian).unwrap();
        let v2: Value = from_reader(&mut e1.as_slice(), Encoding::BigEndian).unwrap();
        let e2 = to_vec(&v2, Encoding::BigEndian).unwrap();
        assert_eq!(e1, e2, "re-encode was not byte-stable");
    }
}

#[cfg(feature = "facet")]
#[test]
fn read_write_hello_world_byte_identical() {
    #[derive(Facet, Debug, PartialEq)]
    struct HelloWorld {
        name: Value,
    }

    let decoded: Named<HelloWorld> = nbt::facet::from_reader(
        &mut HELLO_WORLD_NBT.to_vec().as_slice(),
        Encoding::BigEndian,
    )
    .unwrap();
    assert_eq!(decoded.name, "hello world");
    let encoded = nbt::facet::to_vec(&decoded, Encoding::BigEndian).unwrap();
    assert_eq!(encoded.as_slice(), HELLO_WORLD_NBT);
}

#[test]
fn hello_world_named_root_is_byte_identical() {
    let decoded: Named<Value> = from_reader(
        &mut HELLO_WORLD_NBT.to_vec().as_slice(),
        Encoding::BigEndian,
    )
    .unwrap();
    assert_eq!(decoded.name, "hello world");
    assert_eq!(
        to_vec(&decoded, Encoding::BigEndian).unwrap().as_slice(),
        HELLO_WORLD_NBT,
        "Named<Value> must reproduce the root name byte-for-byte"
    );
}

fn small_document() -> Value {
    let mut root = Compound::new();
    root.insert("n", Value::Int(-2));
    root.insert("s", Value::String("hi".into()));
    root.insert("t", Value::Short(258));
    root.insert("l", Value::Long(-1));
    Value::Compound(root)
}

#[test]
fn a_small_document_has_the_expected_bytes_in_every_encoding() {
    let big_endian: &[u8] = &[
        0x0a, 0x00, 0x00, 0x03, 0x00, 0x01, b'n', 0xff, 0xff, 0xff, 0xfe, 0x08, 0x00, 0x01, b's',
        0x00, 0x02, b'h', b'i', 0x02, 0x00, 0x01, b't', 0x01, 0x02, 0x04, 0x00, 0x01, b'l', 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00,
    ];
    let little_endian: &[u8] = &[
        0x0a, 0x00, 0x00, 0x03, 0x01, 0x00, b'n', 0xfe, 0xff, 0xff, 0xff, 0x08, 0x01, 0x00, b's',
        0x02, 0x00, b'h', b'i', 0x02, 0x01, 0x00, b't', 0x02, 0x01, 0x04, 0x01, 0x00, b'l', 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00,
    ];
    let network: &[u8] = &[
        0x0a, 0x00, 0x03, 0x01, b'n', 0x03, 0x08, 0x01, b's', 0x02, b'h', b'i', 0x02, 0x01, b't',
        0x02, 0x01, 0x04, 0x01, b'l', 0x01, 0x00,
    ];

    let document = small_document();
    for (encoding, expected) in [
        (Encoding::BigEndian, big_endian),
        (Encoding::LittleEndian, little_endian),
        (Encoding::NetworkLittleEndian, network),
    ] {
        assert_eq!(
            to_vec(&document, encoding).unwrap(),
            expected,
            "{encoding:?}"
        );
        let decoded: Value = from_reader(&mut &*expected, encoding).unwrap();
        assert_eq!(decoded, document, "{encoding:?}");
    }
}
