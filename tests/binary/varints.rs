use nbt::{Encoding, IntArray, LongArray, Value, from_reader, from_slice};

fn assert_same(bytes: &[u8]) {
    let slice = from_slice::<Value>(bytes, Encoding::NetworkLittleEndian);
    let mut rest = bytes;
    let reader = from_reader::<Value>(&mut rest, Encoding::NetworkLittleEndian);
    match (slice, reader) {
        (Ok(a), Ok(b)) => assert_eq!(a, b, "{bytes:02X?}"),
        (Err(a), Err(b)) => {
            assert_eq!(a.to_string(), b.to_string(), "{bytes:02X?}");
        }
        (a, b) => assert!(!rest.is_empty(), "{bytes:02X?}: {a:?} and {b:?}"),
    }
}

#[test]
fn slices_and_readers_agree_on_every_varint_shape() {
    for tag in [3u8, 4] {
        for len in 1..=11 {
            for fill in [0x80u8, 0x81, 0xFF] {
                for last in 0..=0xFFu8 {
                    let mut bytes = vec![tag, 0];
                    bytes.extend(std::iter::repeat_n(fill, len - 1));
                    bytes.push(last);
                    assert_same(&bytes);
                }
            }
        }
    }
}

#[test]
fn numeric_arrays_longer_than_one_chunk_round_trip() {
    let ints: Vec<i32> = (0..1000)
        .map(|i: i32| i.wrapping_mul(0x1357_9BDF))
        .collect();
    let longs: Vec<i64> = (0..1000)
        .map(|i: i64| i.wrapping_mul(0x0123_4567_89AB_CDEF))
        .collect();
    for len in [0, 1, 127, 128, 129, 255, 256, 257, 1000] {
        for encoding in [
            Encoding::BigEndian,
            Encoding::LittleEndian,
            Encoding::NetworkLittleEndian,
        ] {
            let int = Value::from(IntArray(ints[..len].to_vec()));
            let long = Value::from(LongArray(longs[..len].to_vec()));
            for value in [int, long] {
                let bytes = nbt::to_vec(&value, encoding).unwrap();
                assert_eq!(from_slice::<Value>(&bytes, encoding).unwrap(), value);
            }
        }
    }
    let bytes = nbt::to_vec(&Value::from(IntArray(ints.clone())), Encoding::BigEndian).unwrap();
    let expected: Vec<u8> = ints.iter().flat_map(|i| i.to_be_bytes()).collect();
    assert_eq!(bytes[7..], expected);
}
