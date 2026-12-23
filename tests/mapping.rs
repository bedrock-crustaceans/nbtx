use nbt::{ByteArray, IntArray, LongArray, Tag, Value};

#[cfg(feature = "facet")]
fn via_facet<T: for<'a> facet::Facet<'a> + PartialEq + std::fmt::Debug>(
    value: &T,
    expected: &Value,
) {
    let name = std::any::type_name::<T>();
    assert_eq!(
        &nbt::facet::to_value(value).unwrap(),
        expected,
        "facet: {name}"
    );
    assert_eq!(
        &nbt::facet::from_value::<T>(expected.clone()).unwrap(),
        value,
        "facet: {name}"
    );
}

#[cfg(feature = "serde")]
fn via_serde<T>(value: &T, expected: &Value)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let name = std::any::type_name::<T>();
    assert_eq!(
        &nbt::serde::to_value(value).unwrap(),
        expected,
        "serde: {name}"
    );
    assert_eq!(
        &nbt::serde::from_value::<T>(expected.clone()).unwrap(),
        value,
        "serde: {name}"
    );
}

macro_rules! agree {
    ($($value:expr => $tag:ident $(of $elem:ident)?),+ $(,)?) => {$(
        let value = $value;
        let expected = Value::from(value.clone());
        assert_eq!(expected.tag(), Tag::$tag, "{}", stringify!($value));
        $(assert_eq!(
            expected.as_list().map(nbt::List::element_tag),
            Some(Tag::$elem),
            "{}",
            stringify!($value)
        );)?
        #[cfg(feature = "facet")]
        via_facet(&value, &expected);
        #[cfg(feature = "serde")]
        via_serde(&value, &expected);
    )+};
}

#[test]
fn every_api_maps_a_type_to_the_same_tag() {
    agree! {
        vec![1i8, -1] => List of Byte,
        vec![1i16, -1] => List of Short,
        vec![1i32, -1] => List of Int,
        vec![1i64, -1] => List of Long,
        vec![1.5f32] => List of Float,
        vec![1.5f64] => List of Double,
        [1i32, 2] => List of Int,
        vec![String::from("a")] => List of String,
        vec![vec![1u8, 255]] => List of ByteArray,
        vec![IntArray(vec![1])] => List of IntArray,
        vec![1u8, 255] => ByteArray,
        [1u8, 255] => ByteArray,
        ByteArray(vec![1, 255]) => ByteArray,
        IntArray(vec![1, -1]) => IntArray,
        LongArray(vec![1, -1]) => LongArray,
    }
}

#[test]
fn a_value_equals_what_it_was_converted_from() {
    assert_eq!(Value::from(vec![1i8, -1]), vec![1i8, -1]);
    assert_eq!(Value::from(vec![1i32, 2]), vec![1i32, 2]);
    assert_eq!(Value::from(vec![1i64, 2]), &[1i64, 2][..]);
    assert_eq!(Value::from(vec![1.5f64]), vec![1.5f64]);
    assert_eq!(Value::from(vec![1u8, 255]), vec![1u8, 255]);
    assert_eq!(Value::from(ByteArray(vec![1])), ByteArray(vec![1]));
    assert_eq!(Value::from(IntArray(vec![1])), IntArray(vec![1]));
    assert_eq!(Value::from(LongArray(vec![1])), LongArray(vec![1]));
    assert_ne!(Value::from(IntArray(vec![1])), vec![1i32]);
    assert_ne!(Value::from(vec![1i32]), IntArray(vec![1]));
}
