mod api;
mod borrowing;
mod buffered;
mod byte_arrays;
mod duplicate_keys;
mod errors;
mod mapping;
mod parity;
mod stack;
mod value;
mod value_ref;

use nbt::Encoding;

pub const ENCODINGS: [Encoding; 4] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
    Encoding::NetworkBigEndian,
];

pub fn from_value<T>(value: nbt::Value) -> Result<T, nbt::Error>
where
    T: serde::de::DeserializeOwned + std::fmt::Debug,
{
    let borrowed = format!("{:?}", nbt::serde::from_value_ref::<T>(&value));
    let owned = nbt::serde::from_value::<T>(value);
    assert_eq!(
        borrowed,
        format!("{owned:?}"),
        "from_value_ref disagrees with from_value"
    );
    owned
}
