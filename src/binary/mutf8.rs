use std::borrow::Cow;

use crate::Error;
use crate::binary::io::MAX_STRING_LEN;
use crate::binary::io::string_too_long;

fn unchanged_from_wire(bytes: &[u8]) -> bool {
    bytes.iter().fold(0u8, |acc, &b| {
        acc | u8::from(matches!(b, 0xC0 | 0xC1 | 0xE0 | 0xED))
    }) == 0
        || std::str::from_utf8(bytes).is_ok()
}

fn unchanged_to_wire(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .fold(0u8, |acc, &b| acc | u8::from(b == 0) | u8::from(b >= 0xF0))
        == 0
}

#[inline]
pub(crate) fn from_wire(bytes: Cow<'_, [u8]>) -> Cow<'_, [u8]> {
    if unchanged_from_wire(&bytes) {
        return bytes;
    }
    from_modified(bytes)
}

#[cold]
fn from_modified(bytes: Cow<'_, [u8]>) -> Cow<'_, [u8]> {
    match decode(&bytes) {
        Some(s) => Cow::Owned(s.into_bytes()),
        None => bytes,
    }
}

pub(crate) fn put_str(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), Error> {
    let start = out.len();
    out.extend_from_slice(&[0, 0]);
    extend_wire(out, bytes);
    let len = out.len() - start - 2;
    let Ok(prefix) = u16::try_from(len) else {
        out.truncate(start);
        return Err(string_too_long(len, MAX_STRING_LEN));
    };
    out[start..start + 2].copy_from_slice(&prefix.to_be_bytes());
    Ok(())
}

fn extend_wire(out: &mut Vec<u8>, bytes: &[u8]) {
    if unchanged_to_wire(bytes) {
        out.extend_from_slice(bytes);
    } else {
        extend_converted(out, bytes);
    }
}

#[cold]
#[inline(never)]
fn extend_converted(out: &mut Vec<u8>, bytes: &[u8]) {
    let Ok(s) = std::str::from_utf8(bytes) else {
        out.extend_from_slice(bytes);
        return;
    };
    for c in s.chars() {
        match c {
            '\0' => out.extend([0xC0, 0x80]),
            c if c > '\u{FFFF}' => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    push_three_bytes(out, *unit);
                }
            }
            c => out.extend(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
}

fn push_three_bytes(out: &mut Vec<u8>, unit: u16) {
    out.extend([
        0xE0 | (unit >> 12) as u8,
        0x80 | ((unit >> 6) & 0x3F) as u8,
        0x80 | (unit & 0x3F) as u8,
    ]);
}

fn decode(bytes: &[u8]) -> Option<String> {
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            units.push(u16::from(b));
            i += 1;
        } else if b & 0xE0 == 0xC0 {
            let b1 = continuation(bytes, i + 1)?;
            units.push(((u16::from(b) & 0x1F) << 6) | b1);
            i += 2;
        } else if b & 0xF0 == 0xE0 {
            let b1 = continuation(bytes, i + 1)?;
            let b2 = continuation(bytes, i + 2)?;
            units.push(((u16::from(b) & 0x0F) << 12) | (b1 << 6) | b2);
            i += 3;
        } else if b & 0xF8 == 0xF0 {
            let c = std::str::from_utf8(bytes.get(i..i + 4)?)
                .ok()?
                .chars()
                .next()?;
            let mut pair = [0u16; 2];
            units.extend_from_slice(c.encode_utf16(&mut pair));
            i += 4;
        } else {
            return None;
        }
    }
    String::from_utf16(&units).ok()
}

fn continuation(bytes: &[u8], i: usize) -> Option<u16> {
    let b = *bytes.get(i)?;
    (b & 0xC0 == 0x80).then_some(u16::from(b & 0x3F))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded(bytes: &[u8]) -> Vec<u8> {
        match std::str::from_utf8(bytes) {
            Ok(_) => bytes.to_vec(),
            Err(_) => decode(bytes).map_or(bytes.to_vec(), String::into_bytes),
        }
    }

    fn encoded(bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        extend_converted(&mut out, bytes);
        out
    }

    #[test]
    fn the_scans_skip_only_strings_the_conversion_leaves_alone() {
        let alphabet = [
            0x00, 0x41, 0x7F, 0x80, 0x9F, 0xA0, 0xBF, 0xC0, 0xC1, 0xC2, 0xDF, 0xE0, 0xE1, 0xED,
            0xEE, 0xEF, 0xF0, 0xF4, 0xF5, 0xFF,
        ];
        let mut seed = 0x9E37_79B9_u32;
        for _ in 0..200_000 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let len = (seed % 7) as usize;
            let bytes: Vec<u8> = (0..len)
                .map(|i| alphabet[((seed >> (4 * i)) % alphabet.len() as u32) as usize])
                .collect();
            if unchanged_from_wire(&bytes) {
                assert_eq!(decoded(&bytes), bytes, "{bytes:02X?}");
            }
            if unchanged_to_wire(&bytes) {
                assert_eq!(encoded(&bytes), bytes, "{bytes:02X?}");
            }
            assert_eq!(from_wire(Cow::Borrowed(&bytes)), decoded(&bytes));
            let mut out = Vec::new();
            extend_wire(&mut out, &bytes);
            assert_eq!(out, encoded(&bytes));
        }
    }
}
