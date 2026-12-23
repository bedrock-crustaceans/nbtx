use nbt::{DecodeOptions, EncodeOptions, Encoding, ErrorKind, List, Value, compound};

const ENCODINGS: [Encoding; 4] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
    Encoding::NetworkBigEndian,
];

fn documents() -> [Value; 3] {
    [
        Value::Compound(compound! {
            "name" => "caf\u{e9}\0",
            "list" => List::from(vec![1i32, 2, 3]),
            "nested" => compound! { "a" => 1i8 },
        }),
        Value::Compound(compound! {}),
        Value::Long(7),
    ]
}

fn nested(depth: usize) -> Value {
    (0..depth).fold(Value::Compound(compound! {}), |inner, _| {
        Value::Compound(compound! { "before" => 1i32, "a" => inner })
    })
}

macro_rules! consecutive {
    ($name:ident, $($api:ident)::+) => {
        mod $name {
            use super::*;
            use $($api)::+::{
                append_to_vec, append_to_vec_with, take_from_slice, take_from_slice_with, to_vec,
            };

            #[test]
            fn appends_the_same_bytes_as_to_vec() {
                for encoding in ENCODINGS {
                    let mut out = vec![0xAA, 0xBB, 0xCC];
                    let mut expected = out.clone();
                    for document in documents() {
                        append_to_vec(&mut out, &document, encoding).unwrap();
                        expected.extend(to_vec(&document, encoding).unwrap());
                    }
                    assert_eq!(out, expected, "{encoding:?}");
                }
            }

            #[test]
            fn failed_append_keeps_the_buffer() {
                let options = EncodeOptions::new().with_max_depth(4);
                for encoding in ENCODINGS {
                    let mut out = vec![1, 2, 3];
                    let err = append_to_vec_with(&mut out, &nested(8), encoding, &options)
                        .unwrap_err();
                    assert!(matches!(err.kind(), ErrorKind::MaxDepthExceeded { .. }));
                    assert_eq!(out, [1, 2, 3], "{encoding:?}");
                }
            }

            #[test]
            fn takes_documents_until_other_data() {
                for encoding in ENCODINGS {
                    let mut stream = Vec::new();
                    for document in documents() {
                        append_to_vec(&mut stream, &document, encoding).unwrap();
                    }
                    stream.extend([0xAA, 0xBB]);

                    let mut input = stream.as_slice();
                    for document in documents() {
                        let value: Value = take_from_slice(&mut input, encoding).unwrap();
                        assert_eq!(value, document, "{encoding:?}");
                    }
                    assert_eq!(input, [0xAA, 0xBB], "{encoding:?}");
                }
            }

            #[test]
            fn failed_take_keeps_the_input() {
                for encoding in ENCODINGS {
                    let bytes = to_vec(&documents()[0], encoding).unwrap();
                    for len in 0..bytes.len() {
                        let mut input = &bytes[..len];
                        assert!(take_from_slice::<Value>(&mut input, encoding).is_err());
                        assert_eq!(input, &bytes[..len], "{encoding:?}");
                    }
                }
            }

            #[test]
            fn max_bytes_applies_to_each_document() {
                let one = to_vec(&Value::Long(7), Encoding::BigEndian).unwrap();
                let stream = one.repeat(3);
                let mut input = stream.as_slice();
                let exact = DecodeOptions::new().with_max_bytes(one.len());
                for _ in 0..3 {
                    let value: Value =
                        take_from_slice_with(&mut input, Encoding::BigEndian, &exact).unwrap();
                    assert_eq!(value, Value::Long(7));
                }
                assert!(input.is_empty());

                let mut input = stream.as_slice();
                let short = DecodeOptions::new().with_max_bytes(one.len() - 1);
                let err = take_from_slice_with::<Value>(&mut input, Encoding::BigEndian, &short)
                    .unwrap_err();
                assert!(matches!(err.kind(), ErrorKind::MaxBytesExceeded { .. }));
                assert_eq!(input, stream);
            }
        }
    };
}

consecutive!(values, nbt);
#[cfg(feature = "facet")]
consecutive!(facet, nbt::facet);
#[cfg(feature = "serde")]
consecutive!(serde, nbt::serde);

#[cfg(feature = "serde")]
#[test]
fn taken_strings_borrow_from_the_input() {
    let stream = nbt::to_vec(&Value::String("two".into()), Encoding::LittleEndian)
        .unwrap()
        .repeat(2);
    let mut input = stream.as_slice();
    let first: &str = nbt::serde::take_from_slice(&mut input, Encoding::LittleEndian).unwrap();
    let second: &str = nbt::serde::take_from_slice(&mut input, Encoding::LittleEndian).unwrap();
    assert_eq!((first, second), ("two", "two"));
    assert!(stream.as_ptr_range().contains(&first.as_ptr()));
}
