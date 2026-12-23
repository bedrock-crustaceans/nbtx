#![cfg(any(feature = "facet", feature = "serde"))]

use nbt::{DecodeOptions, Encoding, ErrorKind};

const KEYS: u32 = 100_000;

fn many_keys() -> Vec<u8> {
    let mut out = vec![10, 0];
    for i in 0..KEYS {
        out.extend([1, 4]);
        out.extend(i.to_le_bytes());
        out.push(0);
    }
    out.push(0);
    out
}

fn over_budget<T>(result: nbt::Result<T>) -> bool {
    result.is_err_and(|e| matches!(e.kind(), ErrorKind::MaxMemoryExceeded { .. }))
}

#[cfg(feature = "facet")]
mod typed_facet {
    use std::collections::HashMap;

    use ::facet::Facet;
    use nbt::BString;

    use super::*;

    #[derive(Facet, Debug)]
    struct OnlyA {
        a: Option<i32>,
    }

    #[test]
    fn unknown_struct_keys_are_charged() {
        let bytes = many_keys();
        let tight = DecodeOptions::new().with_max_memory(2 << 20);
        let roomy = DecodeOptions::new().with_max_memory(16 << 20);
        let decode = |options| {
            nbt::facet::from_slice_with::<OnlyA>(&bytes, Encoding::NetworkLittleEndian, options)
        };
        assert!(over_budget(decode(&tight)));
        assert!(decode(&roomy).is_ok());
        let mut reader = bytes.as_slice();
        assert!(over_budget(nbt::facet::from_reader_with::<OnlyA>(
            &mut reader,
            Encoding::NetworkLittleEndian,
            &tight
        )));
    }

    #[test]
    fn map_keys_are_charged_for_their_copy() {
        let bytes = many_keys();
        let decode = |max_memory| {
            let options = DecodeOptions::new().with_max_memory(max_memory);
            nbt::facet::from_slice_with::<HashMap<BString, i8>>(
                &bytes,
                Encoding::NetworkLittleEndian,
                &options,
            )
        };
        assert!(over_budget(decode(8 << 20)));
        assert_eq!(decode(16 << 20).unwrap().len(), KEYS as usize);
    }
}

#[cfg(feature = "serde")]
mod typed_serde {
    use super::*;

    #[derive(::serde::Deserialize, Debug)]
    #[allow(dead_code)]
    struct OnlyA {
        a: Option<i32>,
    }

    #[test]
    fn unknown_struct_keys_are_charged() {
        let bytes = many_keys();
        let tight = DecodeOptions::new().with_max_memory(2 << 20);
        let roomy = DecodeOptions::new().with_max_memory(16 << 20);
        let decode = |options| {
            nbt::serde::from_slice_with::<OnlyA>(&bytes, Encoding::NetworkLittleEndian, options)
        };
        assert!(over_budget(decode(&tight)));
        assert!(decode(&roomy).is_ok());
        let mut reader = bytes.as_slice();
        assert!(over_budget(nbt::serde::from_reader_with::<OnlyA>(
            &mut reader,
            Encoding::NetworkLittleEndian,
            &tight
        )));
    }
}
