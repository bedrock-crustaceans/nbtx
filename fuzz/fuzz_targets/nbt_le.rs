#![no_main]

use std::io::Cursor;
use libfuzzer_sys::fuzz_target;
use nbt::LittleEndian;

fuzz_target!(|data: &[u8]| {
    let mut reader = Cursor::new(data);

    let _: nbt::Value = nbt::from_bytes::<LittleEndian, _>(&mut reader).unwrap();
});
