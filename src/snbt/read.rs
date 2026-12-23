use bstr::BString;

use super::number::{self, IntKind, Number};
use super::{bool_literal, is_bare_byte};
use crate::error::duplicate_key;
use crate::options::{Budget, Depth, ENTRY_OVERHEAD};
use crate::value::{discard, drop_iterative};
use crate::{Compound, DecodeOptions, Error, ErrorKind, List, Result, Tag, Value};

pub(crate) fn parse(input: &str, options: &DecodeOptions) -> Result<Value> {
    if input.len() > options.max_bytes() {
        return Err(Error::new(ErrorKind::MaxBytesExceeded {
            max: options.max_bytes(),
        }));
    }
    let mut parser = Parser {
        input,
        pos: 0,
        budget: Budget::new(options),
        depth: Depth::new(options.max_depth_or_default()),
    };
    let mut stack = Vec::new();
    let value = parser.value(&mut stack).inspect_err(|_| {
        drop_iterative(stack.drain(..).map(Frame::into_value).collect());
    })?;
    parser.skip_ws();
    if parser.pos < input.len() {
        discard(value);
        return Err(error_at(parser.pos, ErrorKind::TrailingData));
    }
    Ok(value)
}

enum Frame {
    Compound(Compound, BString),
    List { list: List, mixed: bool },
}

impl Frame {
    fn into_value(self) -> Value {
        match self {
            Frame::Compound(compound, _) => Value::Compound(compound),
            Frame::List { list, .. } => Value::List(list),
        }
    }
}

enum Array {
    Byte(Vec<u8>),
    Int(Vec<i32>),
    Long(Vec<i64>),
}

impl Array {
    fn element(&self) -> IntKind {
        match self {
            Array::Byte(_) => IntKind::Byte,
            Array::Int(_) => IntKind::Int,
            Array::Long(_) => IntKind::Long,
        }
    }

    fn element_size(&self) -> usize {
        match self {
            Array::Byte(_) => size_of::<u8>(),
            Array::Int(_) => size_of::<i32>(),
            Array::Long(_) => size_of::<i64>(),
        }
    }
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
    budget: Budget,
    depth: Depth,
}

impl<'a> Parser<'a> {
    fn unexpected(&self, expected: &'static str) -> Error {
        let kind = match self.input[self.pos..].chars().next() {
            Some(found) => ErrorKind::UnexpectedChar { found, expected },
            None => ErrorKind::UnexpectedEof,
        };
        error_at(self.pos, kind)
    }

    fn peek(&self) -> Option<u8> {
        self.input.as_bytes().get(self.pos).copied()
    }

    fn eat(&mut self, b: u8) -> bool {
        let found = self.peek() == Some(b);
        self.pos += usize::from(found);
        found
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b'\t'..=b'\r' | 0x1c..=b' ') {
                self.pos += 1;
            } else if b >= 0x80 {
                match self.input[self.pos..].chars().next() {
                    Some(c) if is_java_whitespace(c) => self.pos += c.len_utf8(),
                    _ => return,
                }
            } else {
                return;
            }
        }
    }

    fn charge(&mut self, values: usize) -> Result<()> {
        self.charge_bytes(values.saturating_mul(size_of::<Value>()))
    }

    fn charge_bytes(&mut self, bytes: usize) -> Result<()> {
        self.budget
            .charge(bytes)
            .map_err(|e| error_at(self.pos, e.into_kind()))
    }

    fn open(&mut self, close: u8) -> bool {
        self.pos += 1;
        self.skip_ws();
        self.eat(close)
    }

    fn next_or_close(&mut self, close: u8) -> Result<bool> {
        self.skip_ws();
        if self.eat(b',') {
            self.skip_ws();
            return Ok(self.eat(close));
        }
        if self.eat(close) {
            return Ok(true);
        }
        Err(self.unexpected(match close {
            b'}' => "`,` or `}`",
            b']' => "`,` or `]`",
            _ => "`,` or `)`",
        }))
    }

    fn enter(&self, level: usize) -> Result<()> {
        self.depth
            .enter(level)
            .map_err(|e| e.or_offset(self.pos as u64))
    }

    fn value(&mut self, stack: &mut Vec<Frame>) -> Result<Value> {
        loop {
            self.skip_ws();
            let mut value = match self.peek() {
                Some(b'{') => {
                    self.enter(stack.len())?;
                    if self.open(b'}') {
                        Value::Compound(Compound::new())
                    } else {
                        let compound = Compound::with_capacity(1);
                        let key = self.entry_key(&compound)?;
                        stack.push(Frame::Compound(compound, key));
                        continue;
                    }
                }
                Some(b'[') => {
                    if let Some(kind) = self.array_prefix() {
                        self.typed_array(kind)?
                    } else {
                        self.enter(stack.len())?;
                        if self.open(b']') {
                            Value::List(List::End)
                        } else {
                            stack.push(Frame::List {
                                list: List::End,
                                mixed: false,
                            });
                            continue;
                        }
                    }
                }
                _ => self.scalar(true)?,
            };
            loop {
                if let Err(e) = self.charge(self.cost(stack.last(), &value)) {
                    discard(value);
                    return Err(e);
                }
                let close = match stack.last_mut() {
                    None => return Ok(value),
                    Some(Frame::Compound(compound, key)) => {
                        if let Some(replaced) = compound.insert(std::mem::take(key), value) {
                            discard(replaced);
                        }
                        b'}'
                    }
                    Some(Frame::List { list, mixed }) => {
                        push_element(list, mixed, value)?;
                        b']'
                    }
                };
                if self.next_or_close(close)? {
                    let Some(frame) = stack.pop() else {
                        unreachable!("the frame was just filled");
                    };
                    value = frame.into_value();
                    continue;
                }
                if let Some(Frame::Compound(compound, key)) = stack.last_mut() {
                    *key = self.entry_key(compound)?;
                }
                break;
            }
        }
    }

    fn cost(&self, parent: Option<&Frame>, value: &Value) -> usize {
        match parent {
            Some(Frame::Compound(compound, key))
                if self.budget.allows_duplicate_keys() && compound.contains_key(key) =>
            {
                0
            }
            Some(Frame::List { mixed: true, .. }) => 2,
            Some(Frame::List { list, .. }) if !fits(list, value) => 2 + list.len(),
            _ => 1,
        }
    }

    fn entry_key(&mut self, compound: &Compound) -> Result<BString> {
        let start = self.pos;
        let key = if let Some(quote @ (b'"' | b'\'')) = self.peek() {
            let key = self.quoted(quote)?;
            if key.is_empty() {
                return Err(error_at(start, ErrorKind::EmptyKey));
            }
            key
        } else {
            let token = self.bare_token();
            if token.is_empty() {
                return Err(self.unexpected("a key"));
            }
            self.charge_bytes(token.len())?;
            token.into()
        };
        if compound.contains_key(&key) {
            if !self.budget.allows_duplicate_keys() {
                return Err(duplicate_key(&key).or_offset(start as u64));
            }
        } else {
            self.charge_bytes(ENTRY_OVERHEAD)?;
        }
        self.skip_ws();
        if !self.eat(b':') {
            return Err(self.unexpected("`:`"));
        }
        Ok(key)
    }

    fn bare_token(&mut self) -> &'a str {
        let start = self.pos;
        let len = self.input.as_bytes()[start..]
            .iter()
            .take_while(|&&b| is_bare_byte(b))
            .count();
        self.pos += len;
        &self.input[start..self.pos]
    }

    fn scalar(&mut self, allow_operations: bool) -> Result<Value> {
        let start = self.pos;
        if let Some(quote @ (b'"' | b'\'')) = self.peek() {
            return Ok(Value::String(self.quoted(quote)?));
        }
        let token = self.bare_token();
        if token.is_empty() {
            return Err(self.unexpected("a value"));
        }
        if number::is_numeric(token) {
            return number::parse(token, IntKind::Int)
                .map(Number::into_value)
                .map_err(|reason| {
                    error_at(
                        start,
                        ErrorKind::InvalidNumber {
                            literal: token.into(),
                            reason,
                        },
                    )
                });
        }
        if let Some(value) = bool_literal(token.as_bytes()) {
            return Ok(Value::Byte(i8::from(value)));
        }
        if allow_operations && self.peek() == Some(b'(') {
            return self.operation(token, start);
        }
        self.charge_bytes(token.len())?;
        Ok(Value::String(token.into()))
    }

    fn operation(&mut self, name: &str, start: usize) -> Result<Value> {
        let mut args = Vec::new();
        if !self.open(b')') {
            loop {
                self.skip_ws();
                let arg = self.scalar(false)?;
                if args.len() < 2 {
                    args.push(arg);
                }
                if self.next_or_close(b')')? {
                    break;
                }
            }
        }
        let invalid = |reason| {
            error_at(
                start,
                ErrorKind::InvalidOperation {
                    name: name.into(),
                    reason,
                },
            )
        };
        match (name, args.as_slice()) {
            ("bool", [arg]) => Ok(Value::Byte(i8::from(match *arg {
                Value::Byte(v) => v != 0,
                Value::Short(v) => v != 0,
                Value::Int(v) => v != 0,
                Value::Long(v) => v != 0,
                Value::Float(v) => v != 0.0,
                Value::Double(v) => v != 0.0,
                _ => return Err(invalid("expected a number or boolean")),
            }))),
            ("uuid", [Value::String(s)]) => parse_uuid(s)
                .map(Value::IntArray)
                .ok_or_else(|| invalid("malformed uuid")),
            ("bool" | "uuid", _) => Err(invalid("expected one argument of the right type")),
            _ => Err(invalid("unknown operation")),
        }
    }

    fn array_prefix(&self) -> Option<Array> {
        match self.input.as_bytes().get(self.pos..self.pos + 3)? {
            b"[B;" => Some(Array::Byte(Vec::new())),
            b"[I;" => Some(Array::Int(Vec::new())),
            b"[L;" => Some(Array::Long(Vec::new())),
            _ => None,
        }
    }

    fn typed_array(&mut self, mut array: Array) -> Result<Value> {
        let kind = array.element();
        self.pos += 2;
        if !self.open(b']') {
            loop {
                self.skip_ws();
                let v = self.array_element(kind)?;
                self.charge_bytes(array.element_size())?;
                match &mut array {
                    Array::Byte(items) => items.push((v as i8).cast_unsigned()),
                    Array::Int(items) => items.push(v as i32),
                    Array::Long(items) => items.push(v),
                }
                if self.next_or_close(b']')? {
                    break;
                }
            }
        }
        Ok(match array {
            Array::Byte(items) => Value::ByteArray(items),
            Array::Int(items) => Value::IntArray(items),
            Array::Long(items) => Value::LongArray(items),
        })
    }

    fn array_element(&mut self, kind: IntKind) -> Result<i64> {
        let start = self.pos;
        let mismatch = |found| {
            error_at(
                start,
                ErrorKind::UnexpectedType {
                    expected: kind.tag(),
                    found,
                },
            )
        };
        if let Some(quote @ (b'"' | b'\'')) = self.peek() {
            self.quoted(quote)?;
            return Err(mismatch(Tag::String));
        }
        let token = self.bare_token();
        if token.is_empty() {
            return Err(self.unexpected("an integer"));
        }
        if bool_literal(token.as_bytes()).is_some() {
            return Err(error_at(
                start,
                ErrorKind::InvalidNumber {
                    literal: token.into(),
                    reason: "booleans are not allowed in arrays",
                },
            ));
        }
        if !number::is_numeric(token) {
            return Err(mismatch(Tag::String));
        }
        match number::parse(token, kind) {
            Ok(Number::Int {
                kind: k,
                explicit,
                value,
            }) if !explicit || k <= kind => Ok(value),
            Ok(other) => Err(mismatch(other.tag())),
            Err(reason) => Err(error_at(
                start,
                ErrorKind::InvalidNumber {
                    literal: token.into(),
                    reason,
                },
            )),
        }
    }

    fn quoted(&mut self, quote: u8) -> Result<BString> {
        self.pos += 1;
        let mut out = Vec::new();
        loop {
            let rest = &self.input.as_bytes()[self.pos..];
            let Some(i) = rest.iter().position(|&b| b == quote || b == b'\\') else {
                return Err(error_at(self.input.len(), ErrorKind::UnexpectedEof));
            };
            self.charge_bytes(i)?;
            out.extend_from_slice(&rest[..i]);
            self.pos += i + 1;
            if rest[i] == quote {
                return Ok(out.into());
            }
            let len = out.len();
            self.escape(&mut out)?;
            self.charge_bytes(out.len() - len)?;
        }
    }

    fn escape(&mut self, out: &mut Vec<u8>) -> Result<()> {
        let start = self.pos - 1;
        let Some(c) = self.peek() else {
            return Err(error_at(self.input.len(), ErrorKind::UnexpectedEof));
        };
        self.pos += 1;
        let simple = match c {
            b'\\' | b'\'' | b'"' => Some(c),
            b'b' => Some(0x08),
            b'f' => Some(0x0c),
            b'n' => Some(b'\n'),
            b'r' => Some(b'\r'),
            b's' => Some(b' '),
            b't' => Some(b'\t'),
            _ => None,
        };
        if let Some(b) = simple {
            out.push(b);
            return Ok(());
        }
        let mut code = match c {
            b'x' => self.hex(2, start)?,
            b'u' => self.hex(4, start)?,
            b'U' => self.hex(8, start)?,
            _ => {
                let end = self.input[start + 1..]
                    .chars()
                    .next()
                    .map_or(self.input.len(), |c| start + 1 + c.len_utf8());
                return Err(self.invalid_escape(start, end));
            }
        };
        if (0xD800..0xDC00).contains(&code) && self.input[self.pos..].starts_with("\\u") {
            let low_start = self.pos;
            self.pos += 2;
            let low = self.hex(4, low_start)?;
            if (0xDC00..0xE000).contains(&low) {
                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
            } else {
                return Err(self.invalid_escape(start, low_start));
            }
        }
        let ch = char::from_u32(code).ok_or_else(|| self.invalid_escape(start, self.pos))?;
        out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
        Ok(())
    }

    fn hex(&mut self, n: usize, start: usize) -> Result<u32> {
        let digits = self.input.as_bytes()[self.pos..]
            .iter()
            .take(n)
            .take_while(|b| b.is_ascii_hexdigit())
            .count();
        if digits < n {
            return Err(self.invalid_escape(start, self.pos + digits));
        }
        let code = u32::from_str_radix(&self.input[self.pos..self.pos + n], 16)
            .map_err(|_| self.invalid_escape(start, self.pos + n))?;
        self.pos += n;
        Ok(code)
    }

    fn invalid_escape(&self, start: usize, end: usize) -> Error {
        error_at(
            start,
            ErrorKind::InvalidEscape {
                escape: self.input[start..end].into(),
            },
        )
    }
}

fn error_at(at: usize, kind: ErrorKind) -> Error {
    Error::new(kind).or_offset(at as u64)
}

fn fits(list: &List, value: &Value) -> bool {
    matches!(list, List::End) || list.element_tag() == value.tag()
}

fn push_element(list: &mut List, mixed: &mut bool, value: Value) -> Result<()> {
    if !*mixed && !fits(list, &value) {
        *mixed = true;
        *list = List::Compound(std::mem::take(list).into_iter().map(wrap).collect());
    }
    Ok(list.push(if *mixed { wrap(value).into() } else { value })?)
}

fn wrap(value: Value) -> Compound {
    match value {
        Value::Compound(c) if !(c.len() == 1 && c.contains_key("")) => c,
        other => {
            let mut wrapper = Compound::with_capacity(1);
            wrapper.insert("", other);
            wrapper
        }
    }
}

fn is_java_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t'..='\r'
            | '\u{1c}'..=' '
            | '\u{1680}'
            | '\u{2000}'..='\u{2006}'
            | '\u{2008}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

fn parse_uuid(s: &[u8]) -> Option<Vec<i32>> {
    let s = std::str::from_utf8(s).ok()?;
    let mut groups = [0u64; 5];
    let mut parts = s.split('-');
    for (group, max) in groups.iter_mut().zip([8, 4, 4, 4, 12]) {
        let part = parts.next()?;
        if part.is_empty() || part.len() > max || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        *group = u64::from_str_radix(part, 16).ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    let most = (groups[0] << 32) | (groups[1] << 16) | groups[2];
    let least = (groups[3] << 48) | groups[4];
    Some(vec![
        (most >> 32) as i32,
        most as i32,
        (least >> 32) as i32,
        least as i32,
    ])
}
