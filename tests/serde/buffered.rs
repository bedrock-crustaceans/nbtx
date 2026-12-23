use nbt::{Encoding, Value, compound};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::ENCODINGS;

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Default)]
struct Flags {
    #[serde(with = "nbt::serde::buffered")]
    on: bool,
    #[serde(with = "nbt::serde::buffered")]
    level: u8,
    #[serde(default, with = "nbt::serde::buffered")]
    maybe: Option<bool>,
    #[serde(default, with = "nbt::serde::buffered")]
    big: Option<u64>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Flattened {
    id: i32,
    #[serde(flatten)]
    flags: Flags,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(tag = "type")]
enum Tagged {
    Newtype(Flags),
    Struct {
        #[serde(with = "nbt::serde::buffered")]
        on: bool,
    },
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(untagged)]
enum Untagged {
    Text(String),
    Flags(Flags),
}

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T) {
    for encoding in ENCODINGS {
        let bytes = nbt::serde::to_vec(value, encoding).unwrap();
        let back = nbt::serde::from_slice::<T>(&bytes, encoding).unwrap();
        assert_eq!(&back, value);
        let back = nbt::serde::from_reader::<T>(&bytes[..], encoding).unwrap();
        assert_eq!(&back, value);
    }
    let tree = nbt::serde::to_value(value).unwrap();
    assert_eq!(&crate::from_value::<T>(tree).unwrap(), value);
    let json = serde_json::to_string(value).unwrap();
    assert_eq!(&serde_json::from_str::<T>(&json).unwrap(), value);
}

#[test]
fn buffered_fields_round_trip_everywhere() {
    for flags in [
        Flags::default(),
        Flags {
            on: true,
            level: 200,
            maybe: Some(false),
            big: Some(u64::MAX),
        },
    ] {
        round_trip(&flags);
        round_trip(&Flattened {
            id: 1,
            flags: flags.clone(),
        });
        round_trip(&Tagged::Newtype(flags.clone()));
        round_trip(&Tagged::Struct { on: flags.on });
        round_trip(&Untagged::Flags(flags));
    }
    round_trip(&Untagged::Text("x".into()));
}

#[test]
fn buffered_bools_read_bytes_like_plain_ones() {
    for (value, expected) in [
        (Value::Byte(0), Some(false)),
        (Value::Byte(1), Some(true)),
        (Value::Byte(-3), Some(true)),
        (Value::Short(1), None),
        (Value::Int(1), None),
        (Value::from("true"), None),
    ] {
        let doc = Value::from(compound! { "type" => "Struct", "on" => value });
        let tagged = crate::from_value::<Tagged>(doc).ok();
        assert_eq!(tagged, expected.map(|on| Tagged::Struct { on }));
    }
}

#[test]
fn plain_bools_and_tuple_structs_fail_when_buffered() {
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Pos(i32, i32);
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    #[serde(tag = "type")]
    enum Plain {
        Bool { v: bool },
        TupleStruct { v: Pos },
        Tuple { v: (i32, i32) },
    }
    let fails = |value: Plain| {
        let bytes = nbt::serde::to_vec(&value, Encoding::LittleEndian).unwrap();
        nbt::serde::from_slice::<Plain>(&bytes, Encoding::LittleEndian).is_err()
    };
    assert!(fails(Plain::Bool { v: true }));
    assert!(fails(Plain::TupleStruct { v: Pos(1, 2) }));
    assert!(!fails(Plain::Tuple { v: (1, 2) }));
}
