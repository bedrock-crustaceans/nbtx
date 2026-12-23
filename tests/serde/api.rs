use std::collections::BTreeMap;
use std::fmt;

use nbt::serde::{Deserializer, Serializer};
use nbt::{DecodeOptions, EncodeOptions, Encoding, ErrorKind, IntArray, Named, Value, compound};
use serde::de::{DeserializeSeed, IntoDeserializer, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};

use crate::ENCODINGS;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Inventory {
    owner: String,
    items: Vec<Slot>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Slot {
    id: String,
    count: i8,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
enum Shape {
    Point,
    Circle(f32),
    Rect { w: i32, h: i32 },
    Pair(i16, i16),
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Tuple(i32, String);

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Everything {
    byte: i8,
    long: i64,
    double: f64,
    text: String,
    bytes: Vec<u8>,
    uuid: IntArray,
    unit: Shape,
    shapes: Vec<Shape>,
    tuple: Tuple,
    map: BTreeMap<String, i16>,
    missing: Option<i32>,
    value: Value,
}

fn everything() -> Everything {
    Everything {
        byte: -3,
        long: 1 << 40,
        double: 0.25,
        text: "caf\u{e9}\0\u{1F600}".into(),
        bytes: vec![1, 2, 255],
        uuid: IntArray(vec![1, 2, 3, 4]),
        unit: Shape::Point,
        shapes: vec![
            Shape::Circle(1.5),
            Shape::Rect { w: 2, h: 3 },
            Shape::Pair(4, 5),
        ],
        tuple: Tuple(7, "seven".into()),
        map: BTreeMap::from([("a".into(), 1), ("b".into(), 2)]),
        missing: None,
        value: compound! { "nested" => nbt::List::Long(vec![9]) }.into(),
    }
}

#[test]
fn serializer_round_trips_in_every_encoding() {
    for encoding in ENCODINGS {
        let mut ser = Serializer::new(Vec::new(), encoding);
        everything().serialize(&mut ser).unwrap();
        let bytes = ser.into_inner();
        assert_eq!(
            bytes,
            nbt::serde::to_vec(&everything(), encoding).unwrap(),
            "{encoding:?}"
        );

        let mut written = Vec::new();
        nbt::serde::to_writer(&mut written, &everything(), encoding).unwrap();
        assert_eq!(written, bytes, "{encoding:?}");

        let mut de = Deserializer::from_slice(&bytes, encoding);
        assert_eq!(Everything::deserialize(&mut de).unwrap(), everything());
        de.end().unwrap();

        let mut de = Deserializer::from_reader(bytes.as_slice(), encoding);
        assert_eq!(Everything::deserialize(&mut de).unwrap(), everything());
        assert_eq!(de.byte_offset(), bytes.len() as u64);
        assert!(de.into_inner().is_empty());
    }
}

#[test]
fn serializer_writes_documents_one_after_another() {
    for encoding in ENCODINGS {
        let mut ser = Serializer::new(Vec::new(), encoding);
        Named::new("root", 5i32).serialize(&mut ser).unwrap();
        None::<i32>.serialize(&mut ser).unwrap();
        vec![1i64, 2].serialize(&mut ser).unwrap();
        Shape::Rect { w: 1, h: 2 }.serialize(&mut ser).unwrap();
        let bytes = ser.into_inner();

        let mut de = Deserializer::from_slice(&bytes, encoding);
        let named = Named::<i32>::deserialize(&mut de).unwrap();
        let expected_name = if encoding == Encoding::NetworkBigEndian {
            ""
        } else {
            "root"
        };
        assert_eq!(
            (named.name.as_slice(), named.value),
            (expected_name.as_bytes(), 5)
        );
        assert_eq!(Option::<i32>::deserialize(&mut de).unwrap(), None);
        assert_eq!(Vec::<i64>::deserialize(&mut de).unwrap(), [1, 2]);
        assert_eq!(
            Shape::deserialize(&mut de).unwrap(),
            Shape::Rect { w: 1, h: 2 }
        );
        de.end().unwrap();
        assert_eq!(de.byte_offset(), bytes.len() as u64);
    }
}

#[test]
fn a_failed_document_writes_nothing() {
    #[derive(Serialize)]
    struct Mixed {
        ok: i32,
        bad: (i32, String),
    }

    let mut ser = Serializer::new(Vec::new(), Encoding::LittleEndian);
    let err = Mixed {
        ok: 1,
        bad: (1, "x".into()),
    }
    .serialize(&mut ser)
    .unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::HeterogeneousList { .. }));
    assert!(ser.get_ref().is_empty());

    1i8.serialize(&mut ser).unwrap();
    assert_eq!(
        ser.into_inner(),
        nbt::serde::to_vec(&1i8, Encoding::LittleEndian).unwrap()
    );
}

#[test]
fn serializer_options_limit_depth() {
    let options = EncodeOptions::new().with_max_depth(1);
    let mut ser = Serializer::new_with(Vec::new(), Encoding::BigEndian, &options);
    assert!(compound! { "a" => 1 }.serialize(&mut ser).is_ok());
    let nested = compound! { "a" => compound! { "b" => 1 } };
    let err = nested.serialize(&mut ser).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::MaxDepthExceeded { .. }));
}

#[test]
fn deserializer_reports_trailing_data_and_honours_options() {
    let mut bytes = nbt::serde::to_vec(&compound! { "a" => 1 }, Encoding::BigEndian).unwrap();
    bytes.push(0);
    let mut de = Deserializer::from_slice(&bytes, Encoding::BigEndian);
    Value::deserialize(&mut de).unwrap();
    let err = de.end().unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::TrailingData));
    assert_eq!(err.offset(), Some(bytes.len() as u64 - 1));

    let nested =
        nbt::serde::to_vec(&compound! { "a" => compound! {} }, Encoding::BigEndian).unwrap();
    let options = DecodeOptions::new().with_max_depth(1);
    let mut de = Deserializer::from_slice_with(&nested, Encoding::BigEndian, &options);
    let err = serde_json::Value::deserialize(&mut de).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::MaxDepthExceeded { .. }));

    let options = DecodeOptions::new().with_allow_duplicate_keys(true);
    let mut de = Deserializer::from_reader_with(nested.as_slice(), Encoding::BigEndian, &options);
    assert!(Value::deserialize(&mut de).is_ok());
}

#[test]
fn path_to_error_reports_a_nested_path() {
    let bytes = nbt::to_vec(
        &compound! {
            "owner" => "Alex",
            "items" => nbt::List::Compound(vec![
                compound! { "id" => "stone", "count" => 1i8 },
                compound! { "id" => "dirt", "count" => "many" },
            ]),
        },
        Encoding::LittleEndian,
    )
    .unwrap();

    for borrowed in [true, false] {
        let result: Result<Inventory, _> = if borrowed {
            let mut de = Deserializer::from_slice(&bytes, Encoding::LittleEndian);
            serde_path_to_error::deserialize(&mut de)
        } else {
            let mut de = Deserializer::from_reader(bytes.as_slice(), Encoding::LittleEndian);
            serde_path_to_error::deserialize(&mut de)
        };
        let err = result.unwrap_err();
        assert_eq!(err.path().to_string(), "items[1].count");
        assert!(matches!(
            err.inner().kind(),
            ErrorKind::UnexpectedType { .. }
        ));
    }
}

#[test]
fn path_to_error_passes_values_through() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Holder {
        value: Value,
        list: nbt::List,
    }

    let bytes = nbt::to_vec(
        &compound! { "value" => compound! { "x" => 1 }, "list" => nbt::List::Int(vec![2]) },
        Encoding::BigEndian,
    )
    .unwrap();
    let mut de = Deserializer::from_slice(&bytes, Encoding::BigEndian);
    let holder: Holder = serde_path_to_error::deserialize(&mut de).unwrap();
    assert_eq!(holder.value, Value::from(compound! { "x" => 1 }));
    assert_eq!(holder.list, nbt::List::Int(vec![2]));
}

struct Scaled(i32);

impl<'de> DeserializeSeed<'de> for Scaled {
    type Value = Vec<i32>;

    fn deserialize<D: serde::Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Vec<i32>, D::Error> {
        struct Elements(i32);

        impl<'de> Visitor<'de> for Elements {
            type Value = Vec<i32>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a list of ints")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<i32>, A::Error> {
                let mut out = Vec::new();
                while let Some(v) = seq.next_element::<i32>()? {
                    out.push(v * self.0);
                }
                Ok(out)
            }
        }

        deserializer.deserialize_seq(Elements(self.0))
    }
}

#[test]
fn a_seed_reads_each_document_of_a_stream() {
    for encoding in ENCODINGS {
        let mut stream = nbt::serde::to_vec(&vec![1, 2], encoding).unwrap();
        stream.extend(nbt::serde::to_vec(&vec![3], encoding).unwrap());

        let mut de = Deserializer::from_reader(stream.as_slice(), encoding);
        assert_eq!(Scaled(10).deserialize(&mut de).unwrap(), [10, 20]);
        assert_eq!(Scaled(-1).deserialize(&mut de).unwrap(), [-3]);
        assert!(de.into_inner().is_empty());
    }
}

fn level_from_value<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    let value = Value::deserialize(deserializer)?;
    let level = match &value {
        Value::String(s) => s.to_string().parse().map_err(serde::de::Error::custom)?,
        _ => u8::deserialize(value.into_deserializer()).map_err(serde::de::Error::custom)?,
    };
    Ok(level)
}

#[derive(Deserialize, Debug, PartialEq)]
struct Config {
    #[serde(deserialize_with = "level_from_value")]
    level: u8,
    #[serde(deserialize_with = "level_from_value")]
    fallback: u8,
}

#[test]
fn deserialize_with_reads_through_the_public_deserializer() {
    for encoding in ENCODINGS {
        let bytes =
            nbt::to_vec(&compound! { "level" => "12", "fallback" => 3i8 }, encoding).unwrap();
        let mut de = Deserializer::from_slice(&bytes, encoding);
        let config = Config::deserialize(&mut de).unwrap();
        de.end().unwrap();
        assert_eq!(
            config,
            Config {
                level: 12,
                fallback: 3
            }
        );
    }
}

#[test]
fn value_is_a_deserializer() {
    let value = Value::from(compound! {
        "owner" => "Steve",
        "items" => nbt::List::Compound(vec![compound! { "id" => "stone", "count" => 2i8 }]),
    });
    let inventory = Inventory::deserialize(value.clone().into_deserializer()).unwrap();
    assert_eq!(
        inventory,
        Inventory {
            owner: "Steve".into(),
            items: vec![Slot {
                id: "stone".into(),
                count: 2
            }],
        }
    );
    assert_eq!(Inventory::deserialize(value.clone()).unwrap(), inventory);
    assert_eq!(Value::deserialize(value.clone()).unwrap(), value);

    let err = i32::deserialize(Value::from("x")).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::UnexpectedType { .. }));

    let wrong = Value::from(compound! { "owner" => 1, "items" => nbt::List::End });
    let err = serde_path_to_error::deserialize::<_, Inventory>(wrong).unwrap_err();
    assert_eq!(err.path().to_string(), "owner");
}

#[test]
fn value_deserializer_stops_at_the_default_depth() {
    let mut deep = nbt::List::Int(vec![]);
    for _ in 0..nbt::serde::RECURSION_LIMIT {
        deep = nbt::List::List(vec![deep]);
    }
    let err = serde_json::Value::deserialize(Value::List(deep)).unwrap_err();
    assert!(matches!(err.kind(), ErrorKind::MaxDepthExceeded { .. }));
}

#[test]
fn transcodes_between_formats() {
    let json = r#"{"name":"Steve","pos":[1.5,64.0,2.5],"tags":["a","b"]}"#;
    for encoding in ENCODINGS {
        let mut ser = Serializer::new(Vec::new(), encoding);
        serde_transcode::transcode(&mut serde_json::Deserializer::from_str(json), &mut ser)
            .unwrap();
        let bytes = ser.into_inner();

        let mut out = Vec::new();
        let mut de = Deserializer::from_slice(&bytes, encoding);
        serde_transcode::transcode(&mut de, &mut serde_json::Serializer::new(&mut out)).unwrap();
        de.end().unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), json);
    }
}
