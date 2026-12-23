use std::collections::HashSet;
use std::marker::PhantomData;

use serde::Serialize;
use serde::ser;
use smallvec::SmallVec;

use super::capture::{ArraySer, TextSer};
use super::{INT_ARRAY, LONG_ARRAY, NAMED, STRING, list_of, named_off_root, no_tag, none_here};
use crate::binary::Wire;
use crate::binary::io::{put_byte_array, put_len, put_num, put_num_array, put_str, put_tag};
use crate::compound::KeyHasher;
use crate::error::duplicate_key;
use crate::options::Depth;
use crate::{Error, ErrorKind, Key, Result, Tag};

pub(crate) fn write_document<W: Wire + 'static, T: Serialize + ?Sized>(
    out: &mut Vec<u8>,
    value: &T,
    max_depth: usize,
) -> Result<()> {
    value.serialize(RootSer::<W>::new(out, max_depth))
}

#[derive(Clone, Copy)]
enum Head {
    Tag(Tag),
    U8,
}

impl Head {
    fn tag(self) -> Tag {
        match self {
            Head::Tag(tag) => tag,
            Head::U8 => Tag::Byte,
        }
    }
}

fn heterogeneous(expected: Tag, found: Tag) -> Error {
    Error::new(ErrorKind::HeterogeneousList { expected, found })
}

trait Parent {
    fn child(&mut self, out: &mut Vec<u8>, head: Head) -> Result<()>;

    fn empty_seq_child(&mut self, out: &mut Vec<u8>) -> Result<()>;
}

enum Slot<'a> {
    Root(&'a [u8]),
    Entry(&'a [u8]),
    Elem(&'a mut dyn Parent),
}

impl Slot<'_> {
    fn begin<W: Wire>(&mut self, out: &mut Vec<u8>, head: Head) -> Result<()> {
        match self {
            Slot::Root(name) => {
                put_tag(out, head.tag());
                if W::ROOT_NAME {
                    put_str::<W>(out, name)?;
                }
                Ok(())
            }
            Slot::Entry(key) => {
                put_tag(out, head.tag());
                put_str::<W>(out, key)
            }
            Slot::Elem(parent) => parent.child(out, head),
        }
    }

    fn empty_seq<W: Wire>(&mut self, out: &mut Vec<u8>, depth: Depth) -> Result<()> {
        if let Slot::Elem(parent) = self {
            return parent.empty_seq_child(out);
        }
        depth.check()?;
        self.begin::<W>(out, Head::Tag(Tag::List))?;
        put_tag(out, Tag::End);
        put_len::<W>(out, 0)
    }
}

enum SeqKind {
    Undecided,
    Bytes,
    List(Tag),
}

struct SeqState<'a, W> {
    slot: Slot<'a>,
    depth: Depth,
    len: Option<usize>,
    count: usize,
    kind: SeqKind,
    pending: usize,
    len_at: usize,
    reserved: usize,
    endian: PhantomData<W>,
}

impl<'a, W: Wire> SeqState<'a, W> {
    fn new(slot: Slot<'a>, depth: Depth, len: Option<usize>) -> Self {
        SeqState {
            slot,
            depth,
            len,
            count: 0,
            kind: SeqKind::Undecided,
            pending: 0,
            len_at: 0,
            reserved: 0,
            endian: PhantomData,
        }
    }

    fn write_len(&mut self, out: &mut Vec<u8>) -> Result<()> {
        if let Some(len) = self.len {
            return put_len::<W>(out, len);
        }
        self.len_at = out.len();
        if !W::VARINT {
            put_len::<W>(out, 0)?;
        }
        self.reserved = out.len() - self.len_at;
        Ok(())
    }

    fn decide(&mut self, out: &mut Vec<u8>, kind: SeqKind) -> Result<()> {
        match kind {
            SeqKind::Bytes => {
                if self.pending > 0 {
                    return Err(heterogeneous(Tag::List, Tag::Byte));
                }
                self.slot.begin::<W>(out, Head::Tag(Tag::ByteArray))?;
                self.write_len(out)?;
            }
            SeqKind::List(elem) => {
                self.depth.check()?;
                self.slot.begin::<W>(out, Head::Tag(Tag::List))?;
                put_tag(out, elem);
                self.write_len(out)?;
                for _ in 0..std::mem::take(&mut self.pending) {
                    self.write_empty(out, elem)?;
                }
            }
            SeqKind::Undecided => {}
        }
        self.kind = kind;
        Ok(())
    }

    fn write_empty(&self, out: &mut Vec<u8>, elem: Tag) -> Result<()> {
        match elem {
            Tag::ByteArray => put_len::<W>(out, 0),
            Tag::List => {
                self.depth.nested(1).check()?;
                put_tag(out, Tag::End);
                put_len::<W>(out, 0)
            }
            other => Err(heterogeneous(other, Tag::List)),
        }
    }

    fn finish(mut self, out: &mut Vec<u8>) -> Result<()> {
        if let SeqKind::Undecided = self.kind {
            if self.pending == 0 {
                self.check_len()?;
                return self.slot.empty_seq::<W>(out, self.depth);
            }
            self.decide(out, SeqKind::List(Tag::List))?;
        }
        if self.len.is_none() {
            let mut len = Vec::new();
            put_len::<W>(&mut len, self.count)?;
            out.splice(self.len_at..self.len_at + self.reserved, len);
        }
        self.check_len()
    }

    fn check_len(&self) -> Result<()> {
        match self.len {
            Some(expected) if expected != self.count => {
                Err(Error::new(ErrorKind::LengthMismatch {
                    expected,
                    found: self.count,
                }))
            }
            _ => Ok(()),
        }
    }
}

impl<W: Wire> Parent for SeqState<'_, W> {
    fn child(&mut self, out: &mut Vec<u8>, head: Head) -> Result<()> {
        self.count += 1;
        match (&self.kind, head) {
            (SeqKind::Undecided, Head::U8) => self.decide(out, SeqKind::Bytes),
            (SeqKind::Undecided, Head::Tag(tag)) => self.decide(out, SeqKind::List(tag)),
            (SeqKind::Bytes, head) if head.tag() == Tag::Byte => Ok(()),
            (SeqKind::Bytes, head) => Err(heterogeneous(Tag::Byte, head.tag())),
            (SeqKind::List(elem), head) if *elem == head.tag() => Ok(()),
            (SeqKind::List(elem), head) => Err(heterogeneous(*elem, head.tag())),
        }
    }

    fn empty_seq_child(&mut self, out: &mut Vec<u8>) -> Result<()> {
        self.count += 1;
        match self.kind {
            SeqKind::Undecided => {
                self.pending += 1;
                Ok(())
            }
            SeqKind::Bytes => Err(heterogeneous(Tag::Byte, Tag::List)),
            SeqKind::List(elem) => self.write_empty(out, elem),
        }
    }
}

struct ValueSer<'a, W> {
    out: &'a mut Vec<u8>,
    slot: Slot<'a>,
    depth: Depth,
    endian: PhantomData<W>,
}

impl<'a, W: Wire + 'static> ValueSer<'a, W> {
    fn begin(&mut self, head: Head) -> Result<()> {
        self.slot.begin::<W>(self.out, head)
    }

    fn num<T: crate::binary::io::Num>(mut self, head: Head, v: T) -> Result<()> {
        self.begin(head)?;
        put_num::<W, T>(self.out, v);
        Ok(())
    }

    fn compound(mut self) -> Result<CompoundSer<'a, W>> {
        self.begin(Head::Tag(Tag::Compound))?;
        self.depth.check()?;
        Ok(CompoundSer {
            out: self.out,
            depth: self.depth,
            ends: 1,
            index: 0,
            key: None,
            seen: HashSet::default(),
            fields: SmallVec::new(),
            endian: PhantomData,
        })
    }

    fn seq(self, len: Option<usize>) -> SeqSer<'a, W> {
        SeqSer {
            out: self.out,
            state: SeqState::new(self.slot, self.depth, len),
            ends: 0,
        }
    }
}

pub(crate) struct SeqSer<'a, W> {
    out: &'a mut Vec<u8>,
    state: SeqState<'a, W>,
    ends: usize,
}

impl<'a, W: Wire + 'static> SeqSer<'a, W> {
    fn element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        let depth = self.state.depth.nested(1);
        v.serialize(ValueSer::<W> {
            out: self.out,
            slot: Slot::Elem(&mut self.state),
            depth,
            endian: PhantomData,
        })
    }

    fn end(self) -> Result<()> {
        self.finish().map(drop)
    }

    fn finish(self) -> Result<&'a mut Vec<u8>> {
        self.state.finish(self.out)?;
        for _ in 0..self.ends {
            put_tag(self.out, Tag::End);
        }
        Ok(self.out)
    }
}

impl<W: Wire + 'static> ser::SerializeSeq for SeqSer<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        self.element(v)
    }

    fn end(self) -> Result<()> {
        SeqSer::end(self)
    }
}

impl<W: Wire + 'static> ser::SerializeTuple for SeqSer<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        self.element(v)
    }

    fn end(self) -> Result<()> {
        SeqSer::end(self)
    }
}

impl<W: Wire + 'static> ser::SerializeTupleVariant for SeqSer<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        self.element(v)
    }

    fn end(self) -> Result<()> {
        SeqSer::end(self)
    }
}

pub(crate) struct CompoundSer<'a, W> {
    out: &'a mut Vec<u8>,
    depth: Depth,
    ends: usize,
    index: usize,
    key: Option<Vec<u8>>,
    seen: HashSet<Key, KeyHasher>,
    fields: SmallVec<[&'static str; 8]>,
    endian: PhantomData<W>,
}

impl<'a, W: Wire + 'static> CompoundSer<'a, W> {
    fn field<T: Serialize + ?Sized>(&mut self, key: &'static str, v: &T) -> Result<()> {
        if self.fields.contains(&key) {
            return Err(duplicate_key(key.as_bytes()));
        }
        self.fields.push(key);
        self.entry(key.as_bytes(), v)
    }

    fn entry<T: Serialize + ?Sized>(&mut self, key: &[u8], v: &T) -> Result<()> {
        v.serialize(ValueSer::<W> {
            out: self.out,
            slot: Slot::Entry(key),
            depth: self.depth.nested(1),
            endian: PhantomData,
        })
    }

    fn end(self) {
        self.finish();
    }

    fn finish(self) -> &'a mut Vec<u8> {
        for _ in 0..self.ends {
            put_tag(self.out, Tag::End);
        }
        self.out
    }

    fn key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<()> {
        let key = key.serialize(TextSer::KEY)?;
        if !self.seen.insert(Key::from(key.as_slice())) {
            return Err(duplicate_key(&key));
        }
        self.key = Some(key);
        Ok(())
    }

    fn value<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        let key = self.key.take().unwrap_or_default();
        self.entry(&key, v)
    }
}

impl<W: Wire + 'static> ser::SerializeStruct for CompoundSer<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, v: &T) -> Result<()> {
        self.field(key, v)
    }

    fn end(self) -> Result<()> {
        CompoundSer::end(self);
        Ok(())
    }
}

impl<W: Wire + 'static> ser::SerializeStructVariant for CompoundSer<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, v: &T) -> Result<()> {
        self.field(key, v)
    }

    fn end(self) -> Result<()> {
        CompoundSer::end(self);
        Ok(())
    }
}

impl<W: Wire + 'static> ser::SerializeMap for CompoundSer<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<()> {
        self.key(key)
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        self.value(v)
    }

    fn end(self) -> Result<()> {
        CompoundSer::end(self);
        Ok(())
    }
}

pub(crate) enum TupleStructSer<'a, W> {
    List(SeqSer<'a, W>),
    Compound(CompoundSer<'a, W>),
}

impl<'a, W: Wire + 'static> TupleStructSer<'a, W> {
    fn field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        match self {
            TupleStructSer::List(seq) => seq.element(v),
            TupleStructSer::Compound(c) => {
                let key = c.index.to_string();
                c.index += 1;
                c.entry(key.as_bytes(), v)
            }
        }
    }

    fn finish(self) -> Result<&'a mut Vec<u8>> {
        match self {
            TupleStructSer::List(seq) => seq.finish(),
            TupleStructSer::Compound(c) => Ok(c.finish()),
        }
    }
}

impl<W: Wire + 'static> ser::SerializeTupleStruct for TupleStructSer<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        self.field(v)
    }

    fn end(self) -> Result<()> {
        self.finish().map(drop)
    }
}

macro_rules! nums {
    ($($method:ident($t:ty) => |$v:ident| $head:expr, $num:expr;)*) => {$(
        fn $method(self, $v: $t) -> Result<()> {
            self.num($head, $num)
        }
    )*};
}

impl<'a, W: Wire + 'static> ser::Serializer for ValueSer<'a, W> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = SeqSer<'a, W>;
    type SerializeTuple = SeqSer<'a, W>;
    type SerializeTupleStruct = TupleStructSer<'a, W>;
    type SerializeTupleVariant = SeqSer<'a, W>;
    type SerializeMap = CompoundSer<'a, W>;
    type SerializeStruct = CompoundSer<'a, W>;
    type SerializeStructVariant = CompoundSer<'a, W>;

    nums! {
        serialize_bool(bool) => |v| Head::Tag(Tag::Byte), i8::from(v);
        serialize_i8(i8) => |v| Head::Tag(Tag::Byte), v;
        serialize_u8(u8) => |v| Head::U8, v.cast_signed();
        serialize_i16(i16) => |v| Head::Tag(Tag::Short), v;
        serialize_u16(u16) => |v| Head::Tag(Tag::Short), v.cast_signed();
        serialize_i32(i32) => |v| Head::Tag(Tag::Int), v;
        serialize_u32(u32) => |v| Head::Tag(Tag::Int), v.cast_signed();
        serialize_i64(i64) => |v| Head::Tag(Tag::Long), v;
        serialize_u64(u64) => |v| Head::Tag(Tag::Long), v.cast_signed();
        serialize_f32(f32) => |v| Head::Tag(Tag::Float), v;
        serialize_f64(f64) => |v| Head::Tag(Tag::Double), v;
    }

    fn serialize_i128(self, _: i128) -> Result<()> {
        Err(no_tag("i128"))
    }

    fn serialize_u128(self, _: u128) -> Result<()> {
        Err(no_tag("u128"))
    }

    fn serialize_char(self, _: char) -> Result<()> {
        Err(no_tag("char"))
    }

    fn serialize_str(mut self, v: &str) -> Result<()> {
        self.begin(Head::Tag(Tag::String))?;
        put_str::<W>(self.out, v.as_bytes())
    }

    fn serialize_bytes(mut self, v: &[u8]) -> Result<()> {
        self.begin(Head::Tag(Tag::ByteArray))?;
        put_byte_array::<W>(self.out, v)
    }

    fn serialize_none(self) -> Result<()> {
        match self.slot {
            Slot::Entry(_) => Ok(()),
            _ => Err(none_here()),
        }
    }

    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> Result<()> {
        v.serialize(self)
    }

    fn serialize_unit(self) -> Result<()> {
        Err(no_tag("()"))
    }

    fn serialize_unit_struct(self, _: &'static str) -> Result<()> {
        self.compound()?.end();
        Ok(())
    }

    fn serialize_unit_variant(self, _: &'static str, _: u32, variant: &'static str) -> Result<()> {
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        mut self,
        name: &'static str,
        v: &T,
    ) -> Result<()> {
        match name {
            INT_ARRAY => {
                let ints = v.serialize(ArraySer::<i32>::new())?;
                self.begin(Head::Tag(Tag::IntArray))?;
                put_num_array::<W, i32>(self.out, &ints)
            }
            LONG_ARRAY => {
                let longs = v.serialize(ArraySer::<i64>::new())?;
                self.begin(Head::Tag(Tag::LongArray))?;
                put_num_array::<W, i64>(self.out, &longs)
            }
            STRING => {
                let bytes = v.serialize(TextSer::STRING)?;
                self.begin(Head::Tag(Tag::String))?;
                put_str::<W>(self.out, &bytes)
            }
            _ => v.serialize(self),
        }
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        v: &T,
    ) -> Result<()> {
        let mut c = self.compound()?;
        let start = c.out.len();
        c.entry(variant.as_bytes(), v)?;
        if c.out.len() == start {
            return Err(none_here());
        }
        c.end();
        Ok(())
    }

    fn serialize_seq(self, len: Option<usize>) -> Result<SeqSer<'a, W>> {
        Ok(self.seq(len))
    }

    fn serialize_tuple(self, len: usize) -> Result<SeqSer<'a, W>> {
        Ok(self.seq(Some(len)))
    }

    fn serialize_tuple_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<TupleStructSer<'a, W>> {
        let Some(elem) = list_of(name) else {
            return Ok(TupleStructSer::Compound(self.compound()?));
        };
        let mut seq = self.seq(Some(len));
        seq.state.decide(seq.out, SeqKind::List(elem))?;
        Ok(TupleStructSer::List(seq))
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<SeqSer<'a, W>> {
        let c = self.compound()?;
        Ok(SeqSer {
            out: c.out,
            state: SeqState::new(
                Slot::Entry(variant.as_bytes()),
                c.depth.nested(1),
                Some(len),
            ),
            ends: 1,
        })
    }

    fn serialize_map(self, _: Option<usize>) -> Result<CompoundSer<'a, W>> {
        self.compound()
    }

    fn serialize_struct(self, name: &'static str, _: usize) -> Result<CompoundSer<'a, W>> {
        if name == NAMED {
            return Err(named_off_root());
        }
        self.compound()
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<CompoundSer<'a, W>> {
        let mut c = self.compound()?;
        put_tag(c.out, Tag::Compound);
        put_str::<W>(c.out, variant.as_bytes())?;
        c.depth = c.depth.nested(1);
        c.depth.check()?;
        c.ends = 2;
        Ok(c)
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

pub(crate) struct RootSer<'a, W> {
    out: &'a mut Vec<u8>,
    depth: Depth,
    endian: PhantomData<W>,
}

impl<'a, W: Wire + 'static> RootSer<'a, W> {
    pub(crate) fn new(out: &'a mut Vec<u8>, max_depth: usize) -> Self {
        RootSer {
            out,
            depth: Depth::new(max_depth),
            endian: PhantomData,
        }
    }

    fn value(self) -> ValueSer<'a, W> {
        ValueSer {
            out: self.out,
            slot: Slot::Root(b""),
            depth: self.depth,
            endian: PhantomData,
        }
    }
}

pub(crate) enum RootStruct<'a, W> {
    Named {
        out: &'a mut Vec<u8>,
        depth: Depth,
        name: Vec<u8>,
        written: bool,
    },
    Plain(CompoundSer<'a, W>),
}

impl<'a, W: Wire + 'static> RootStruct<'a, W> {
    fn field<T: Serialize + ?Sized>(&mut self, key: &'static str, v: &T) -> Result<()> {
        match self {
            RootStruct::Plain(c) => c.field(key, v),
            RootStruct::Named {
                out,
                depth,
                name,
                written,
            } => {
                if key == "name" {
                    *name = v.serialize(TextSer::STRING)?;
                    return Ok(());
                }
                *written = true;
                v.serialize(ValueSer::<W> {
                    out,
                    slot: Slot::Root(name.as_slice()),
                    depth: *depth,
                    endian: PhantomData,
                })
            }
        }
    }

    fn finish(self) -> Result<&'a mut Vec<u8>> {
        match self {
            RootStruct::Plain(c) => Ok(c.finish()),
            RootStruct::Named {
                out, written: true, ..
            } => Ok(out),
            RootStruct::Named { .. } => Err(ser::Error::custom("a `Named` without a value")),
        }
    }
}

impl<W: Wire + 'static> ser::SerializeStruct for RootStruct<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, v: &T) -> Result<()> {
        self.field(key, v)
    }

    fn end(self) -> Result<()> {
        self.finish().map(drop)
    }
}

pub(crate) enum Open<'a, W> {
    Seq(SeqSer<'a, W>),
    TupleStruct(TupleStructSer<'a, W>),
    Map(CompoundSer<'a, W>),
    Struct(RootStruct<'a, W>),
}

const KIND: &str = "serde calls only the methods of the kind it opened";

impl<'a, W: Wire + 'static> Open<'a, W> {
    pub(crate) fn element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        match self {
            Open::Seq(seq) => seq.element(v),
            Open::TupleStruct(t) => t.field(v),
            Open::Map(_) | Open::Struct(_) => unreachable!("{KIND}"),
        }
    }

    pub(crate) fn field<T: Serialize + ?Sized>(&mut self, key: &'static str, v: &T) -> Result<()> {
        match self {
            Open::Map(c) => c.field(key, v),
            Open::Struct(s) => s.field(key, v),
            Open::Seq(_) | Open::TupleStruct(_) => unreachable!("{KIND}"),
        }
    }

    pub(crate) fn key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<()> {
        match self {
            Open::Map(c) => c.key(key),
            _ => unreachable!("{KIND}"),
        }
    }

    pub(crate) fn value<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        match self {
            Open::Map(c) => c.value(v),
            _ => unreachable!("{KIND}"),
        }
    }

    pub(crate) fn finish(self) -> Result<&'a mut Vec<u8>> {
        match self {
            Open::Seq(seq) => seq.finish(),
            Open::TupleStruct(t) => t.finish(),
            Open::Map(c) => Ok(c.finish()),
            Open::Struct(s) => s.finish(),
        }
    }
}

macro_rules! forward {
    ($($method:ident($($arg:ident: $t:ty),*) -> $ret:ty;)*) => {$(
        fn $method(self, $($arg: $t),*) -> Result<$ret> {
            self.value().$method($($arg),*)
        }
    )*};
}

impl<'a, W: Wire + 'static> ser::Serializer for RootSer<'a, W> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = SeqSer<'a, W>;
    type SerializeTuple = SeqSer<'a, W>;
    type SerializeTupleStruct = TupleStructSer<'a, W>;
    type SerializeTupleVariant = SeqSer<'a, W>;
    type SerializeMap = CompoundSer<'a, W>;
    type SerializeStruct = RootStruct<'a, W>;
    type SerializeStructVariant = CompoundSer<'a, W>;

    forward! {
        serialize_bool(v: bool) -> ();
        serialize_i8(v: i8) -> ();
        serialize_i16(v: i16) -> ();
        serialize_i32(v: i32) -> ();
        serialize_i64(v: i64) -> ();
        serialize_i128(v: i128) -> ();
        serialize_u8(v: u8) -> ();
        serialize_u16(v: u16) -> ();
        serialize_u32(v: u32) -> ();
        serialize_u64(v: u64) -> ();
        serialize_u128(v: u128) -> ();
        serialize_f32(v: f32) -> ();
        serialize_f64(v: f64) -> ();
        serialize_char(v: char) -> ();
        serialize_str(v: &str) -> ();
        serialize_bytes(v: &[u8]) -> ();
        serialize_unit() -> ();
        serialize_unit_struct(name: &'static str) -> ();
        serialize_unit_variant(name: &'static str, index: u32, variant: &'static str) -> ();
        serialize_seq(len: Option<usize>) -> SeqSer<'a, W>;
        serialize_tuple(len: usize) -> SeqSer<'a, W>;
        serialize_tuple_struct(name: &'static str, len: usize) -> TupleStructSer<'a, W>;
        serialize_tuple_variant(name: &'static str, index: u32, variant: &'static str, len: usize) -> SeqSer<'a, W>;
        serialize_map(len: Option<usize>) -> CompoundSer<'a, W>;
        serialize_struct_variant(name: &'static str, index: u32, variant: &'static str, len: usize) -> CompoundSer<'a, W>;
    }

    fn serialize_none(self) -> Result<()> {
        put_tag(self.out, Tag::End);
        Ok(())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> Result<()> {
        v.serialize(self)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        v: &T,
    ) -> Result<()> {
        match name {
            INT_ARRAY | LONG_ARRAY | STRING => self.value().serialize_newtype_struct(name, v),
            _ => v.serialize(self),
        }
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        v: &T,
    ) -> Result<()> {
        self.value()
            .serialize_newtype_variant(name, index, variant, v)
    }

    fn serialize_struct(self, name: &'static str, len: usize) -> Result<RootStruct<'a, W>> {
        if name == NAMED {
            return Ok(RootStruct::Named {
                out: self.out,
                depth: self.depth,
                name: Vec::new(),
                written: false,
            });
        }
        Ok(RootStruct::Plain(self.value().serialize_struct(name, len)?))
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}
