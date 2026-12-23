use crate::{Tag, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum IntKind {
    Byte,
    Short,
    Int,
    Long,
}

impl IntKind {
    fn bits(self) -> u32 {
        match self {
            IntKind::Byte => 8,
            IntKind::Short => 16,
            IntKind::Int => 32,
            IntKind::Long => 64,
        }
    }

    pub(super) fn tag(self) -> Tag {
        match self {
            IntKind::Byte => Tag::Byte,
            IntKind::Short => Tag::Short,
            IntKind::Int => Tag::Int,
            IntKind::Long => Tag::Long,
        }
    }

    fn value(self, v: i64) -> Value {
        match self {
            IntKind::Byte => Value::Byte(v as i8),
            IntKind::Short => Value::Short(v as i16),
            IntKind::Int => Value::Int(v as i32),
            IntKind::Long => Value::Long(v),
        }
    }
}

#[derive(Clone, Copy)]
enum FloatKind {
    Float,
    Double,
}

pub(super) enum Number {
    Int {
        kind: IntKind,
        explicit: bool,
        value: i64,
    },
    Float(f32),
    Double(f64),
}

impl Number {
    pub(super) fn tag(&self) -> Tag {
        match self {
            Number::Int { kind, .. } => kind.tag(),
            Number::Float(_) => Tag::Float,
            Number::Double(_) => Tag::Double,
        }
    }

    pub(super) fn into_value(self) -> Value {
        match self {
            Number::Int { kind, value, .. } => kind.value(value),
            Number::Float(v) => Value::Float(v),
            Number::Double(v) => Value::Double(v),
        }
    }
}

#[derive(Default)]
struct Suffix {
    int: Option<IntKind>,
    float: Option<FloatKind>,
    unsigned: Option<bool>,
}

impl Suffix {
    fn parse(s: &str) -> Result<Self, &'static str> {
        let int = |c: u8| match c.to_ascii_lowercase() {
            b'b' => Some(IntKind::Byte),
            b's' => Some(IntKind::Short),
            b'i' => Some(IntKind::Int),
            b'l' => Some(IntKind::Long),
            _ => None,
        };
        let suffix = match *s.as_bytes() {
            [] => Suffix::default(),
            [c] => match c.to_ascii_lowercase() {
                b'f' => Suffix {
                    float: Some(FloatKind::Float),
                    ..Suffix::default()
                },
                b'd' => Suffix {
                    float: Some(FloatKind::Double),
                    ..Suffix::default()
                },
                _ => Suffix {
                    int: Some(int(c).ok_or("unknown suffix")?),
                    ..Suffix::default()
                },
            },
            [sign, c] => Suffix {
                unsigned: Some(match sign.to_ascii_lowercase() {
                    b's' => false,
                    b'u' => true,
                    _ => return Err("unknown suffix"),
                }),
                int: Some(int(c).ok_or("unknown suffix")?),
                float: None,
            },
            _ => return Err("unknown suffix"),
        };
        Ok(suffix)
    }
}

pub(super) fn is_numeric(token: &str) -> bool {
    matches!(
        token.as_bytes().first(),
        Some(b'0'..=b'9' | b'+' | b'-' | b'.')
    )
}

fn digits(s: &str, radix: u32) -> usize {
    s.bytes()
        .take_while(|&b| b == b'_' || char::from(b).is_digit(radix))
        .count()
}

fn check_underscores(group: &str) -> Result<(), &'static str> {
    if group.starts_with('_') || group.ends_with('_') {
        return Err("underscores must sit between digits");
    }
    Ok(())
}

pub(super) fn parse(token: &str, default: IntKind) -> Result<Number, &'static str> {
    let (negative, body) = match token.as_bytes().first() {
        Some(b'-') => (true, &token[1..]),
        Some(b'+') => (false, &token[1..]),
        _ => (false, token),
    };
    let (radix, rest) = match body.as_bytes() {
        [b'0', b'x' | b'X', ..] => (16, &body[2..]),
        [b'0', b'b' | b'B', b'0' | b'1' | b'_', ..] => (2, &body[2..]),
        _ => (10, body),
    };
    let int_len = digits(rest, radix);
    let int_part = &rest[..int_len];
    let mut end = int_len;
    let mut fraction = None;
    let mut exponent = None;
    if radix == 10 {
        if rest[end..].starts_with('.') {
            let n = digits(&rest[end + 1..], 10);
            fraction = Some(&rest[end + 1..end + 1 + n]);
            end += 1 + n;
        }
        if rest[end..].starts_with(['e', 'E']) {
            let sign = usize::from(rest[end + 1..].starts_with(['+', '-']));
            let n = digits(&rest[end + 1 + sign..], 10);
            if n > 0 {
                exponent = Some(&rest[end + 1 + sign..end + 1 + sign + n]);
                end += 1 + sign + n;
            }
        }
    }
    if int_part.is_empty() && fraction.is_none_or(str::is_empty) {
        return Err("missing digits");
    }
    let suffix = Suffix::parse(&rest[end..])?;
    for group in [Some(int_part), fraction, exponent].into_iter().flatten() {
        check_underscores(group)?;
    }

    if fraction.is_some() || exponent.is_some() || suffix.float.is_some() {
        if radix != 10 {
            return Err("hexadecimal and binary numbers must be integers");
        }
        if suffix.int.is_some() {
            return Err("integer suffix on a fractional number");
        }
        let text = token[..token.len() - (rest.len() - end)].replace('_', "");
        return float(&text, suffix.float.unwrap_or(FloatKind::Double));
    }

    if radix == 10 && int_part.len() > 1 && int_part.starts_with('0') {
        return Err("decimal integers cannot start with 0");
    }
    let mut magnitude = 0u64;
    for b in int_part.bytes().filter(|&b| b != b'_') {
        let digit = u64::from(char::from(b).to_digit(radix).unwrap_or(0));
        magnitude = magnitude
            .checked_mul(u64::from(radix))
            .and_then(|m| m.checked_add(digit))
            .ok_or("out of range")?;
    }
    let kind = suffix.int.unwrap_or(default);
    let bits = kind.bits();
    let value = if suffix.unsigned.unwrap_or(radix != 10) {
        if negative {
            return Err("unsigned numbers cannot be negative");
        }
        if bits < 64 && magnitude >> bits != 0 {
            return Err(out_of_range(kind));
        }
        ((magnitude << (64 - bits)) as i64) >> (64 - bits)
    } else {
        let min_magnitude = 1u64 << (bits - 1);
        if magnitude > min_magnitude || (magnitude == min_magnitude && !negative) {
            return Err(out_of_range(kind));
        }
        if negative {
            0u64.wrapping_sub(magnitude) as i64
        } else {
            magnitude as i64
        }
    };
    Ok(Number::Int {
        kind,
        explicit: suffix.int.is_some(),
        value,
    })
}

fn float(text: &str, kind: FloatKind) -> Result<Number, &'static str> {
    Ok(match kind {
        FloatKind::Float => {
            let v: f32 = text.parse().map_err(|_| "malformed number")?;
            if v.is_infinite() {
                return Err("out of range for Float");
            }
            Number::Float(v)
        }
        FloatKind::Double => {
            let v: f64 = text.parse().map_err(|_| "malformed number")?;
            if v.is_infinite() {
                return Err("out of range for Double");
            }
            Number::Double(v)
        }
    })
}

fn out_of_range(kind: IntKind) -> &'static str {
    match kind {
        IntKind::Byte => "out of range for Byte",
        IntKind::Short => "out of range for Short",
        IntKind::Int => "out of range for Int",
        IntKind::Long => "out of range for Long",
    }
}
