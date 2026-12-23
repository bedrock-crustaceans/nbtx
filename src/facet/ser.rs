use facet_core::{Def, Shape};
use facet_reflect::{Peek, PeekMapIter};

use crate::binary::Wire;
use crate::binary::io::{
    put_byte_array, put_len, put_num, put_num_array, put_nums, put_str, put_tag, write_compound,
    write_list, write_value,
};

use super::reflect::{
    Entry, Kind, NumVec, PeekItems, ScalarOut, SeqKind, WireScalar, as_named_root, collect_fields,
    deref, enum_out, holds_named_root, kind, reflect_err, require_some, scalar_out, seq_tag,
    str_bytes, tag_of_shape, transparent_inner, unsupported, unwrap_option,
};
use crate::options::Depth;
use crate::{ByteArray, Compound, Error, ErrorKind, IntArray, List, LongArray, Tag, Value};

enum Writing<'m, 'f> {
    Struct {
        left: usize,
        error: Option<Error>,
        tag_at: usize,
        depth: Depth,
    },
    Map {
        entries: PeekMapIter<'m, 'f>,
        tag_at: usize,
        depth: Depth,
    },
    List {
        items: PeekItems<'m, 'f>,
        elem_tag_at: usize,
        elem_tag: Option<Tag>,
        depth: Depth,
    },
}

impl Writing<'_, '_> {
    fn push(&mut self, out: &mut [u8], found: Tag) -> Result<(), Error> {
        match self {
            Writing::Struct { tag_at, .. } | Writing::Map { tag_at, .. } => {
                out[*tag_at] = found.into();
            }
            Writing::List { elem_tag, .. } => match *elem_tag {
                None => *elem_tag = Some(found),
                Some(expected) if expected != found => {
                    return Err(Error::new(ErrorKind::HeterogeneousList { expected, found }));
                }
                Some(_) => {}
            },
        }
        Ok(())
    }
}

enum Next<'m, 'f> {
    Child(Peek<'m, 'f>, Depth),
    Done(Tag),
}

fn write_payload<W: Wire>(out: &mut Vec<u8>, peek: Peek, depth: Depth) -> Result<Tag, Error> {
    let mut stack = Vec::new();
    let mut entries = Vec::new();
    let mut next = Next::Child(peek, depth);
    loop {
        let tag = match next {
            Next::Child(peek, depth) => {
                next = open::<W>(out, peek, depth, &mut stack, &mut entries)?;
                continue;
            }
            Next::Done(tag) => tag,
        };
        let Some(parent) = stack.last_mut() else {
            return Ok(tag);
        };
        parent.push(out, tag)?;
        next = resume::<W>(out, &mut stack, &mut entries)?;
    }
}

fn open<'m, 'f, W: Wire>(
    out: &mut Vec<u8>,
    peek: Peek<'m, 'f>,
    depth: Depth,
    stack: &mut Vec<Writing<'m, 'f>>,
    entries: &mut Vec<(&'m [u8], Entry<'m, 'f>)>,
) -> Result<Next<'m, 'f>, Error> {
    let mut peek = peek;
    loop {
        let shape = peek.shape();
        peek = match kind(shape)? {
            Kind::Option(_) => require_some(peek)?,
            Kind::Pointer(_) => deref(peek, shape)?,
            Kind::Transparent => transparent_inner(peek)?,
            Kind::Value => {
                let v: &Value = peek.get::<Value>().map_err(reflect_err)?;
                write_value::<W>(out, v, depth)?;
                return Ok(Next::Done(v.tag()));
            }
            Kind::List => {
                let list: &List = peek.get::<List>().map_err(reflect_err)?;
                write_list::<W>(out, list, depth)?;
                return Ok(Next::Done(Tag::List));
            }
            Kind::Compound => {
                let c: &Compound = peek.get::<Compound>().map_err(reflect_err)?;
                write_compound::<W>(out, c, depth)?;
                return Ok(Next::Done(Tag::Compound));
            }
            Kind::ByteArray => {
                let array = peek.get::<ByteArray>().map_err(reflect_err)?;
                put_byte_array::<W>(out, array)?;
                return Ok(Next::Done(Tag::ByteArray));
            }
            Kind::IntArray => {
                let array = peek.get::<IntArray>().map_err(reflect_err)?;
                put_num_array::<W, i32>(out, array)?;
                return Ok(Next::Done(Tag::IntArray));
            }
            Kind::LongArray => {
                let array = peek.get::<LongArray>().map_err(reflect_err)?;
                put_num_array::<W, i64>(out, array)?;
                return Ok(Next::Done(Tag::LongArray));
            }
            Kind::BString => {
                put_str::<W>(out, str_bytes(peek)?)?;
                return Ok(Next::Done(Tag::String));
            }
            Kind::Scalar(scalar) => {
                return Ok(Next::Done(write_scalar::<W>(
                    out,
                    scalar_out(peek, scalar)?,
                )?));
            }
            Kind::Enum => return Ok(Next::Done(write_scalar::<W>(out, enum_out(peek)?)?)),
            Kind::Seq(seq, elem) => {
                return open_seq::<W>(out, peek, seq, elem, depth, stack, entries);
            }
            Kind::Map(..) | Kind::Struct(_) => {
                depth.check()?;
                let writing = if let Def::Map(_) = shape.def {
                    Writing::Map {
                        entries: peek.into_map().map_err(reflect_err)?.iter(),
                        tag_at: 0,
                        depth,
                    }
                } else {
                    let (left, error) = collect_fields(peek, entries);
                    Writing::Struct {
                        left,
                        error,
                        tag_at: 0,
                        depth,
                    }
                };
                stack.push(writing);
                return resume::<W>(out, stack, entries);
            }
        };
    }
}

fn open_seq<'m, 'f, W: Wire>(
    out: &mut Vec<u8>,
    peek: Peek<'m, 'f>,
    seq: SeqKind,
    elem: &'static Shape,
    depth: Depth,
    stack: &mut Vec<Writing<'m, 'f>>,
    entries: &mut Vec<(&'m [u8], Entry<'m, 'f>)>,
) -> Result<Next<'m, 'f>, Error> {
    if let Some(vec) = NumVec::of(peek.shape()) {
        if vec.is_list() {
            depth.check()?;
        }
        return Ok(Next::Done(write_num_vec::<W>(out, peek, vec)?));
    }
    let (len, items) = PeekItems::of(peek, seq)?;
    let tag = seq_tag(elem);
    if tag != Tag::List {
        put_len::<W>(out, len)?;
        for item in items {
            write_array_item::<W>(out, item)?;
        }
        return Ok(Next::Done(tag));
    }
    depth.check()?;
    let elem_tag_at = out.len();
    put_tag(out, tag_of_shape(elem).unwrap_or(Tag::End));
    put_len::<W>(out, len)?;
    stack.push(Writing::List {
        items,
        elem_tag_at,
        elem_tag: None,
        depth,
    });
    resume::<W>(out, stack, entries)
}

fn resume<'m, 'f, W: Wire>(
    out: &mut Vec<u8>,
    stack: &mut Vec<Writing<'m, 'f>>,
    entries: &mut Vec<(&'m [u8], Entry<'m, 'f>)>,
) -> Result<Next<'m, 'f>, Error> {
    let Some(top) = stack.last_mut() else {
        unreachable!("only open containers are resumed");
    };
    let tag = match top {
        Writing::Struct {
            left,
            error,
            tag_at,
            depth,
        } => loop {
            if *left == 0 {
                if let Some(error) = error.take() {
                    return Err(error);
                }
                put_tag(out, Tag::End);
                break Tag::Compound;
            }
            *left -= 1;
            let Some((key, entry)) = entries.pop() else {
                unreachable!("a struct's entries stay on the stack until it is written");
            };
            *tag_at = begin_entry::<W>(out, key)?;
            match entry {
                Entry::Peek(peek) => return Ok(Next::Child(peek, depth.nested(1))),
                Entry::Value(v) => {
                    write_value::<W>(out, v, depth.nested(1))?;
                    out[*tag_at] = v.tag().into();
                }
            }
        },
        Writing::Map {
            entries: map,
            tag_at,
            depth,
        } => {
            for (key, value) in map.by_ref() {
                let Some(value) = unwrap_option(value)? else {
                    continue;
                };
                *tag_at = begin_entry::<W>(out, str_bytes(key)?)?;
                return Ok(Next::Child(value, depth.nested(1)));
            }
            put_tag(out, Tag::End);
            Tag::Compound
        }
        Writing::List {
            items,
            elem_tag_at,
            elem_tag,
            depth,
        } => {
            if let Some(item) = items.next() {
                return Ok(Next::Child(item, depth.nested(1)));
            }
            if let Some(elem) = elem_tag {
                out[*elem_tag_at] = (*elem).into();
            }
            Tag::List
        }
    };
    stack.pop();
    Ok(Next::Done(tag))
}

fn begin_entry<W: Wire>(out: &mut Vec<u8>, key: &[u8]) -> Result<usize, Error> {
    let tag_at = out.len();
    put_tag(out, Tag::End);
    put_str::<W>(out, key)?;
    Ok(tag_at)
}

fn write_scalar<W: Wire>(out: &mut Vec<u8>, scalar: ScalarOut) -> Result<Tag, Error> {
    Ok(match scalar {
        ScalarOut::Str(s) => {
            put_str::<W>(out, s.as_bytes())?;
            Tag::String
        }
        ScalarOut::Num(wire) => {
            put_wire::<W>(out, wire);
            wire.tag()
        }
    })
}

fn put_wire<W: Wire>(out: &mut Vec<u8>, wire: WireScalar) {
    match wire {
        WireScalar::Byte(v) => put_num::<W, i8>(out, v),
        WireScalar::Short(v) => put_num::<W, i16>(out, v),
        WireScalar::Int(v) => put_num::<W, i32>(out, v),
        WireScalar::Long(v) => put_num::<W, i64>(out, v),
        WireScalar::Float(v) => put_num::<W, f32>(out, v),
        WireScalar::Double(v) => put_num::<W, f64>(out, v),
    }
}

fn write_num_vec<W: Wire>(out: &mut Vec<u8>, peek: Peek, vec: NumVec) -> Result<Tag, Error> {
    macro_rules! list {
        ($t:ty) => {{
            let items = peek.get::<Vec<$t>>().map_err(reflect_err)?;
            put_tag(out, vec.elem_tag());
            put_len::<W>(out, items.len())?;
            put_nums::<W, $t>(out, items);
            Tag::List
        }};
    }
    Ok(match vec {
        NumVec::U8 => {
            put_byte_array::<W>(out, peek.get::<Vec<u8>>().map_err(reflect_err)?)?;
            Tag::ByteArray
        }
        NumVec::I8 => list!(i8),
        NumVec::I16 => list!(i16),
        NumVec::I32 => list!(i32),
        NumVec::I64 => list!(i64),
        NumVec::F32 => list!(f32),
        NumVec::F64 => list!(f64),
    })
}

fn write_array_item<W: Wire>(out: &mut Vec<u8>, item: Peek) -> Result<(), Error> {
    let shape = item.shape();
    let item = deref(item, shape)?;
    if let Kind::Scalar(scalar) = kind(item.shape())?
        && let ScalarOut::Num(wire) = scalar_out(item, scalar)?
    {
        put_wire::<W>(out, wire);
        return Ok(());
    }
    Err(unsupported(shape, "expected a number"))
}

pub(crate) fn write_document<W: Wire>(
    out: &mut Vec<u8>,
    peek: Peek,
    max_depth: usize,
) -> Result<(), Error> {
    let Some(mut peek) = unwrap_option(peek)? else {
        put_tag(out, Tag::End);
        return Ok(());
    };
    if holds_named_root(peek.shape()) {
        while as_named_root(peek.shape()).is_none() {
            peek = require_some(deref(peek, peek.shape())?)?;
        }
    }
    let (name, value): (&[u8], Peek) = match as_named_root(peek.shape()) {
        Some(nr) => {
            let st = peek.into_struct().map_err(reflect_err)?;
            let name = st.field(nr.name_idx).map_err(reflect_err)?;
            let name = name.get::<bstr::BString>().map_err(reflect_err)?;
            (
                name.as_slice(),
                st.field(nr.value_idx).map_err(reflect_err)?,
            )
        }
        None => (b"", peek),
    };
    let tag_at = out.len();
    put_tag(out, Tag::End);
    if W::ROOT_NAME {
        put_str::<W>(out, name)?;
    }
    out[tag_at] = write_payload::<W>(out, value, Depth::new(max_depth))?.into();
    Ok(())
}
