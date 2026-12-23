use nbt::{Compound, Encoding, IntArray, List, LongArray, Named, Value, compound};
use serde::{Deserialize, Serialize};

use crate::ENCODINGS;

fn every_tag() -> Value {
    compound! {
        "byte" => 1i8,
        "short" => 2i16,
        "int" => 3,
        "long" => 4i64,
        "float" => 5.5f32,
        "double" => 6.5f64,
        "bytes" => Value::ByteArray(vec![7, 8]),
        "string" => "nine",
        "raw" => Value::String(nbt::BString::from(vec![0xff, 0xfe])),
        "ints" => Value::IntArray(vec![10]),
        "longs" => Value::LongArray(vec![11]),
        "empty_ints" => List::Int(vec![]),
        "end" => List::End,
        "lists" => List::List(vec![List::Byte(vec![1]), List::String(vec!["s".into()])]),
        "arrays" => List::IntArray(vec![vec![1], vec![]]),
        "longs_list" => List::LongArray(vec![vec![2]]),
        "byte_arrays" => List::ByteArray(vec![vec![3]]),
        "strings" => List::String(vec![nbt::BString::from(vec![0xff])]),
        "compounds" => List::Compound(vec![compound! { "k" => 1 }]),
        "floats" => List::Float(vec![1.0]),
        "\u{1F600}\0" => Compound::new(),
        nbt::BString::from(vec![0xc3]) => 1i8,
    }
    .into()
}

#[test]
fn value_round_trips_through_every_serde_path() {
    let value = every_tag();
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&value, encoding).unwrap();
        assert_eq!(
            nbt::serde::to_vec(&value, encoding).unwrap(),
            bytes,
            "{encoding:?}"
        );
        assert_eq!(
            nbt::serde::from_slice::<Value>(&bytes, encoding).unwrap(),
            value
        );
        assert_eq!(
            nbt::serde::from_reader::<Value>(bytes.as_slice(), encoding).unwrap(),
            value
        );
        let compound = nbt::serde::from_slice::<Compound>(&bytes, encoding).unwrap();
        assert_eq!(Value::Compound(compound), value);
    }
    assert_eq!(nbt::serde::to_value(&value).unwrap(), value);
    assert_eq!(crate::from_value::<Value>(value.clone()).unwrap(), value);
    let list = List::List(vec![List::Int(vec![])]);
    assert_eq!(
        nbt::serde::to_value(&list).unwrap(),
        Value::List(list.clone())
    );
    assert_eq!(
        crate::from_value::<List>(Value::List(list.clone())).unwrap(),
        list
    );
    assert_eq!(
        crate::from_value::<IntArray>(Value::IntArray(vec![1])).unwrap(),
        IntArray(vec![1])
    );
    assert_eq!(
        nbt::serde::to_value(&LongArray(vec![1])).unwrap(),
        Value::LongArray(vec![1])
    );
}

#[test]
fn value_maps_naturally_through_json() {
    let value: Value = compound! {
        "b" => 1i8,
        "s" => "x",
        "l" => List::from(vec![1i32, 2]),
        "ints" => Value::IntArray(vec![3]),
        "c" => compound! { "f" => 1.5f64 },
    }
    .into();
    let json = serde_json::to_string(&value).unwrap();
    assert_eq!(
        json,
        r#"{"b":1,"s":"x","l":[1,2],"ints":[3],"c":{"f":1.5}}"#
    );
    let back: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        back,
        Value::from(compound! {
            "b" => 1i64,
            "s" => "x",
            "l" => List::from(vec![1i64, 2]),
            "ints" => List::from(vec![3i64]),
            "c" => compound! { "f" => 1.5f64 },
        })
    );
    let named = Named::new("root", IntArray(vec![1]));
    assert_eq!(
        serde_json::to_string(&named).unwrap(),
        r#"{"name":"root","value":[1]}"#
    );
    let back: Named<IntArray> = serde_json::from_str(r#"{"name":"root","value":[1]}"#).unwrap();
    assert_eq!(back, named);
    assert!(serde_json::from_str::<List>("[1, \"a\"]").is_err());

    let bytes = nbt::to_vec(&value, Encoding::LittleEndian).unwrap();
    let json: serde_json::Value = nbt::serde::from_slice(&bytes, Encoding::LittleEndian).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"b":1,"s":"x","l":[1,2],"ints":[3],"c":{"f":1.5}})
    );
}

#[test]
fn an_enum_from_another_format_is_not_a_value() {
    use serde::Deserialize;
    use serde::de::value::{EnumAccessDeserializer, Error, StrDeserializer};
    let enum_of = || EnumAccessDeserializer::new(StrDeserializer::<Error>::new("Variant"));
    for err in [
        Value::deserialize(enum_of()).unwrap_err(),
        nbt::Compound::deserialize(enum_of()).unwrap_err(),
        nbt::List::deserialize(enum_of()).unwrap_err(),
    ] {
        assert_eq!(err.to_string(), "invalid type: enum, expected an NBT value");
    }
}

#[test]
fn a_handoff_the_visitor_leaves_is_dropped() {
    use serde::de::value::{BorrowedStrDeserializer, Error};
    use serde::de::{EnumAccess, Visitor};
    use serde::{Deserialize, Deserializer};

    struct Ignored;

    impl<'de> Deserialize<'de> for Ignored {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct Skip;

            impl<'de> Visitor<'de> for Skip {
                type Value = Ignored;

                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("anything")
                }

                fn visit_enum<A: EnumAccess<'de>>(self, _: A) -> Result<Ignored, A::Error> {
                    Ok(Ignored)
                }
            }

            d.deserialize_newtype_struct("$nbt::private::Value", Skip)
        }
    }

    struct Forged;

    impl<'de> Deserializer<'de> for Forged {
        type Error = Error;

        fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
            Err(serde::de::Error::custom("only a newtype"))
        }

        fn deserialize_newtype_struct<V: Visitor<'de>>(
            self,
            _: &'static str,
            visitor: V,
        ) -> Result<V::Value, Error> {
            visitor.visit_enum(BorrowedStrDeserializer::<Error>::new(
                "$nbt::private::Handoff",
            ))
        }

        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes
            byte_buf option unit unit_struct seq tuple tuple_struct map struct enum
            identifier ignored_any
        }
    }

    nbt::serde::from_value::<Ignored>(Value::Int(7)).unwrap();
    assert!(Value::deserialize(Forged).is_err());
}

#[test]
fn a_nested_decode_inside_a_deserialize_impl_keeps_the_handoff_apart() {
    use serde::Deserialize;

    struct Reenter(Value);

    impl<'de> Deserialize<'de> for Reenter {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            let raw = Vec::<u8>::deserialize(d)?;
            nbt::serde::from_slice::<Value>(&raw, Encoding::BigEndian)
                .map(Reenter)
                .map_err(serde::de::Error::custom)
        }
    }

    #[derive(Deserialize)]
    struct Host {
        a: Value,
        b: Reenter,
        c: Compound,
    }

    let inner = nbt::to_vec(&Value::Int(9), Encoding::BigEndian).unwrap();
    let doc = compound! {
        "a" => 1i8,
        "b" => Value::ByteArray(inner),
        "c" => compound! { "x" => 2 },
    };
    let bytes = nbt::to_vec(&doc, Encoding::BigEndian).unwrap();
    let host: Host = nbt::serde::from_slice(&bytes, Encoding::BigEndian).unwrap();
    assert_eq!(host.a, Value::Byte(1));
    assert_eq!(host.b.0, Value::Int(9));
    assert_eq!(host.c.get("x"), Some(&Value::Int(2)));
    let truncated = [10, 0, 0, 3, 0, 1, b'a', 0];
    assert!(nbt::serde::from_slice::<Host>(&truncated, Encoding::BigEndian).is_err());
    let after: Value = serde_json::from_str("{\"x\":1}").unwrap();
    assert_eq!(after.get("x"), Some(&Value::Long(1)));
}

#[test]
fn a_sequence_from_another_format_widens_its_numbers() {
    use serde::Deserialize;
    use serde::de::value::{Error, SeqDeserializer};
    use serde::de::{IntoDeserializer, Visitor};

    #[derive(Clone, Copy)]
    enum Num {
        U8(u8),
        U16(u16),
        I32(i32),
        I64(i64),
        F32(f32),
        Str,
    }

    impl<'de> serde::Deserializer<'de> for Num {
        type Error = Error;

        fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self {
                Num::U8(v) => visitor.visit_u8(v),
                Num::U16(v) => visitor.visit_u16(v),
                Num::I32(v) => visitor.visit_i32(v),
                Num::I64(v) => visitor.visit_i64(v),
                Num::F32(v) => visitor.visit_f32(v),
                Num::Str => visitor.visit_str("a"),
            }
        }

        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes
            byte_buf option unit unit_struct newtype_struct seq tuple tuple_struct map struct
            enum identifier ignored_any
        }
    }

    impl IntoDeserializer<'_, Error> for Num {
        type Deserializer = Self;

        fn into_deserializer(self) -> Self {
            self
        }
    }

    let read =
        |nums: &[Num]| Value::deserialize(SeqDeserializer::<_, Error>::new(nums.iter().copied()));
    assert_eq!(
        read(&[Num::U8(1), Num::U8(200)]).unwrap(),
        Value::ByteArray(vec![1, 200])
    );
    assert_eq!(
        read(&[Num::U8(1), Num::U16(300)]).unwrap(),
        Value::List(List::Short(vec![1, 300]))
    );
    assert_eq!(
        read(&[Num::U16(1), Num::I32(-5), Num::U8(7)]).unwrap(),
        Value::List(List::Int(vec![1, -5, 7]))
    );
    assert_eq!(
        read(&[Num::U8(1), Num::U16(300), Num::I32(-5), Num::I64(1 << 40)]).unwrap(),
        Value::List(List::Long(vec![1, 300, -5, 1 << 40]))
    );
    assert_eq!(
        read(&[
            Num::U8(1),
            Num::U16(300),
            Num::I32(-5),
            Num::I64(1 << 40),
            Num::F32(0.5)
        ])
        .unwrap(),
        Value::List(List::Double(vec![
            1.0,
            300.0,
            -5.0,
            1_099_511_627_776.0,
            0.5
        ]))
    );
    assert_eq!(
        read(&[Num::I32(1), Num::F32(2.5)]).unwrap(),
        Value::List(List::Double(vec![1.0, 2.5]))
    );
    assert_eq!(
        read(&[Num::F32(1.5), Num::F32(2.0)]).unwrap(),
        Value::List(List::Float(vec![1.5, 2.0]))
    );
    assert!(read(&[Num::I32(1), Num::Str]).is_err());
    assert_eq!(read(&[]).unwrap(), Value::List(List::End));

    let json: Value = serde_json::from_str("[1, -2, 2.5]").unwrap();
    assert_eq!(json, Value::List(List::Double(vec![1.0, -2.0, 2.5])));
    let json: Value = serde_json::from_str("[1, -2]").unwrap();
    assert_eq!(json, Value::List(List::Long(vec![1, -2])));
}

#[test]
fn buffered_lists_mix_empty_and_filled_byte_arrays() {
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Flat {
        id: i32,
        #[serde(flatten)]
        rest: Compound,
    }
    for arrays in [vec![vec![], vec![1]], vec![vec![1], vec![], vec![200, 2]]] {
        let doc = Flat {
            id: 1,
            rest: compound! { "v" => List::ByteArray(arrays) },
        };
        for encoding in ENCODINGS {
            let bytes = nbt::serde::to_vec(&doc, encoding).unwrap();
            let back: Flat = nbt::serde::from_slice(&bytes, encoding).unwrap();
            assert_eq!(back, doc);
        }
    }
}

#[test]
fn lists_widen_mixed_numbers_like_values() {
    for json in ["[1, 1.5, -1]", "[1, 2]", "[[], [1]]", "[]", "[1.5]"] {
        let list: List = serde_json::from_str(json).unwrap();
        let value: Value = serde_json::from_str(json).unwrap();
        assert_eq!(Value::List(list), value, "{json}");
    }
}

#[test]
fn compounds_read_text_keys_from_strict_formats() {
    use serde::de::value::{Error, MapDeserializer};
    use serde::de::{Error as _, IntoDeserializer, Visitor};

    struct TextKey(&'static str);

    impl IntoDeserializer<'_, Error> for TextKey {
        type Deserializer = Self;

        fn into_deserializer(self) -> Self {
            self
        }
    }

    impl<'de> serde::Deserializer<'de> for TextKey {
        type Error = Error;

        fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            visitor.visit_str(self.0)
        }

        fn deserialize_bytes<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
            Err(Error::custom("expected bytes, found text"))
        }

        fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            self.deserialize_bytes(visitor)
        }

        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string option unit
            unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier
            ignored_any
        }
    }

    let entries = MapDeserializer::<_, Error>::new([(TextKey("a"), 1i32)].into_iter());
    let map = Compound::deserialize(entries).unwrap();
    assert_eq!(map, compound! { "a" => 1 });
}

#[test]
fn buffered_strings_that_are_not_utf8_become_byte_arrays() {
    #[derive(Deserialize)]
    struct Flat {
        #[serde(flatten)]
        rest: Compound,
    }
    let doc = compound! { "s" => Value::String(vec![b'x', 0xFF].into()) };
    for encoding in ENCODINGS {
        let bytes = nbt::to_vec(&doc, encoding).unwrap();
        let back: Flat = nbt::serde::from_slice(&bytes, encoding).unwrap();
        assert_eq!(
            back.rest.get("s"),
            Some(&Value::ByteArray(vec![b'x', 0xFF]))
        );
    }
}
