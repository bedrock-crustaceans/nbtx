use crate::support::hex;
use bstr::BString;
use nbt::{Compound, Encoding, ErrorKind, List, Named, Value, from_reader, to_vec};

fn comp(entries: &[(&str, Value)]) -> Value {
    let mut m = Compound::new();
    for (k, v) in entries {
        m.insert(BString::from(*k), v.clone());
    }
    Value::Compound(m)
}

fn str_payload(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s);
}

#[cfg(feature = "facet")]
#[test]
fn derived_struct_root_name_is_empty_little_endian() {
    #[derive(facet::Facet, Debug)]
    struct Foo {
        #[facet(rename = "A")]
        a: i32,
    }
    let got = nbt::facet::to_vec(&Foo { a: 1 }, Encoding::LittleEndian).unwrap();
    assert_eq!(
        got,
        hex("0a0000030100410100000000"),
        "a struct root must carry an empty root name"
    );
}

#[cfg(feature = "facet")]
#[test]
fn derived_struct_root_name_is_empty_big_endian() {
    #[derive(facet::Facet)]
    struct Foo {
        x: i32,
    }
    assert_eq!(
        nbt::facet::to_vec(&Foo { x: 5 }, Encoding::BigEndian).unwrap(),
        hex("0a 00 00 03 00 01 78 00 00 00 05 00"),
    );
}

#[cfg(feature = "facet")]
#[test]
fn non_compound_root_roundtrips() {
    let be = hex("080000000568656c6c6f");
    let le = hex("080000050068656c6c6f");
    let var = hex("08000568656c6c6f");
    let expect = Value::String("hello".into());

    assert_eq!(to_vec(&expect, Encoding::BigEndian).unwrap(), be);
    assert_eq!(to_vec(&expect, Encoding::LittleEndian).unwrap(), le);
    assert_eq!(to_vec(&expect, Encoding::NetworkLittleEndian).unwrap(), var);

    assert_eq!(
        from_reader::<Value>(&mut be.as_slice(), Encoding::BigEndian).unwrap(),
        expect
    );
    assert_eq!(
        from_reader::<Value>(&mut le.as_slice(), Encoding::LittleEndian).unwrap(),
        expect
    );
    assert_eq!(
        from_reader::<Value>(&mut var.as_slice(), Encoding::NetworkLittleEndian).unwrap(),
        expect
    );

    assert_eq!(
        nbt::facet::from_reader::<String>(&mut be.as_slice(), Encoding::BigEndian).unwrap(),
        "hello"
    );
    assert_eq!(
        nbt::facet::to_vec(&String::from("hello"), Encoding::BigEndian).unwrap(),
        be
    );
}

#[test]
fn scalar_root_roundtrips() {
    let var = hex("03000e");
    assert_eq!(
        to_vec(&Value::Int(7), Encoding::NetworkLittleEndian).unwrap(),
        var
    );
    assert_eq!(
        from_reader::<Value>(&mut var.as_slice(), Encoding::NetworkLittleEndian).unwrap(),
        Value::Int(7)
    );
}

#[test]
fn scalar_root_decodes_from_foreign_bytes() {
    let v: Value = from_reader(
        &mut hex("03 00 00 05 00 00 00").as_slice(),
        Encoding::LittleEndian,
    )
    .unwrap();
    assert_eq!(v, Value::Int(5));
}

#[test]
fn non_compound_root_decodes() {
    let mut buf = vec![3u8];
    str_payload(&mut buf, b"");
    buf.extend_from_slice(&123i32.to_be_bytes());

    let back: Value = from_reader(&mut buf.as_slice(), Encoding::BigEndian)
        .expect("a non-compound root is valid NBT and must decode");
    assert_eq!(back, Value::Int(123));
}

#[test]
fn every_value_variant_roundtrips_as_a_root() {
    let cases = [
        Value::Byte(-3),
        Value::Short(-300),
        Value::Int(i32::MIN),
        Value::Long(i64::MAX),
        Value::Float(1.5),
        Value::Double(-2.25),
        Value::ByteArray(vec![1, 2, 3]),
        Value::String("hello".into()),
        Value::List(List::Int(vec![1, 2])),
        comp(&[("a", Value::Int(1))]),
        Value::IntArray(vec![-1, 300]),
        Value::LongArray(vec![-1, 300]),
    ];
    for v in cases {
        let be = to_vec(&v, Encoding::BigEndian).unwrap();
        assert_eq!(
            from_reader::<Value>(&mut be.as_slice(), Encoding::BigEndian).unwrap(),
            v,
            "BE {v:?}"
        );
        let le = to_vec(&v, Encoding::LittleEndian).unwrap();
        assert_eq!(
            from_reader::<Value>(&mut le.as_slice(), Encoding::LittleEndian).unwrap(),
            v,
            "LE {v:?}"
        );
        let var = to_vec(&v, Encoding::NetworkLittleEndian).unwrap();
        assert_eq!(
            from_reader::<Value>(&mut var.as_slice(), Encoding::NetworkLittleEndian).unwrap(),
            v,
            "varint {v:?}"
        );
        assert_eq!(be[1..3], [0, 0], "root name must be empty for {v:?}");
    }
}

#[test]
fn root_always_has_header() {
    let bytes = to_vec(&comp(&[("int", Value::Int(123))]), Encoding::BigEndian).unwrap();
    assert_eq!(bytes[0], 10, "root tag byte is TAG_Compound");
    assert_eq!(&bytes[1..3], &[0, 0], "empty root name (u16 length 0)");
}

#[test]
fn root_name_is_discarded_without_the_named_wrapper() {
    let mut named = vec![10u8];
    str_payload(&mut named, b"hello");
    named.push(3);
    str_payload(&mut named, b"x");
    named.extend_from_slice(&7i32.to_be_bytes());
    named.push(0);

    let back: Value = from_reader(&mut named.as_slice(), Encoding::BigEndian).unwrap();
    let re = to_vec(&back, Encoding::BigEndian).unwrap();
    assert_eq!(&re[1..3], &[0, 0], "the re-encode has an empty root name");
    assert_eq!(back, comp(&[("x", Value::Int(7))]));
}

#[test]
fn named_wrapper_preserves_the_root_name() {
    let mut buf = vec![10u8];
    str_payload(&mut buf, b"hello world");
    buf.push(3);
    str_payload(&mut buf, b"x");
    buf.extend_from_slice(&1i32.to_be_bytes());
    buf.push(0);

    let back: Named<Value> = from_reader(&mut buf.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back.name, "hello world");
    assert_eq!(
        to_vec(&back, Encoding::BigEndian).unwrap(),
        buf,
        "the root compound's name must survive a round-trip"
    );

    let bare: Value = from_reader(&mut buf.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(&to_vec(&bare, Encoding::BigEndian).unwrap()[1..3], &[0, 0]);
}

#[test]
fn root_type_symmetry() {
    let bytes = to_vec(&Value::Int(5), Encoding::BigEndian).unwrap();
    assert_eq!(bytes[0], 3, "wrote a non-compound (TAG_Int) root");
    let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, Value::Int(5));
}

#[cfg(feature = "facet")]
#[test]
fn named_root_roundtrips_its_name() {
    let doc = Named {
        name: "hello world".into(),
        value: comp(&[("x", Value::Int(1))]),
    };

    let be = to_vec(&doc, Encoding::BigEndian).unwrap();
    let bytes_le = to_vec(&doc, Encoding::LittleEndian).unwrap();
    let bytes_var = to_vec(&doc, Encoding::NetworkLittleEndian).unwrap();
    assert_eq!(be[0], 0x0a);
    assert_eq!(&be[1..3], &[0x00, 0x0b]);
    assert_eq!(&be[3..14], b"hello world");

    for (label, bytes, back) in [
        (
            "BE",
            be.clone(),
            from_reader::<Named<Value>>(&mut be.as_slice(), Encoding::BigEndian),
        ),
        (
            "LE",
            to_vec(&doc, Encoding::LittleEndian).unwrap(),
            from_reader::<Named<Value>>(&mut bytes_le.as_slice(), Encoding::LittleEndian),
        ),
        (
            "varint",
            to_vec(&doc, Encoding::NetworkLittleEndian).unwrap(),
            from_reader::<Named<Value>>(&mut bytes_var.as_slice(), Encoding::NetworkLittleEndian),
        ),
    ] {
        let back = back.unwrap_or_else(|e| panic!("{label}: {e}"));
        assert_eq!(back.name, doc.name, "{label}: root name lost");
        assert_eq!(back.value, doc.value, "{label}: payload changed");
        assert!(!bytes.is_empty());
    }

    let scalar = Named {
        name: "n".into(),
        value: Value::Int(7),
    };
    let bytes = to_vec(&scalar, Encoding::BigEndian).unwrap();
    let back: Named<Value> = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(back, scalar);

    #[derive(facet::Facet, Debug, PartialEq)]
    struct Foo {
        #[facet(rename = "A")]
        a: i32,
    }
    let typed = Named {
        name: "root".into(),
        value: Foo { a: 5 },
    };
    let bytes = nbt::facet::to_vec(&typed, Encoding::LittleEndian).unwrap();
    let back: Named<Foo> =
        nbt::facet::from_reader(&mut bytes.as_slice(), Encoding::LittleEndian).unwrap();
    assert_eq!(back, typed);
}

#[cfg(feature = "facet")]
#[test]
fn a_lookalike_named_struct_is_not_treated_as_a_root_name() {
    mod lookalike {
        #[derive(facet::Facet, Debug, PartialEq)]
        pub struct Named<T> {
            pub name: bstr::BString,
            pub value: T,
        }
    }

    let mine = lookalike::Named::<i32> {
        name: "hello world".into(),
        value: 7,
    };
    let bytes = nbt::facet::to_vec(&mine, Encoding::BigEndian).unwrap();

    assert_eq!(bytes[0], 0x0a, "root tag must be TAG_Compound");
    assert_eq!(&bytes[1..3], &[0x00, 0x00], "root name must be empty");

    let as_value: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(
        as_value,
        comp(&[
            ("name", Value::String("hello world".into())),
            ("value", Value::Int(7)),
        ]),
        "a lookalike must encode as a plain two-key compound"
    );

    let real = Named {
        name: "hello world".into(),
        value: 7i32,
    };
    let real_bytes = nbt::facet::to_vec(&real, Encoding::BigEndian).unwrap();
    assert_eq!(real_bytes[0], 0x03, "root tag is the payload's own tag");
    assert_eq!(&real_bytes[3..14], b"hello world");
    assert_ne!(bytes, real_bytes);
}

#[test]
fn a_lone_tag_end_root_reads_as_none_for_an_option_root() {
    for encoding in [
        Encoding::NetworkLittleEndian,
        Encoding::LittleEndian,
        Encoding::BigEndian,
    ] {
        let root: Option<Compound> = from_reader(&mut [0u8].as_slice(), encoding).unwrap();
        assert_eq!(root, None);
        assert!(root.unwrap_or_default().is_empty());
    }
}

#[test]
fn an_empty_compound_root_reads_as_some_for_an_option_root() {
    let root: Option<Compound> =
        from_reader(&mut hex("0a 0000 00").as_slice(), Encoding::BigEndian).unwrap();
    assert_eq!(root, Some(Compound::new()));
}

#[test]
fn none_writes_a_lone_tag_end_root() {
    for encoding in [
        Encoding::NetworkLittleEndian,
        Encoding::LittleEndian,
        Encoding::BigEndian,
    ] {
        assert_eq!(to_vec(&None::<Compound>, encoding).unwrap(), [0u8]);
    }
}

#[test]
fn a_lone_tag_end_root_is_still_an_error_by_default() {
    let err = from_reader::<Compound>(&mut [0u8].as_slice(), Encoding::LittleEndian)
        .expect_err("lone TAG_End");
    assert!(matches!(err.kind(), ErrorKind::UnexpectedEndTag), "{err}");
}
