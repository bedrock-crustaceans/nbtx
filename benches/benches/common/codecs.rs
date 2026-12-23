use super::{Input, text};
use nbt::{Compound, Encoding, Named};

pub trait Codec {
    type Value;
    type Out: AsRef<[u8]>;
    const NAME: &'static str;
    fn decode(bytes: &[u8]) -> Result<Self::Value, String>;
    fn verify(value: &Self::Value, input: &Input) -> Result<(), String>;
    fn encode(value: &Self::Value) -> Result<Self::Out, String>;
}

fn expect_keys(actual: usize, input: &Input) -> Result<(), String> {
    if actual == input.root_keys {
        Ok(())
    } else {
        Err(format!("{actual} root keys, expected {}", input.root_keys))
    }
}

fn expect_len(actual: usize, input: &Input) -> Result<(), String> {
    if actual == input.bytes.len() {
        Ok(())
    } else {
        Err(format!("{actual} bytes, expected {}", input.bytes.len()))
    }
}

pub struct Nbt;

impl Codec for Nbt {
    type Value = Named<Compound>;
    type Out = Vec<u8>;
    const NAME: &'static str = "nbt";

    fn decode(bytes: &[u8]) -> Result<Self::Value, String> {
        nbt::from_slice(bytes, Encoding::BigEndian).map_err(text)
    }

    fn verify(value: &Self::Value, input: &Input) -> Result<(), String> {
        expect_keys(value.value.len(), input)
    }

    fn encode(value: &Self::Value) -> Result<Self::Out, String> {
        nbt::to_vec(value, Encoding::BigEndian).map_err(text)
    }
}

pub struct FastNbt;

impl Codec for FastNbt {
    type Value = fastnbt::Value;
    type Out = Vec<u8>;
    const NAME: &'static str = "fastnbt";

    fn decode(bytes: &[u8]) -> Result<Self::Value, String> {
        fastnbt::from_bytes(bytes).map_err(text)
    }

    fn verify(value: &Self::Value, input: &Input) -> Result<(), String> {
        match value {
            fastnbt::Value::Compound(map) => expect_keys(map.len(), input),
            _ => Err("root is not a compound".to_owned()),
        }
    }

    fn encode(value: &Self::Value) -> Result<Self::Out, String> {
        fastnbt::to_bytes(value).map_err(text)
    }
}

pub struct Valence;

impl Codec for Valence {
    type Value = (valence_nbt::Compound, String);
    type Out = Vec<u8>;
    const NAME: &'static str = "valence_nbt";

    fn decode(bytes: &[u8]) -> Result<Self::Value, String> {
        valence_nbt::from_binary::<String>(&mut &bytes[..]).map_err(text)
    }

    fn verify(value: &Self::Value, input: &Input) -> Result<(), String> {
        expect_keys(value.0.len(), input)
    }

    fn encode(value: &Self::Value) -> Result<Self::Out, String> {
        let mut out = Vec::new();
        valence_nbt::to_binary(&value.0, &mut out, &value.1).map_err(text)?;
        Ok(out)
    }
}

pub struct Hematite;

impl Codec for Hematite {
    type Value = hematite::Blob;
    type Out = Vec<u8>;
    const NAME: &'static str = "hematite_nbt";

    fn decode(bytes: &[u8]) -> Result<Self::Value, String> {
        hematite::Blob::from_reader(&mut &bytes[..]).map_err(text)
    }

    fn verify(value: &Self::Value, input: &Input) -> Result<(), String> {
        expect_len(value.len_bytes(), input)
    }

    fn encode(value: &Self::Value) -> Result<Self::Out, String> {
        let mut out = Vec::new();
        value.to_writer(&mut out).map_err(text)?;
        Ok(out)
    }
}

pub struct Quartz;

impl Codec for Quartz {
    type Value = (quartz_nbt::NbtCompound, String);
    type Out = Vec<u8>;
    const NAME: &'static str = "quartz_nbt";

    fn decode(bytes: &[u8]) -> Result<Self::Value, String> {
        quartz_nbt::io::read_nbt(&mut &bytes[..], quartz_nbt::io::Flavor::Uncompressed)
            .map_err(text)
    }

    fn verify(value: &Self::Value, input: &Input) -> Result<(), String> {
        expect_keys(value.0.len(), input)
    }

    fn encode(value: &Self::Value) -> Result<Self::Out, String> {
        let mut out = Vec::new();
        quartz_nbt::io::write_nbt(
            &mut out,
            Some(&value.1),
            &value.0,
            quartz_nbt::io::Flavor::Uncompressed,
        )
        .map_err(text)?;
        Ok(out)
    }
}

pub struct Crab;

impl Codec for Crab {
    type Value = crab_nbt::Nbt;
    type Out = bytes::Bytes;
    const NAME: &'static str = "crab_nbt";

    fn decode(bytes: &[u8]) -> Result<Self::Value, String> {
        crab_nbt::Nbt::read(&mut &bytes[..]).map_err(text)
    }

    fn verify(value: &Self::Value, input: &Input) -> Result<(), String> {
        expect_keys(value.root_tag.child_tags.len(), input)
    }

    fn encode(value: &Self::Value) -> Result<Self::Out, String> {
        Ok(value.write())
    }
}

pub struct Graphite;

impl Codec for Graphite {
    type Value = graphite_binary::nbt::NBT;
    type Out = Vec<u8>;
    const NAME: &'static str = "graphite_binary";

    fn decode(bytes: &[u8]) -> Result<Self::Value, String> {
        graphite_binary::nbt::decode::read(&mut &bytes[..]).map_err(text)
    }

    fn verify(value: &Self::Value, input: &Input) -> Result<(), String> {
        expect_len(graphite_binary::nbt::encode::write(value).len(), input)
    }

    fn encode(value: &Self::Value) -> Result<Self::Out, String> {
        Ok(graphite_binary::nbt::encode::write(value))
    }
}

#[cfg(feature = "nightly")]
pub struct SimdNbtOwned;

#[cfg(feature = "nightly")]
impl Codec for SimdNbtOwned {
    type Value = simdnbt::owned::Nbt;
    type Out = Vec<u8>;
    const NAME: &'static str = "simdnbt_owned";

    fn decode(bytes: &[u8]) -> Result<Self::Value, String> {
        simdnbt::owned::read(&mut std::io::Cursor::new(bytes)).map_err(text)
    }

    fn verify(value: &Self::Value, input: &Input) -> Result<(), String> {
        match value {
            simdnbt::owned::Nbt::Some(base) => expect_keys(base.len(), input),
            simdnbt::owned::Nbt::None => Err("empty document".to_owned()),
        }
    }

    fn encode(value: &Self::Value) -> Result<Self::Out, String> {
        let mut out = Vec::new();
        value.write(&mut out);
        Ok(out)
    }
}

#[cfg(feature = "nightly")]
pub struct Azalea;

#[cfg(feature = "nightly")]
impl Codec for Azalea {
    type Value = azalea_nbt::Nbt;
    type Out = Vec<u8>;
    const NAME: &'static str = "azalea_nbt";

    fn decode(bytes: &[u8]) -> Result<Self::Value, String> {
        azalea_nbt::Nbt::read(&mut std::io::Cursor::new(bytes)).map_err(text)
    }

    fn verify(value: &Self::Value, input: &Input) -> Result<(), String> {
        match value {
            azalea_nbt::Nbt::Compound(wrapper) => match wrapper.iter().next() {
                Some((_, azalea_nbt::Nbt::Compound(root))) if wrapper.iter().count() == 1 => {
                    expect_keys(root.iter().count(), input)
                }
                _ => Err("root wrapper is not a single compound".to_owned()),
            },
            _ => Err("root is not a compound".to_owned()),
        }
    }

    fn encode(value: &Self::Value) -> Result<Self::Out, String> {
        let mut out = Vec::new();
        value.write(&mut out);
        Ok(out)
    }
}
