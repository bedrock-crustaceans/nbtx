#![no_main]

use std::io::Cursor;
use libfuzzer_sys::fuzz_target;
use nbt::BigEndian;

fuzz_target!(|data: &[u8]| {
    let mut reader = Cursor::new(data);

    let val: nbt::Value = nbt::from_bytes::<BigEndian, _>(&mut reader).unwrap();
});
