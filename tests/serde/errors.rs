use nbt::{
    Compound, DecodeOptions, EncodeOptions, Encoding, ErrorKind, List, Tag, Value, compound,
};
use serde::{Deserialize, Serialize};

use crate::ENCODINGS;

fn sample() -> Compound {
    compound! {
        "name" => "Steve",
        "pos" => List::from(vec![1i32, 64, -3]),
        "inv" => List::from(vec![compound! { "id" => "a" }]),
        "raw" => Value::ByteArray(vec![1, 2]),
    }
}

#[test]
fn dynamic_roots_report_the_core_errors() {
    let int_root = nbt::to_vec(&Value::Int(1), Encoding::BigEndian).unwrap();
    let mut trailing = nbt::to_vec(&sample(), Encoding::BigEndian).unwrap();
    trailing.push(7);
    let tight = DecodeOptions::new().with_max_bytes(8);
    let memory = DecodeOptions::new().with_max_memory(40);
    let shallow = DecodeOptions::new().with_max_depth(1);
    for (bytes, options) in [
        (int_root.as_slice(), DecodeOptions::new()),
        (&[0][..], DecodeOptions::new()),
        (&[0x0d, 0, 0][..], DecodeOptions::new()),
        (&trailing[..], DecodeOptions::new()),
        (&trailing[..trailing.len() - 3], DecodeOptions::new()),
        (&trailing[..], tight),
        (&trailing[..trailing.len() - 1], memory),
        (&trailing[..trailing.len() - 1], shallow),
    ] {
        for encoding in ENCODINGS {
            let core = nbt::from_slice_with::<Compound>(bytes, encoding, &options).unwrap_err();
            let serde =
                nbt::serde::from_slice_with::<Compound>(bytes, encoding, &options).unwrap_err();
            assert_eq!(core.to_string(), serde.to_string(), "{encoding:?}");
            let core = nbt::from_slice_with::<Value>(bytes, encoding, &options).map(drop);
            let serde = nbt::serde::from_slice_with::<Value>(bytes, encoding, &options).map(drop);
            assert_eq!(
                core.map_err(|e| e.to_string()),
                serde.map_err(|e| e.to_string()),
                "{encoding:?}"
            );
        }
    }
}

#[test]
fn typed_decoding_has_offsets_and_budgets() {
    #[derive(Deserialize, Debug)]
    #[allow(dead_code)]
    struct Doc {
        name: String,
        pos: Vec<i32>,
        inv: Vec<Inv>,
        raw: Vec<u8>,
    }
    #[derive(Deserialize, Debug)]
    #[allow(dead_code)]
    struct Inv {
        id: String,
    }
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&sample(), encoding).unwrap();
        nbt::serde::from_slice::<Doc>(&bytes, encoding).unwrap();
        let err = nbt::serde::from_slice::<Doc>(&bytes[..bytes.len() - 2], encoding).unwrap_err();
        assert!(matches!(err.kind(), ErrorKind::UnexpectedEof), "{err}");
        assert!(err.offset().is_some());
        let options = DecodeOptions::new().with_max_memory(16);
        let err = nbt::serde::from_slice_with::<Doc>(&bytes, encoding, &options).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MaxMemoryExceeded { max: 16, .. }),
            "{err}"
        );
        let options = DecodeOptions::new().with_max_depth(1);
        let err = nbt::serde::from_slice_with::<Doc>(&bytes, encoding, &options).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MaxDepthExceeded { max: 1, .. }),
            "{err}"
        );
        let options = DecodeOptions::new().with_max_bytes(10);
        let err = nbt::serde::from_slice_with::<Doc>(&bytes, encoding, &options).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MaxBytesExceeded { max: 10, .. }),
            "{err}"
        );
        let err =
            nbt::serde::from_reader_with::<Doc>(bytes.as_slice(), encoding, &options).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MaxBytesExceeded { max: 10, .. }),
            "{err}"
        );
    }
}

#[derive(Deserialize, Debug)]
struct Known {
    #[allow(dead_code)]
    id: i32,
}

#[test]
fn skipped_reader_payloads_count_against_max_bytes() {
    let doc = compound! {
        "first" => Value::ByteArray(vec![0; 100]),
        "second" => Value::ByteArray(vec![0; 100]),
        "id" => 1,
    };
    let options = DecodeOptions::new().with_max_bytes(150);
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        nbt::serde::from_reader::<Known>(bytes.as_slice(), encoding).unwrap();
        let err = nbt::serde::from_reader_with::<Known>(bytes.as_slice(), encoding, &options)
            .unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MaxBytesExceeded { max: 150, .. }),
            "{err}"
        );
    }
}

#[test]
fn offsets_after_a_skipped_reader_payload_match_the_slice() {
    let doc = compound! { "skipped" => Value::ByteArray(vec![0; 100]), "id" => "text" };
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        let slice = nbt::serde::from_slice::<Known>(&bytes, encoding).unwrap_err();
        let reader = nbt::serde::from_reader::<Known>(bytes.as_slice(), encoding).unwrap_err();
        assert!(slice.offset().is_some_and(|offset| offset > 100));
        assert_eq!(slice.offset(), reader.offset());
    }
}

#[test]
fn custom_errors_and_type_mismatches() {
    #[derive(Deserialize, Debug)]
    #[allow(dead_code)]
    struct Doc {
        name: i32,
    }
    let bytes = nbt::to_vec(&sample(), Encoding::LittleEndian).unwrap();
    let err = nbt::serde::from_slice::<Doc>(&bytes, Encoding::LittleEndian).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::UnexpectedType { .. }),
        "{err}"
    );
    assert_eq!(err.offset(), Some(10));

    struct Fails;
    impl Serialize for Fails {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("nope"))
        }
    }
    let err = nbt::serde::to_value(&Fails).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::Custom(m) if m == "nope"));
    assert_eq!(err.to_string(), "nope");
}

#[test]
fn encoding_depth_is_limited() {
    let mut value = Value::List(List::End);
    for _ in 0..4 {
        value = Value::List(List::List(vec![match value {
            Value::List(l) => l,
            _ => unreachable!(),
        }]));
    }
    let options = EncodeOptions::new().with_max_depth(3);
    for err in [
        nbt::serde::to_vec_with(&value, Encoding::BigEndian, &options).unwrap_err(),
        nbt::serde::to_value_with(&value, &options).unwrap_err(),
        nbt::to_vec_with(&value, Encoding::BigEndian, &options).unwrap_err(),
    ] {
        assert!(
            matches!(err.kind(), ErrorKind::MaxDepthExceeded { max: 3, .. }),
            "{err}"
        );
    }
    let options = EncodeOptions::new().with_max_depth(5);
    assert_eq!(
        nbt::serde::to_vec_with(&value, Encoding::BigEndian, &options).unwrap(),
        nbt::to_vec_with(&value, Encoding::BigEndian, &options).unwrap()
    );
}

#[test]
fn trees_and_documents_share_the_encoding_depth_limit() {
    #[derive(Serialize)]
    enum Shape {
        Tuple(Vec<i32>, Vec<Vec<i32>>),
        Struct { lists: Vec<Vec<i32>> },
        Newtype(Vec<Vec<i32>>),
    }
    for shape in [
        Shape::Tuple(vec![1], vec![]),
        Shape::Tuple(vec![], vec![vec![1]]),
        Shape::Struct {
            lists: vec![vec![]],
        },
        Shape::Struct {
            lists: vec![vec![1]],
        },
        Shape::Newtype(vec![vec![], vec![]]),
        Shape::Newtype(vec![vec![], vec![1]]),
        Shape::Newtype(vec![]),
        Shape::Struct { lists: vec![] },
        Shape::Tuple(vec![], vec![]),
    ] {
        let mut accepted = 0;
        for max in 0..8 {
            let options = EncodeOptions::new().with_max_depth(max);
            let tree = nbt::serde::to_value_with(&shape, &options);
            let bytes = nbt::serde::to_vec_with(&shape, Encoding::BigEndian, &options);
            assert_eq!(tree.is_ok(), bytes.is_ok(), "{max}");
            let Ok(tree) = tree else { continue };
            assert_eq!(
                nbt::to_vec_with(&tree, Encoding::BigEndian, &options).unwrap(),
                bytes.unwrap(),
                "{max}"
            );
            accepted += 1;
        }
        assert!((1..8).contains(&accepted), "{accepted}");
    }
}

#[test]
fn an_empty_sequence_counts_as_a_level() {
    let empty = Vec::<i32>::new();
    let options = EncodeOptions::new().with_max_depth(0);
    for err in [
        nbt::serde::to_vec_with(&empty, Encoding::BigEndian, &options).unwrap_err(),
        nbt::serde::to_value_with(&empty, &options).unwrap_err(),
    ] {
        assert!(
            matches!(err.kind(), ErrorKind::MaxDepthExceeded { max: 0, .. }),
            "{err}"
        );
    }
    let options = EncodeOptions::new().with_max_depth(1);
    nbt::serde::to_vec_with(&empty, Encoding::BigEndian, &options).unwrap();
    nbt::serde::to_value_with(&empty, &options).unwrap();
}

#[test]
fn sequences_that_misstate_their_length_are_rejected() {
    use serde::ser::SerializeSeq;

    struct Misstated {
        claimed: usize,
        items: Vec<i32>,
    }

    impl Serialize for Misstated {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let mut seq = s.serialize_seq(Some(self.claimed))?;
            for item in &self.items {
                seq.serialize_element(item)?;
            }
            seq.end()
        }
    }

    for (claimed, items) in [(3, vec![1, 2]), (1, vec![1, 2]), (2, vec![])] {
        let found = items.len();
        let seq = Misstated { claimed, items };
        for encoding in ENCODINGS {
            let err = nbt::serde::to_vec(&seq, encoding).unwrap_err();
            assert!(
                matches!(
                    err.kind(),
                    ErrorKind::LengthMismatch { expected, found: actual, .. }
                        if *expected == claimed && *actual == found
                ),
                "{err}"
            );
        }
    }
}

#[test]
fn buffered_sequences_count_the_memory_of_their_elements() {
    #[derive(Deserialize, Debug)]
    struct Flat {
        #[serde(flatten)]
        _rest: Rest,
    }
    #[derive(Deserialize, Debug)]
    struct Rest {}
    #[derive(Deserialize, Debug)]
    struct Ignored {}

    fn exceeded<T: serde::de::DeserializeOwned>(bytes: &[u8], options: &DecodeOptions) -> bool {
        nbt::serde::from_slice_with::<T>(bytes, Encoding::NetworkLittleEndian, options)
            .is_err_and(|e| matches!(e.kind(), ErrorKind::MaxMemoryExceeded { .. }))
    }

    const LEN: usize = 100_000;
    for (value, size) in [
        (Value::ByteArray(vec![1; LEN]), 1),
        (Value::IntArray(vec![1; LEN]), 4),
        (Value::LongArray(vec![1; LEN]), 8),
        (List::Byte(vec![1; LEN]).into(), 1),
        (List::Int(vec![1; LEN]).into(), 4),
    ] {
        let tag = value.tag();
        let root = nbt::to_vec(&value, Encoding::NetworkLittleEndian).unwrap();
        let field = compound! { "x" => value };
        let field = nbt::to_vec(&field, Encoding::NetworkLittleEndian).unwrap();

        let exact = DecodeOptions::new().with_max_memory(LEN * size + 100);
        assert!(!exceeded::<Value>(&field, &exact), "{tag}");
        assert!(!exceeded::<Ignored>(&field, &exact), "{tag}");
        assert!(exceeded::<Flat>(&field, &exact), "{tag}");

        let below = DecodeOptions::new().with_max_memory(LEN * 32 - 1);
        assert!(exceeded::<Flat>(&field, &below), "{tag}");
        assert!(exceeded::<serde_json::Value>(&root, &below), "{tag}");
        if matches!(tag, Tag::List | Tag::ByteArray) {
            assert!(exceeded::<Vec<serde_json::Value>>(&root, &below), "{tag}");
        }
        if tag == Tag::List {
            assert!(exceeded::<Vec<Value>>(&root, &below), "{tag}");
        }
        let enough = DecodeOptions::new().with_max_memory(LEN * 33);
        assert!(!exceeded::<Flat>(&field, &enough), "{tag}");
        assert!(!exceeded::<serde_json::Value>(&root, &enough), "{tag}");
    }
}

#[test]
fn errors_in_struct_variants_name_the_enum() {
    #[derive(Deserialize, Debug)]
    #[allow(dead_code)]
    enum Shape {
        Circle { radius: i32 },
    }
    let doc = compound! { "Circle" => compound! {} };
    let bytes = nbt::to_vec(&doc, Encoding::BigEndian).unwrap();
    for err in [
        nbt::serde::from_slice::<Shape>(&bytes, Encoding::BigEndian).unwrap_err(),
        nbt::serde::from_value::<Shape>(Value::Compound(doc)).unwrap_err(),
    ] {
        assert!(
            matches!(
                err.kind(),
                ErrorKind::MissingField {
                    field: "radius",
                    container: Some("Shape"),
                    ..
                }
            ),
            "{err}"
        );
    }
}
