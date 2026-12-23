#![no_main]

use libfuzzer_sys::fuzz_target;
use nbt::{DecodeOptions, Value};

fuzz_target!(|data: &str| {
    let allow = DecodeOptions::new().with_allow_duplicate_keys(true);
    let lenient = nbt::snbt::from_str_with::<Value>(data, &allow);
    let Ok(value) = nbt::snbt::from_str::<Value>(data) else {
        return;
    };
    assert_eq!(lenient.as_ref().ok(), Some(&value));
    let _ = value.to_string();
    let text = nbt::snbt::to_string(&value).expect("parsed value must print");
    let reparsed: Value = nbt::snbt::from_str(&text).expect("printed value must parse");
    assert_eq!(value, reparsed);
});
