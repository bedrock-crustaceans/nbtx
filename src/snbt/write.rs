use std::fmt::{self, Write};
use std::num::FpCategory;
use std::slice;

use super::{bool_literal, is_bare_byte};
use crate::document::sealed::NodeRef;
use crate::split::{Container, Leaf, Split};
use crate::{Compound, List, Tag, Value, compound};

pub(crate) enum Fail {
    Fmt,
    NotSnbt(&'static str),
}

impl From<fmt::Error> for Fail {
    fn from(_: fmt::Error) -> Self {
        Fail::Fmt
    }
}

type Written = Result<(), Fail>;

enum Frame<'a> {
    Compound(compound::Iter<'a>),
    Lists(slice::Iter<'a, List>),
    Compounds(slice::Iter<'a, Compound>),
    Mixed(slice::Iter<'a, Compound>),
}

pub(crate) fn write<W: Write>(
    out: &mut W,
    root: NodeRef<'_>,
    pretty: bool,
    strict: bool,
) -> Written {
    let mut w = Writer {
        out,
        pretty,
        strict,
    };
    let mut stack: Vec<(Frame<'_>, bool)> = Vec::new();
    if let Some(frame) = w.open(root)? {
        stack.push((frame, true));
    }
    while let Some((frame, first)) = stack.last_mut() {
        let next = match frame {
            Frame::Compound(it) => it.next().map(|(k, v)| (Some(k), NodeRef::Value(v))),
            Frame::Lists(it) => it.next().map(|l| (None, NodeRef::List(l))),
            Frame::Compounds(it) => it.next().map(|c| (None, NodeRef::Compound(c))),
            Frame::Mixed(it) => it.next().map(|c| {
                (
                    None,
                    wrapped(c).map_or(NodeRef::Compound(c), NodeRef::Value),
                )
            }),
        };
        let Some((key, node)) = next else {
            let close = if matches!(frame, Frame::Compound(_)) {
                '}'
            } else {
                ']'
            };
            stack.pop();
            w.newline(stack.len())?;
            w.out.write_char(close)?;
            continue;
        };
        if !std::mem::replace(first, false) {
            w.out.write_char(',')?;
        }
        w.newline(stack.len())?;
        if let Some(key) = key {
            w.string(key, true)?;
            w.out.write_str(if pretty { ": " } else { ":" })?;
        }
        if let Some(frame) = w.open(node)? {
            stack.push((frame, true));
        }
    }
    Ok(())
}

struct Writer<'w, W> {
    out: &'w mut W,
    pretty: bool,
    strict: bool,
}

impl<W: Write> Writer<'_, W> {
    fn newline(&mut self, depth: usize) -> Written {
        if self.pretty {
            self.out.write_char('\n')?;
            for _ in 0..depth {
                self.out.write_str("    ")?;
            }
        }
        Ok(())
    }

    fn separator(&mut self) -> Written {
        Ok(self.out.write_str(if self.pretty { ", " } else { "," })?)
    }

    fn open<'a>(&mut self, node: NodeRef<'a>) -> Result<Option<Frame<'a>>, Fail> {
        let value = match node {
            NodeRef::Compound(c) => return self.compound(c),
            NodeRef::List(l) => return self.list(l),
            NodeRef::Value(v) => v,
        };
        let leaf = match value.split() {
            Split::Leaf(leaf) => leaf,
            Split::Container(Container::List(l)) => return self.list(l),
            Split::Container(Container::Compound(c)) => return self.compound(c),
        };
        match leaf {
            Leaf::Byte(v) => write!(self.out, "{v}b")?,
            Leaf::Short(v) => write!(self.out, "{v}s")?,
            Leaf::Int(v) => write!(self.out, "{v}")?,
            Leaf::Long(v) => write!(self.out, "{v}L")?,
            Leaf::Float(v) => self.f32(v)?,
            Leaf::Double(v) => self.f64(v)?,
            Leaf::String(s) => self.string(s, false)?,
            Leaf::ByteArray(a) => self.byte_array(a)?,
            Leaf::IntArray(a) => self.int_array(a)?,
            Leaf::LongArray(a) => self.long_array(a)?,
        }
        Ok(None)
    }

    fn compound<'a>(&mut self, c: &'a Compound) -> Result<Option<Frame<'a>>, Fail> {
        if c.is_empty() {
            self.out.write_str("{}")?;
            return Ok(None);
        }
        self.out.write_char('{')?;
        Ok(Some(Frame::Compound(c.iter())))
    }

    fn list<'a>(&mut self, list: &'a List) -> Result<Option<Frame<'a>>, Fail> {
        match list {
            List::List(items) if !items.is_empty() => {
                self.out.write_char('[')?;
                return Ok(Some(Frame::Lists(items.iter())));
            }
            List::Compound(items) if !items.is_empty() => {
                self.out.write_char('[')?;
                return Ok(Some(if is_mixed(items) {
                    Frame::Mixed(items.iter())
                } else {
                    Frame::Compounds(items.iter())
                }));
            }
            List::End | List::List(_) | List::Compound(_) => self.out.write_str("[]")?,
            List::Byte(items) => self.seq(None, items, |w, v| Ok(write!(w.out, "{v}b")?))?,
            List::Short(items) => self.seq(None, items, |w, v| Ok(write!(w.out, "{v}s")?))?,
            List::Int(items) => self.seq(None, items, |w, v| Ok(write!(w.out, "{v}")?))?,
            List::Long(items) => self.seq(None, items, |w, v| Ok(write!(w.out, "{v}L")?))?,
            List::Float(items) => self.seq(None, items, |w, v| w.f32(*v))?,
            List::Double(items) => self.seq(None, items, |w, v| w.f64(*v))?,
            List::String(items) => self.seq(None, items, |w, v| w.string(v, false))?,
            List::ByteArray(items) => self.seq(None, items, |w, v| w.byte_array(v))?,
            List::IntArray(items) => self.seq(None, items, |w, v| w.int_array(v))?,
            List::LongArray(items) => self.seq(None, items, |w, v| w.long_array(v))?,
        }
        Ok(None)
    }

    fn seq<T>(
        &mut self,
        array: Option<char>,
        items: &[T],
        mut item: impl FnMut(&mut Self, &T) -> Written,
    ) -> Written {
        self.out.write_char('[')?;
        if let Some(prefix) = array {
            self.out.write_char(prefix)?;
            self.out.write_char(';')?;
        }
        for (i, v) in items.iter().enumerate() {
            if i > 0 {
                self.separator()?;
            } else if self.pretty && array.is_some() {
                self.out.write_char(' ')?;
            }
            item(self, v)?;
        }
        Ok(self.out.write_char(']')?)
    }

    fn byte_array(&mut self, items: &[u8]) -> Written {
        self.seq(Some('B'), items, |w, v| {
            Ok(write!(w.out, "{}b", v.cast_signed())?)
        })
    }

    fn int_array(&mut self, items: &[i32]) -> Written {
        self.seq(Some('I'), items, |w, v| Ok(write!(w.out, "{v}")?))
    }

    fn long_array(&mut self, items: &[i64]) -> Written {
        self.seq(Some('L'), items, |w, v| Ok(write!(w.out, "{v}L")?))
    }

    fn f32(&mut self, v: f32) -> Written {
        self.float(v, v.classify(), v.is_sign_negative(), 'f')
    }

    fn f64(&mut self, v: f64) -> Written {
        self.float(v, v.classify(), v.is_sign_negative(), 'd')
    }

    fn float<T: fmt::Display + fmt::LowerExp>(
        &mut self,
        v: T,
        class: FpCategory,
        negative: bool,
        suffix: char,
    ) -> Written {
        if matches!(class, FpCategory::Nan | FpCategory::Infinite) {
            if self.strict {
                return Err(Fail::NotSnbt("a float is not finite"));
            }
            let text = match (class, negative) {
                (FpCategory::Nan, _) => "NaN",
                (_, false) => "Infinity",
                (_, true) => "-Infinity",
            };
            return Ok(write!(self.out, "{text}{suffix}")?);
        }
        let mut exp = Buf::default();
        write!(exp, "{v:e}")?;
        let exp = exp.as_str()?;
        if plain_len(exp) <= exp.len() {
            Ok(write!(self.out, "{v}{suffix}")?)
        } else {
            Ok(write!(self.out, "{exp}{suffix}")?)
        }
    }

    fn string(&mut self, bytes: &[u8], key: bool) -> Written {
        if self.strict {
            if key && bytes.is_empty() {
                return Err(Fail::NotSnbt("a compound key is empty"));
            }
            if std::str::from_utf8(bytes).is_err() {
                return Err(Fail::NotSnbt(if key {
                    "a compound key is not valid UTF-8"
                } else {
                    "a string is not valid UTF-8"
                }));
            }
        }
        if is_bare(bytes, key) {
            return Ok(self
                .out
                .write_str(std::str::from_utf8(bytes).map_err(|_| fmt::Error)?)?);
        }
        let (double, single) = bytes.iter().fold((0usize, 0usize), |(d, s), &b| {
            (d + usize::from(b == b'"'), s + usize::from(b == b'\''))
        });
        let quote = if double > single { '\'' } else { '"' };
        self.out.write_char(quote)?;
        for chunk in bytes.utf8_chunks() {
            self.escaped(chunk.valid(), quote)?;
            if !chunk.invalid().is_empty() {
                self.out.write_char(char::REPLACEMENT_CHARACTER)?;
            }
        }
        Ok(self.out.write_char(quote)?)
    }

    fn escaped(&mut self, s: &str, quote: char) -> Written {
        let mut run = 0;
        for (i, c) in s.char_indices() {
            let escape = match c {
                '\\' => "\\\\",
                '\n' => "\\n",
                '\t' => "\\t",
                '\r' => "\\r",
                '\u{8}' => "\\b",
                '\u{c}' => "\\f",
                '"' if quote == '"' => "\\\"",
                '\'' if quote == '\'' => "\\'",
                c if c.is_control() => "",
                _ => continue,
            };
            self.out.write_str(&s[run..i])?;
            if escape.is_empty() {
                write!(self.out, "\\x{:02X}", u32::from(c))?;
            } else {
                self.out.write_str(escape)?;
            }
            run = i + c.len_utf8();
        }
        Ok(self.out.write_str(&s[run..])?)
    }
}

fn wrapped(c: &Compound) -> Option<&Value> {
    if c.len() == 1 { c.get("") } else { None }
}

fn is_mixed(items: &[Compound]) -> bool {
    let mut first = None;
    let mut mixed = false;
    for c in items {
        let tag = match wrapped(c) {
            Some(Value::Compound(inner)) if wrapped(inner).is_none() => return false,
            Some(v) => v.tag(),
            None => Tag::Compound,
        };
        mixed |= *first.get_or_insert(tag) != tag;
    }
    mixed
}

fn is_bare(bytes: &[u8], key: bool) -> bool {
    let Some(first) = bytes.first() else {
        return false;
    };
    if !bytes.iter().all(|&b| is_bare_byte(b)) || matches!(first, b'0'..=b'9' | b'+' | b'-' | b'.')
    {
        return false;
    }
    key || bool_literal(bytes).is_none()
}

fn plain_len(exp: &str) -> usize {
    let (sign, rest) = exp.strip_prefix('-').map_or((0, exp), |r| (1, r));
    let Some((mantissa, e)) = rest.split_once('e') else {
        return usize::MAX;
    };
    let digits = mantissa.len() - usize::from(mantissa.contains('.'));
    let Ok(e) = e.parse::<isize>() else {
        return usize::MAX;
    };
    sign + match usize::try_from(e) {
        Ok(e) if e + 1 >= digits => e + 1,
        Ok(_) => digits + 1,
        Err(_) => 1 + e.unsigned_abs() + digits,
    }
}

#[derive(Default)]
struct Buf {
    bytes: [u8; 32],
    len: usize,
}

impl Buf {
    fn as_str(&self) -> Result<&str, fmt::Error> {
        std::str::from_utf8(&self.bytes[..self.len]).map_err(|_| fmt::Error)
    }
}

impl Write for Buf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.len + s.len();
        self.bytes
            .get_mut(self.len..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}
