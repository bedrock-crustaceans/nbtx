use facet::Facet;
use nbt::Encoding;

#[test]
fn generic_code_can_encode_a_local_value() {
    fn round_trip<T: Facet<'static>>(bytes: &[u8]) -> (Vec<u8>, String) {
        let value: T = nbt::facet::from_slice(bytes, Encoding::LittleEndian).unwrap();
        nbt::facet::to_value(&value).unwrap();
        (
            nbt::facet::to_vec(&value, Encoding::LittleEndian).unwrap(),
            nbt::facet::snbt::to_string(&value).unwrap(),
        )
    }

    let bytes = nbt::facet::to_vec("hi", Encoding::LittleEndian).unwrap();
    assert_eq!(round_trip::<String>(&bytes), (bytes, "hi".to_owned()));
}
