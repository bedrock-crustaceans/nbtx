#[cfg(feature = "facet")]
use facet::Facet;
use nbt::{Compound, Encoding, Named, compound, from_slice, to_vec};
#[cfg(feature = "facet")]
use nbt::{Value, from_reader};

const NBE: Encoding = Encoding::NetworkBigEndian;

#[cfg(feature = "facet")]
#[derive(Facet, Debug, PartialEq)]
struct Item {
    id: String,
    count: i8,
}

#[test]
fn the_root_has_no_name() {
    let doc = compound! { "a" => 1 };
    let bytes = to_vec(&doc, NBE).unwrap();
    assert_eq!(bytes, [10, 3, 0, 1, b'a', 0, 0, 0, 1, 0]);
    assert_eq!(from_slice::<Compound>(&bytes, NBE).unwrap(), doc);

    let be = to_vec(&doc, Encoding::BigEndian).unwrap();
    assert_eq!(be[..1], bytes[..1]);
    assert_eq!(be[3..], bytes[1..]);
}

#[test]
fn a_named_root_loses_its_name() {
    let named = Named::new("ignored", compound! { "a" => 1 });
    let bytes = to_vec(&named, NBE).unwrap();
    assert_eq!(bytes, to_vec(&named.value, NBE).unwrap());
    let back: Named<Compound> = from_slice(&bytes, NBE).unwrap();
    assert_eq!(back, Named::new("", named.value.clone()));
    let back: Option<Named<Compound>> = from_slice(&bytes, NBE).unwrap();
    assert_eq!(back, Some(Named::new("", named.value)));
}

#[cfg(feature = "facet")]
#[test]
fn values_structs_and_absent_roots_round_trip() {
    assert_eq!(to_vec(&Option::<Compound>::None, NBE).unwrap(), [0]);
    assert_eq!(from_slice::<Option<Compound>>(&[0], NBE).unwrap(), None);

    let item = Item {
        id: "minecraft:stone\0é".into(),
        count: 3,
    };
    let bytes = nbt::facet::to_vec(&item, NBE).unwrap();
    assert_eq!(nbt::facet::from_slice::<Item>(&bytes, NBE).unwrap(), item);
    let value: Value = from_slice(&bytes, NBE).unwrap();
    assert_eq!(value, nbt::facet::to_value(&item).unwrap());

    assert_eq!(
        to_vec(&Value::Int(-2), NBE).unwrap(),
        [3, 0xff, 0xff, 0xff, 0xfe]
    );

    let mut stream = to_vec(&Value::Int(1), NBE).unwrap();
    stream.extend(nbt::facet::to_vec(&item, NBE).unwrap());
    let mut input = stream.as_slice();
    assert_eq!(
        from_reader::<Value>(&mut input, NBE).ok(),
        Some(Value::Int(1))
    );
    assert_eq!(
        nbt::facet::from_reader::<Item>(&mut input, NBE).unwrap(),
        item
    );
    assert!(input.is_empty());
}
