use std::io::Read;
use std::path::PathBuf;

pub const FILES: [&str; 7] = [
    "hello_world.nbt",
    "simple_player.dat",
    "bigtest.nbt",
    "inttest1023.nbt",
    "complex_player.dat",
    "level.dat",
    "hypixel.nbt",
];

pub struct Input {
    pub name: &'static str,
    pub bytes: Vec<u8>,
    pub root_keys: usize,
}

pub fn load(name: &'static str) -> Input {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data")
        .join(name);
    let raw = std::fs::read(&path).unwrap();
    let bytes = if raw.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&raw[..])
            .read_to_end(&mut out)
            .unwrap();
        out
    } else {
        raw
    };
    let root: nbt::Named<nbt::Compound> =
        nbt::from_slice(&bytes, nbt::Encoding::BigEndian).unwrap();
    Input {
        name,
        bytes,
        root_keys: root.value.len(),
    }
}

pub fn inputs() -> Vec<Input> {
    FILES.iter().map(|name| load(name)).collect()
}

pub fn agrees<T: PartialEq + std::fmt::Debug>(
    group: &str,
    crate_name: &str,
    file: &str,
    expected: T,
    actual: Result<T, String>,
) -> bool {
    match actual {
        Ok(actual) if actual == expected => true,
        Ok(actual) => {
            eprintln!("skip {group}/{file}/{crate_name}: expected {expected:?}, got {actual:?}");
            false
        }
        Err(error) => {
            eprintln!("skip {group}/{file}/{crate_name}: {error}");
            false
        }
    }
}

pub fn attempt<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err("panicked".to_owned()))
}

pub fn text<E: std::fmt::Display>(error: E) -> String {
    error.to_string()
}

pub mod codecs;
