use nbt::{Compound, DecodeOptions, Encoding, List, Named, Value, compound};

const ENCODINGS: [Encoding; 4] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
    Encoding::NetworkBigEndian,
];

fn sample() -> Compound {
    compound! {
        "name" => "Steve",
        "pos" => List::from(vec![1i32, 64, -3]),
        "inv" => List::from(vec![compound! { "id" => "a" }]),
        "raw" => Value::ByteArray(vec![1, 2]),
    }
}

#[test]
fn typed_and_dynamic_codecs_agree_on_dynamic_roots() {
    for encoding in ENCODINGS {
        let doc = Named::new("root", sample());
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        assert_eq!(nbt::facet::to_vec(&doc, encoding).unwrap(), bytes);
        assert_eq!(
            nbt::facet::from_slice::<Named<Compound>>(&bytes, encoding).unwrap(),
            nbt::from_slice::<Named<Compound>>(&bytes, encoding).unwrap()
        );
        assert_eq!(
            nbt::facet::from_slice::<Option<Value>>(&[0], encoding).unwrap(),
            nbt::from_slice::<Option<Value>>(&[0], encoding).unwrap()
        );
    }
}

#[test]
fn typed_and_dynamic_codecs_report_the_same_errors() {
    let int_root = nbt::to_vec(&Value::Int(1), Encoding::BigEndian).unwrap();
    let mut trailing = nbt::to_vec(&sample(), Encoding::BigEndian).unwrap();
    trailing.push(7);
    let tight = DecodeOptions::new().with_max_bytes(8);
    for (bytes, options) in [
        (int_root.as_slice(), DecodeOptions::new()),
        (&[0][..], DecodeOptions::new()),
        (&[0x0d, 0, 0][..], DecodeOptions::new()),
        (&trailing[..], DecodeOptions::new()),
        (&trailing[..trailing.len() - 3], DecodeOptions::new()),
        (&trailing[..], tight),
    ] {
        for encoding in ENCODINGS {
            let core = nbt::from_slice_with::<Compound>(bytes, encoding, &options).unwrap_err();
            let typed =
                nbt::facet::from_slice_with::<Compound>(bytes, encoding, &options).unwrap_err();
            assert_eq!(core.to_string(), typed.to_string(), "{encoding:?}");
            assert_eq!(core.offset(), typed.offset());
        }
    }
}

#[cfg(feature = "snbt")]
#[test]
fn typed_and_dynamic_snbt_agree() {
    let value = Value::from(sample());
    let text = nbt::snbt::to_string(&value).unwrap();
    assert_eq!(nbt::facet::snbt::to_string(&value).unwrap(), text);
    assert_eq!(
        nbt::facet::snbt::to_string_pretty(&value).unwrap(),
        nbt::snbt::to_string_pretty(&value).unwrap()
    );
    assert_eq!(
        nbt::facet::snbt::from_str::<Compound>(&text).unwrap(),
        nbt::snbt::from_str::<Compound>(&text).unwrap()
    );
    let core = nbt::snbt::from_str::<List>("{}").unwrap_err();
    let typed = nbt::facet::snbt::from_str::<List>("{}").unwrap_err();
    assert_eq!(core.to_string(), typed.to_string());
}
