use crate::support::hex;
use bstr::BString;
use nbt::List;
use nbt::{Compound, Encoding, ErrorKind, Value, from_reader, to_vec};

const MAX_STRING_LEN: usize = u16::MAX as usize;
const MAX_BEDROCK_STRING_LEN: usize = i16::MAX as usize;

const ENCODINGS: [Encoding; 3] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
];

fn root(key: &str, v: Value) -> Value {
    Value::Compound(Compound::from([(BString::from(key), v)]))
}

fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.as_compound().unwrap().get(key).unwrap()
}

fn varint_payload_len(v: &Value) -> usize {
    to_vec(v, Encoding::NetworkLittleEndian).unwrap().len() - 2
}

#[test]
fn byte_tag_covers_every_i8_value() {
    for n in i8::MIN..=i8::MAX {
        let doc = root("b", Value::Byte(n));
        for enc in ENCODINGS {
            let bytes = to_vec(&doc, enc).unwrap();
            let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
            assert_eq!(get(&back, "b"), &Value::Byte(n), "byte {n}");
        }
        assert_eq!(
            *to_vec(&Value::Byte(n), Encoding::BigEndian)
                .unwrap()
                .last()
                .unwrap(),
            n.cast_unsigned()
        );
    }
}

#[test]
fn short_boundaries_are_byte_exact_in_every_variant() {
    for (n, be, le) in [
        (0i16, "02 00 00 00 00", "02 00 00 00 00"),
        (-1, "02 00 00 ff ff", "02 00 00 ff ff"),
        (i16::MIN, "02 00 00 80 00", "02 00 00 00 80"),
        (i16::MAX, "02 00 00 7f ff", "02 00 00 ff 7f"),
    ] {
        let v = Value::Short(n);
        assert_eq!(
            to_vec(&v, Encoding::BigEndian).unwrap(),
            hex(be),
            "BE short {n}"
        );
        assert_eq!(
            to_vec(&v, Encoding::LittleEndian).unwrap(),
            hex(le),
            "LE short {n}"
        );
        assert_eq!(
            to_vec(&v, Encoding::NetworkLittleEndian).unwrap()[2..],
            hex(le)[3..],
            "varint short {n} must reuse the little-endian payload"
        );
    }
}

#[test]
fn zero_and_minus_one_zigzag_in_the_expected_direction() {
    assert_eq!(
        to_vec(&Value::Int(0), Encoding::NetworkLittleEndian).unwrap(),
        hex("03 00 00")
    );
    assert_eq!(
        to_vec(&Value::Int(-1), Encoding::NetworkLittleEndian).unwrap(),
        hex("03 00 01")
    );
    assert_eq!(
        to_vec(&Value::Int(1), Encoding::NetworkLittleEndian).unwrap(),
        hex("03 00 02")
    );
    assert_eq!(
        to_vec(&Value::Long(0), Encoding::NetworkLittleEndian).unwrap(),
        hex("04 00 00")
    );
    assert_eq!(
        to_vec(&Value::Long(-1), Encoding::NetworkLittleEndian).unwrap(),
        hex("04 00 01")
    );
    assert_eq!(
        to_vec(&Value::Long(1), Encoding::NetworkLittleEndian).unwrap(),
        hex("04 00 02")
    );
    assert_eq!(
        to_vec(&Value::Int(-1), Encoding::BigEndian).unwrap(),
        hex("03 00 00 ffffffff")
    );
    assert_eq!(
        to_vec(&Value::Int(0), Encoding::BigEndian).unwrap(),
        hex("03 00 00 00000000")
    );
}

#[test]
fn int_varints_change_width_at_each_seven_bit_boundary() {
    for (n, want) in [
        (0i32, 1usize),
        (63, 1),
        (64, 2),
        (-64, 1),
        (-65, 2),
        (8191, 2),
        (8192, 3),
        (1_048_575, 3),
        (1_048_576, 4),
        (134_217_727, 4),
        (134_217_728, 5),
        (i32::MAX, 5),
        (i32::MIN, 5),
    ] {
        assert_eq!(
            varint_payload_len(&Value::Int(n)),
            want,
            "Int({n}) must occupy {want} varint bytes"
        );
    }
}

#[test]
fn long_varints_change_width_at_each_seven_bit_boundary() {
    for (n, want) in [
        (0i64, 1usize),
        (63, 1),
        (64, 2),
        (1_048_575, 3),
        (1_048_576, 4),
        (i64::from(i32::MAX), 5),
        (34_359_738_367, 6),
        (34_359_738_368, 6),
        (i64::MAX, 10),
        (i64::MIN, 10),
    ] {
        assert_eq!(
            varint_payload_len(&Value::Long(n)),
            want,
            "Long({n}) must occupy {want} varint bytes"
        );
    }
}

#[test]
fn string_length_prefixes_change_width_at_unsigned_boundaries() {
    for (len, want_prefix) in [
        (0usize, 1usize),
        (127, 1),
        (128, 2),
        (16_383, 2),
        (16_384, 3),
    ] {
        let v = Value::String(BString::from(vec![b'x'; len]));
        assert_eq!(
            varint_payload_len(&v) - len,
            want_prefix,
            "a {len}-byte string must carry a {want_prefix}-byte length prefix"
        );
    }
}

#[test]
fn array_length_prefixes_change_width_at_signed_boundaries() {
    for (len, want_prefix) in [(0usize, 1usize), (63, 1), (64, 2), (8_191, 2), (8_192, 3)] {
        let v = Value::ByteArray(vec![0u8; len]);
        assert_eq!(
            varint_payload_len(&v) - len,
            want_prefix,
            "a {len}-element ByteArray must carry a {want_prefix}-byte length prefix"
        );
    }
}

#[test]
fn float_special_values_roundtrip_bit_exactly() {
    let cases: [(&str, f32); 12] = [
        ("zero", 0.0),
        ("negative zero", -0.0),
        ("one", 1.0),
        ("negative one", -1.0),
        ("epsilon", f32::EPSILON),
        ("min positive normal", f32::MIN_POSITIVE),
        ("smallest subnormal", f32::from_bits(1)),
        ("largest subnormal", f32::from_bits(0x007f_ffff)),
        ("max", f32::MAX),
        ("min", f32::MIN),
        ("infinity", f32::INFINITY),
        ("negative infinity", f32::NEG_INFINITY),
    ];
    for (label, f) in cases {
        let doc = root("f", Value::Float(f));
        for enc in ENCODINGS {
            let bytes = to_vec(&doc, enc).unwrap();
            let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
            assert_eq!(
                get(&back, "f").as_float().unwrap().to_bits(),
                f.to_bits(),
                "{label} ({enc:?}): bit pattern changed"
            );
        }
    }
}

#[test]
fn double_special_values_roundtrip_bit_exactly() {
    let cases: [(&str, f64); 12] = [
        ("zero", 0.0),
        ("negative zero", -0.0),
        ("one", 1.0),
        ("negative one", -1.0),
        ("epsilon", f64::EPSILON),
        ("min positive normal", f64::MIN_POSITIVE),
        ("smallest subnormal", f64::from_bits(1)),
        ("largest subnormal", f64::from_bits(0x000f_ffff_ffff_ffff)),
        ("max", f64::MAX),
        ("min", f64::MIN),
        ("infinity", f64::INFINITY),
        ("negative infinity", f64::NEG_INFINITY),
    ];
    for (label, d) in cases {
        let doc = root("d", Value::Double(d));
        for enc in ENCODINGS {
            let bytes = to_vec(&doc, enc).unwrap();
            let back: Value = from_reader(&mut bytes.as_slice(), enc).unwrap();
            assert_eq!(
                get(&back, "d").as_double().unwrap().to_bits(),
                d.to_bits(),
                "{label} ({enc:?}): bit pattern changed"
            );
        }
    }
}

#[test]
fn negative_zero_is_wire_distinct_from_positive_zero() {
    let pos = to_vec(&Value::Float(0.0), Encoding::BigEndian).unwrap();
    let neg = to_vec(&Value::Float(-0.0), Encoding::BigEndian).unwrap();
    assert_ne!(pos, neg, "-0.0 and 0.0 must not encode identically");
    assert_eq!(neg[3] ^ pos[3], 0x80, "only the sign bit may differ");

    let pos = to_vec(&Value::Double(0.0), Encoding::LittleEndian).unwrap();
    let neg = to_vec(&Value::Double(-0.0), Encoding::LittleEndian).unwrap();
    assert_eq!(neg.last().unwrap() ^ pos.last().unwrap(), 0x80);
}

#[test]
fn nan_payload_bits_survive_the_binary_roundtrip() {
    for bits in [
        0x7fc0_0000u32,
        0xffc0_0000,
        0x7f80_0001,
        0x7fc0_1234,
        0x7fff_ffff,
    ] {
        let f = f32::from_bits(bits);
        assert!(f.is_nan());
        let doc = root("f", Value::Float(f));
        for enc in ENCODINGS {
            let encoded = to_vec(&doc, enc).unwrap();
            let back: Value = from_reader(&mut encoded.as_slice(), enc).unwrap();
            assert_eq!(
                get(&back, "f").as_float().unwrap().to_bits(),
                bits,
                "f32 NaN payload {bits:#010x} was canonicalised"
            );
        }
    }

    for bits in [
        0x7ff8_0000_0000_0000u64,
        0xfff8_0000_0000_0000,
        0x7ff0_dead_beef_0001,
    ] {
        let d = f64::from_bits(bits);
        assert!(d.is_nan());
        let doc = root("d", Value::Double(d));
        let enc = to_vec(&doc, Encoding::BigEndian).unwrap();
        let back: Value = from_reader(&mut enc.as_slice(), Encoding::BigEndian).unwrap();
        assert_eq!(
            get(&back, "d").as_double().unwrap().to_bits(),
            bits,
            "f64 NaN payload {bits:#018x} was canonicalised"
        );
    }
}

#[test]
fn floats_are_never_varint_encoded() {
    for v in [
        Value::Float(f32::MAX),
        Value::Float(-0.0),
        Value::Double(f64::MIN),
        Value::Double(f64::EPSILON),
    ] {
        let le = to_vec(&v, Encoding::LittleEndian).unwrap();
        let var = to_vec(&v, Encoding::NetworkLittleEndian).unwrap();
        assert_eq!(
            &var[2..],
            &le[3..],
            "{v:?}: varint payload must equal the LE one"
        );
    }
}

#[test]
fn float_precision_is_not_widened_through_double() {
    let doc = root("f", Value::Float(0.1));
    let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
    assert_eq!(
        bytes.len(),
        3 + 1 + 2 + 1 + 4 + 1,
        "a Float payload must be four bytes, not eight"
    );
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(
        get(&back, "f").as_float().unwrap().to_bits(),
        0.1f32.to_bits()
    );
    assert_ne!(f64::from(0.1f32).to_bits(), 0.1f64.to_bits());
}

#[test]
fn boundary_values_survive_inside_typed_arrays() {
    let ints = vec![i32::MIN, -1, 0, 1, i32::MAX];
    let longs = vec![i64::MIN, -1, 0, 1, i64::MAX];
    let bytes = vec![0u8, 1, 0x7f, 0x80, 0xff];
    let doc = Value::Compound(Compound::from([
        (BString::from("ia"), Value::IntArray(ints.clone())),
        (BString::from("la"), Value::LongArray(longs.clone())),
        (BString::from("ba"), Value::ByteArray(bytes.clone())),
    ]));

    for enc in ENCODINGS {
        let encoded = to_vec(&doc, enc).unwrap();
        let back: Value = from_reader(&mut encoded.as_slice(), enc).unwrap();
        assert_eq!(get(&back, "ia").as_int_array().unwrap(), &ints);
        assert_eq!(get(&back, "la").as_long_array().unwrap(), &longs);
        assert_eq!(get(&back, "ba").as_byte_array().unwrap(), &bytes);
    }
}

#[test]
fn boundary_floats_survive_inside_a_list() {
    let floats = [0.0f32, -0.0, f32::MIN_POSITIVE, f32::from_bits(1), f32::NAN];
    let doc = root("l", Value::List(List::Float(floats.to_vec())));

    for enc in ENCODINGS {
        let encoded = to_vec(&doc, enc).unwrap();
        let back: Value = from_reader(&mut encoded.as_slice(), enc).unwrap();
        let list = get(&back, "l").as_list().unwrap();
        for (got, want) in list.iter_cloned().zip(floats.iter()) {
            assert_eq!(got.as_float().unwrap().to_bits(), want.to_bits());
        }
    }
}

#[test]
fn a_string_of_exactly_max_len_encodes_and_decodes_in_every_variant() {
    for (enc, max) in [
        (Encoding::BigEndian, Some(MAX_STRING_LEN)),
        (Encoding::LittleEndian, Some(MAX_BEDROCK_STRING_LEN)),
        (Encoding::NetworkLittleEndian, None),
    ] {
        let s = BString::from(vec![b'z'; max.unwrap_or(MAX_STRING_LEN + 1)]);
        let encoded = to_vec(&root("s", Value::String(s.clone())), enc).unwrap();
        let back: Value = from_reader(&mut encoded.as_slice(), enc).unwrap();
        assert_eq!(get(&back, "s").as_bstr().unwrap(), &s);

        let Some(max) = max else { continue };
        let over = vec![b'z'; max + 1];
        for doc in [
            root("s", Value::String(BString::from(over.clone()))),
            Value::Compound(Compound::from([(BString::from(over), Value::Byte(1))])),
        ] {
            let err = to_vec(&doc, enc).unwrap_err();
            assert!(
                matches!(err.kind(), ErrorKind::StringTooLong { len, max: found, .. }
                    if *len == max + 1 && *found == max),
                "{err}"
            );
        }
    }
}

#[test]
fn little_endian_strings_longer_than_bedrock_writes_still_decode() {
    let mut bytes = vec![8, 0, 0];
    bytes.extend(u16::MAX.to_le_bytes());
    bytes.extend([b'z'; MAX_STRING_LEN]);
    let value: Value = from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
    assert_eq!(value.as_bstr().unwrap().len(), MAX_STRING_LEN);
}

#[test]
fn the_same_number_under_different_integer_tags_encodes_differently() {
    let one = [
        (Value::Byte(1), 1usize),
        (Value::Short(1), 2),
        (Value::Int(1), 4),
        (Value::Long(1), 8),
    ];
    for (v, payload_len) in one {
        let bytes = to_vec(&v, Encoding::BigEndian).unwrap();
        assert_eq!(
            bytes.len() - 3,
            payload_len,
            "{v:?} must have a {payload_len}-byte big-endian payload"
        );
    }
    assert_ne!(
        to_vec(&Value::Int(1), Encoding::BigEndian).unwrap(),
        to_vec(&Value::Long(1), Encoding::BigEndian).unwrap()
    );
    assert_ne!(Value::Int(1), Value::Long(1));
}
