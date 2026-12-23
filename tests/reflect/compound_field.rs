use facet::Facet;
use nbt::{Compound, Encoding, List, Value, compound};

#[derive(Facet, Debug, PartialEq)]
struct Entity {
    id: String,
    data: Compound,
    tags: List,
    extra: Option<Compound>,
}

fn sample() -> Entity {
    Entity {
        id: "minecraft:pig".into(),
        data: compound! {
            "health" => 10.0f32,
            "nested" => compound! { "a" => 1i32, "b" => "x" },
            "list" => List::from(vec![1i64, 2]),
        },
        tags: List::from(vec!["a", "b"]),
        extra: Some(Compound::new()),
    }
}

#[test]
fn compound_field_roundtrips_in_every_encoding() {
    for encoding in [
        Encoding::BigEndian,
        Encoding::LittleEndian,
        Encoding::NetworkLittleEndian,
    ] {
        let bytes = nbt::facet::to_vec(&sample(), encoding).unwrap();
        let back: Entity = nbt::facet::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back, sample());

        let as_value: Value = nbt::from_slice(&bytes, encoding).unwrap();
        assert_eq!(as_value.get("data"), Some(&Value::from(sample().data)));
    }
}

#[test]
fn compound_field_keeps_key_order() {
    let bytes = nbt::facet::to_vec(&sample(), Encoding::LittleEndian).unwrap();
    let back: Entity = nbt::facet::from_slice(&bytes, Encoding::LittleEndian).unwrap();
    let keys: Vec<_> = back.data.keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["health", "nested", "list"]);
}

#[test]
fn compound_field_through_value() {
    let value = nbt::facet::to_value(&sample()).unwrap();
    assert_eq!(
        value.get("data").and_then(|d| d.get("health")),
        Some(&Value::Float(10.0))
    );
    let back: Entity = nbt::facet::from_value(value).unwrap();
    assert_eq!(back, sample());
}

#[cfg(feature = "snbt")]
#[test]
fn compound_field_through_snbt() {
    let text = nbt::facet::snbt::to_string(&sample()).unwrap();
    let back: Entity = nbt::facet::snbt::from_str(&text).unwrap();
    assert_eq!(back, sample());
}

#[test]
fn compound_field_rejects_other_tags() {
    let value = Value::from(compound! {
        "id" => "x",
        "data" => 1i32,
        "tags" => List::End,
    });
    let bytes = nbt::to_vec(&value, Encoding::BigEndian).unwrap();
    let err = nbt::facet::from_slice::<Entity>(&bytes, Encoding::BigEndian).unwrap_err();
    assert!(
        matches!(err.kind(), nbt::ErrorKind::UnexpectedType { .. }),
        "{err:?}"
    );
    assert!(err.offset().is_some());
}

#[test]
fn none_root_is_a_lone_end_tag() {
    for encoding in [
        Encoding::BigEndian,
        Encoding::LittleEndian,
        Encoding::NetworkLittleEndian,
    ] {
        let bytes = nbt::to_vec(&None::<Compound>, encoding).unwrap();
        assert_eq!(bytes, [0]);
        let back: Option<Compound> = nbt::from_slice(&bytes, encoding).unwrap();
        assert_eq!(back, None);
        let err = nbt::from_slice::<Compound>(&bytes, encoding).unwrap_err();
        assert!(matches!(err.kind(), nbt::ErrorKind::UnexpectedEndTag));
    }
}
