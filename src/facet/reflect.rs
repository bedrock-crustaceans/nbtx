use std::any::TypeId;
use std::borrow::Cow;

use bstr::BString;
#[cfg(binary)]
use facet::Facet;
use facet_core::{
    Def, Field, KnownPointer, ScalarType, Shape, StructType, Type, UserType, Variant,
};
use facet_reflect::{HasFields, Partial, Peek, PeekListLikeIter, PeekSetIter, PeekStruct};

#[cfg(binary)]
use crate::Named;
use crate::error::duplicate_key;
use crate::{ByteArray, Compound, Error, ErrorKind, IntArray, List, LongArray, Tag, Value};

pub(crate) type Part<'f> = Partial<'f, true>;

pub(crate) enum Step<'f, T> {
    Child(Part<'f>, T),
    Done(Part<'f>),
}

pub(crate) fn size_of_shape(shape: &Shape) -> usize {
    shape.layout.sized_layout().map_or(0, |l| l.size())
}

pub(crate) fn unsupported(shape: &Shape, reason: &'static str) -> Error {
    Error::new(ErrorKind::Unsupported {
        type_name: shape.type_identifier,
        reason,
    })
}

pub(crate) fn unknown_field(shape: &Shape, key: &[u8]) -> Error {
    Error::new(ErrorKind::UnknownField {
        field: bstr::BStr::new(key).to_string(),
        container: Some(shape.type_identifier),
    })
}

pub(crate) fn missing_field(shape: &Shape, field: &'static str) -> Error {
    Error::new(ErrorKind::MissingField {
        field,
        container: Some(shape.type_identifier),
    })
}

fn invalid_attribute(
    container: &Shape,
    field: Option<&'static str>,
    attribute: &'static str,
    reason: &'static str,
) -> Error {
    Error::new(ErrorKind::InvalidAttribute {
        container: container.type_identifier,
        field,
        attribute,
        reason,
    })
}

fn none_unsupported(shape: &Shape) -> Error {
    unsupported(shape, "a `None` here has no NBT representation")
}

pub(crate) fn is_bstring(shape: &Shape) -> bool {
    shape.id == TypeId::of::<BString>()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SeqKind {
    List,
    Array(usize),
    Slice,
    Set,
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Value,
    List,
    Compound,
    BString,
    ByteArray,
    IntArray,
    LongArray,
    Scalar(ScalarType),
    Option(&'static Shape),
    Pointer(&'static Shape),
    Transparent,
    Seq(SeqKind, &'static Shape),
    Map(&'static Shape, &'static Shape),
    Struct(&'static StructType),
    Enum,
}

fn proxy_unsupported(shape: &Shape) -> Error {
    unsupported(shape, "`proxy` is not supported")
}

pub(crate) fn kind(shape: &'static Shape) -> Result<Kind, Error> {
    if shape.proxy.is_some() {
        return Err(proxy_unsupported(shape));
    }
    let id = shape.id.get();
    if id == TypeId::of::<Value>() {
        return Ok(Kind::Value);
    }
    if id == TypeId::of::<List>() {
        return Ok(Kind::List);
    }
    if id == TypeId::of::<Compound>() {
        return Ok(Kind::Compound);
    }
    if id == TypeId::of::<BString>() {
        return Ok(Kind::BString);
    }
    if id == TypeId::of::<ByteArray>() {
        return Ok(Kind::ByteArray);
    }
    if id == TypeId::of::<IntArray>() {
        return Ok(Kind::IntArray);
    }
    if id == TypeId::of::<LongArray>() {
        return Ok(Kind::LongArray);
    }
    if let Def::Option(def) = shape.def {
        return Ok(Kind::Option(def.t()));
    }
    if let Some(scalar) = ScalarType::try_from_shape(shape) {
        return if scalar_tag(scalar).is_some() {
            Ok(Kind::Scalar(scalar))
        } else {
            Err(unsupported(shape, "NBT has no tag for this scalar"))
        };
    }
    match shape.def {
        Def::Pointer(def) => {
            return match (def.known, def.pointee()) {
                (
                    Some(
                        KnownPointer::Box
                        | KnownPointer::Rc
                        | KnownPointer::Arc
                        | KnownPointer::Cow
                        | KnownPointer::SharedReference,
                    ),
                    Some(pointee),
                ) => Ok(Kind::Pointer(pointee)),
                _ => Err(unsupported(
                    shape,
                    "only Box, Rc, Arc, Cow and & are supported",
                )),
            };
        }
        Def::List(def) => return Ok(Kind::Seq(SeqKind::List, def.t())),
        Def::Array(def) => return Ok(Kind::Seq(SeqKind::Array(def.n), def.t())),
        Def::Slice(def) => return Ok(Kind::Seq(SeqKind::Slice, def.t())),
        Def::Set(def) => return Ok(Kind::Seq(SeqKind::Set, def.t())),
        Def::Map(def) => return Ok(Kind::Map(def.k(), def.v())),
        _ => {}
    }
    match shape.ty {
        Type::User(UserType::Struct(_)) if shape.inner.is_some() => Ok(Kind::Transparent),
        Type::User(UserType::Struct(ref st)) => Ok(Kind::Struct(st)),
        Type::User(UserType::Enum(_)) => Ok(Kind::Enum),
        _ => Err(unsupported(shape, "it has no NBT representation")),
    }
}

pub(crate) fn scalar_tag(scalar: ScalarType) -> Option<Tag> {
    Some(match scalar {
        ScalarType::Bool | ScalarType::I8 | ScalarType::U8 => Tag::Byte,
        ScalarType::I16 | ScalarType::U16 => Tag::Short,
        ScalarType::I32 | ScalarType::U32 => Tag::Int,
        ScalarType::I64 | ScalarType::U64 => Tag::Long,
        ScalarType::F32 => Tag::Float,
        ScalarType::F64 => Tag::Double,
        ScalarType::Str | ScalarType::String | ScalarType::CowStr => Tag::String,
        _ => return None,
    })
}

pub(crate) fn tag_of_shape(shape: &'static Shape) -> Option<Tag> {
    let mut shape = shape;
    loop {
        shape = match kind(shape).ok()? {
            Kind::Option(inner) | Kind::Pointer(inner) => inner,
            Kind::Transparent => shape.inner?,
            Kind::Value => return None,
            Kind::List => return Some(Tag::List),
            Kind::Compound | Kind::Map(..) | Kind::Struct(_) => return Some(Tag::Compound),
            Kind::BString => return Some(Tag::String),
            Kind::ByteArray => return Some(Tag::ByteArray),
            Kind::IntArray => return Some(Tag::IntArray),
            Kind::LongArray => return Some(Tag::LongArray),
            Kind::Scalar(scalar) => return scalar_tag(scalar),
            Kind::Seq(_, elem) => return Some(seq_tag(elem)),
            Kind::Enum => return enum_tag(shape).ok(),
        };
    }
}

pub(crate) fn seq_tag(elem: &Shape) -> Tag {
    let id = elem.id.get();
    if id == TypeId::of::<u8>() {
        Tag::ByteArray
    } else {
        Tag::List
    }
}

pub(crate) fn check_seq_tag(
    elem: &Shape,
    tag: Tag,
    empty: bool,
    lenient: Lenient,
) -> Result<(), Error> {
    let expected = seq_tag(elem);
    let accepted = tag == expected
        || (tag == Tag::List && empty)
        || (lenient != Lenient::NONE
            && matches!(
                tag,
                Tag::List | Tag::ByteArray | Tag::IntArray | Tag::LongArray
            ));
    if accepted {
        Ok(())
    } else {
        Err(crate::error::unexpected_type(expected, tag))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumVec {
    U8,
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
}

impl NumVec {
    pub(crate) fn of(shape: &Shape) -> Option<NumVec> {
        let id = shape.id.get();
        Some(if id == TypeId::of::<Vec<u8>>() {
            NumVec::U8
        } else if id == TypeId::of::<Vec<i8>>() {
            NumVec::I8
        } else if id == TypeId::of::<Vec<i16>>() {
            NumVec::I16
        } else if id == TypeId::of::<Vec<i32>>() {
            NumVec::I32
        } else if id == TypeId::of::<Vec<i64>>() {
            NumVec::I64
        } else if id == TypeId::of::<Vec<f32>>() {
            NumVec::F32
        } else if id == TypeId::of::<Vec<f64>>() {
            NumVec::F64
        } else {
            return None;
        })
    }

    pub(crate) fn is_list(self) -> bool {
        self != NumVec::U8
    }

    #[cfg(binary)]
    pub(crate) fn elem_tag(self) -> Tag {
        match self {
            NumVec::U8 | NumVec::I8 => Tag::Byte,
            NumVec::I16 => Tag::Short,
            NumVec::I32 => Tag::Int,
            NumVec::I64 => Tag::Long,
            NumVec::F32 => Tag::Float,
            NumVec::F64 => Tag::Double,
        }
    }
}

pub(crate) fn deref<'m, 'f>(peek: Peek<'m, 'f>, shape: &Shape) -> Result<Peek<'m, 'f>, Error> {
    let mut peek = peek;
    while let Def::Pointer(_) = peek.shape().def {
        if ScalarType::try_from_shape(peek.shape()).is_some() {
            break;
        }
        peek = peek
            .into_pointer()
            .map_err(reflect_err)?
            .borrow_inner()
            .ok_or_else(|| unsupported(shape, "the pointer cannot be borrowed"))?;
    }
    Ok(peek)
}

pub(crate) fn transparent_inner<'m, 'f>(peek: Peek<'m, 'f>) -> Result<Peek<'m, 'f>, Error> {
    let shape = peek.shape();
    let st = peek.into_struct().map_err(reflect_err)?;
    check_fields(shape, st.ty())?;
    st.field(transparent_field(shape, st.ty()))
        .map_err(reflect_err)
}

fn transparent_field(shape: &Shape, st: &StructType) -> usize {
    st.fields
        .iter()
        .position(|f| Some(f.shape()) == shape.inner)
        .unwrap_or(0)
}

pub(crate) fn transparent_lenient(shape: &'static Shape) -> Result<Lenient, Error> {
    let Type::User(UserType::Struct(ref st)) = shape.ty else {
        return Ok(Lenient::NONE);
    };
    check_fields(shape, st)?;
    match st.fields.get(transparent_field(shape, st)) {
        Some(field) => Lenient::of_field(shape, field),
        None => Ok(Lenient::NONE),
    }
}

pub(crate) fn str_bytes<'m>(peek: Peek<'m, '_>) -> Result<&'m [u8], Error> {
    let shape = peek.shape();
    let mut peek = deref(peek, shape)?;
    while peek.shape().inner.is_some()
        && let Ok(Kind::Transparent) = kind(peek.shape())
    {
        peek = deref(transparent_inner(peek)?, shape)?;
    }
    if is_bstring(peek.shape()) {
        return Ok(peek.get::<BString>().map_err(reflect_err)?.as_slice());
    }
    peek.as_str()
        .map(str::as_bytes)
        .ok_or_else(|| unsupported(shape, "expected a string"))
}

#[derive(Clone, Copy)]
pub(crate) enum ScalarOut<'m> {
    Num(WireScalar),
    Str(&'m str),
}

impl ScalarOut<'_> {
    pub(crate) fn into_value(self) -> Value {
        match self {
            ScalarOut::Num(wire) => wire.into_value(),
            ScalarOut::Str(s) => Value::String(BString::from(s)),
        }
    }
}

pub(crate) fn scalar_out<'m>(
    peek: Peek<'m, '_>,
    scalar: ScalarType,
) -> Result<ScalarOut<'m>, Error> {
    macro_rules! get {
        ($t:ty) => {
            *peek.get::<$t>().map_err(reflect_err)?
        };
    }
    Ok(ScalarOut::Num(match scalar {
        ScalarType::Bool => WireScalar::Byte(i8::from(get!(bool))),
        ScalarType::I8 => WireScalar::Byte(get!(i8)),
        ScalarType::U8 => WireScalar::Byte(get!(u8).cast_signed()),
        ScalarType::I16 => WireScalar::Short(get!(i16)),
        ScalarType::U16 => WireScalar::Short(get!(u16).cast_signed()),
        ScalarType::I32 => WireScalar::Int(get!(i32)),
        ScalarType::U32 => WireScalar::Int(get!(u32).cast_signed()),
        ScalarType::I64 => WireScalar::Long(get!(i64)),
        ScalarType::U64 => WireScalar::Long(get!(u64).cast_signed()),
        ScalarType::F32 => WireScalar::Float(get!(f32)),
        ScalarType::F64 => WireScalar::Double(get!(f64)),
        _ => {
            return peek
                .as_str()
                .map(ScalarOut::Str)
                .ok_or_else(|| unsupported(peek.shape(), "expected a string"));
        }
    }))
}

pub(crate) fn set_scalar<'f>(
    p: Part<'f>,
    shape: &Shape,
    scalar: ScalarType,
    wire: WireScalar,
) -> Result<Part<'f>, Error> {
    match (scalar, wire) {
        (ScalarType::Bool, WireScalar::Byte(v)) => p.set(v != 0),
        (ScalarType::I8, WireScalar::Byte(v)) => p.set(v),
        (ScalarType::U8, WireScalar::Byte(v)) => p.set(v.cast_unsigned()),
        (ScalarType::I16, WireScalar::Short(v)) => p.set(v),
        (ScalarType::U16, WireScalar::Short(v)) => p.set(v.cast_unsigned()),
        (ScalarType::I32, WireScalar::Int(v)) => p.set(v),
        (ScalarType::U32, WireScalar::Int(v)) => p.set(v.cast_unsigned()),
        (ScalarType::I64, WireScalar::Long(v)) => p.set(v),
        (ScalarType::U64, WireScalar::Long(v)) => p.set(v.cast_unsigned()),
        (ScalarType::F32, WireScalar::Float(v)) => p.set(v),
        (ScalarType::F64, WireScalar::Double(v)) => p.set(v),
        _ => {
            return Err(match scalar_tag(scalar) {
                Some(expected) => crate::error::unexpected_type(expected, wire.tag()),
                None => unsupported(shape, "NBT has no tag for this scalar"),
            });
        }
    }
    .map_err(reflect_err)
}

pub(crate) fn set_str<'f>(
    p: Part<'f>,
    shape: &'static Shape,
    bytes: Vec<u8>,
) -> Result<Part<'f>, Error> {
    if is_bstring(shape) {
        return p.set(BString::from(bytes)).map_err(reflect_err);
    }
    match ScalarType::try_from_shape(shape) {
        Some(ScalarType::String) => p.set(utf8(bytes)?).map_err(reflect_err),
        Some(ScalarType::CowStr) => p
            .set(Cow::<'static, str>::Owned(utf8(bytes)?))
            .map_err(reflect_err),
        Some(ScalarType::Str) => Err(unsupported(
            shape,
            "borrowed strings cannot be decoded, use `String`",
        )),
        _ => match shape.def {
            Def::Pointer(def) if def.constructible_from_pointee() => {
                let p = p.begin_smart_ptr().map_err(reflect_err)?;
                let inner = p.shape();
                set_str(p, inner, bytes)?.end().map_err(reflect_err)
            }
            _ if matches!(kind(shape), Ok(Kind::Transparent)) => {
                transparent_lenient(shape)?;
                let p = p.begin_inner().map_err(reflect_err)?;
                let inner = p.shape();
                set_str(p, inner, bytes)?.end().map_err(reflect_err)
            }
            _ => Err(unsupported(shape, "map keys must be strings")),
        },
    }
}

fn utf8(bytes: Vec<u8>) -> Result<String, Error> {
    String::from_utf8(bytes).map_err(|e| invalid_utf8(e.utf8_error()))
}

fn for_each_field<'m, 'f>(
    st: PeekStruct<'m, 'f>,
    shape: &'static Shape,
    f: &mut dyn FnMut(&'m [u8], Entry<'m, 'f>) -> Result<(), Error>,
) -> Result<(), Error> {
    if !has_flatten(st.ty()) {
        return walk_fields(st, shape, f);
    }
    let mut seen = std::collections::HashSet::new();
    walk_fields(st, shape, &mut |key, value| {
        if !seen.insert(key) {
            return Err(duplicate_key(key));
        }
        f(key, value)
    })
}

pub(crate) fn collect_fields<'m, 'f>(
    peek: Peek<'m, 'f>,
    entries: &mut Vec<(&'m [u8], Entry<'m, 'f>)>,
) -> (usize, Option<Error>) {
    let start = entries.len();
    let shape = peek.shape();
    let error = peek
        .into_struct()
        .map_err(reflect_err)
        .and_then(|st| {
            for_each_field(st, shape, &mut |key, value| {
                entries.push((key, value));
                Ok(())
            })
        })
        .err();
    entries[start..].reverse();
    (entries.len() - start, error)
}

fn walk_fields<'m, 'f>(
    st: PeekStruct<'m, 'f>,
    shape: &'static Shape,
    f: &mut dyn FnMut(&'m [u8], Entry<'m, 'f>) -> Result<(), Error>,
) -> Result<(), Error> {
    let fields = st.ty().fields;
    check_fields(shape, st.ty())?;
    let kept = if fields.iter().any(|fl| fl.skip_serializing_if.is_some()) {
        check_skip_predicates(shape, st.ty())?;
        Some(kept_fields(st))
    } else {
        None
    };
    for (i, field) in fields.iter().enumerate() {
        if field.should_skip_serializing_unconditional() {
            continue;
        }
        let value = st.field(i).map_err(reflect_err)?;
        if field.skip_serializing_if.is_some()
            && let Some(kept) = &kept
            && !is_kept(kept, field, value)?
        {
            continue;
        }
        let Some(value) = unwrap_option(value)? else {
            continue;
        };
        if field.is_flattened() {
            flatten_into(value, shape, f)?;
        } else {
            f(field.effective_name().as_bytes(), Entry::Peek(value))?;
        }
    }
    Ok(())
}

pub(crate) enum PeekItems<'m, 'f> {
    List(PeekListLikeIter<'m, 'f>),
    Set(PeekSetIter<'m, 'f>),
}

impl<'m, 'f> PeekItems<'m, 'f> {
    pub(crate) fn of(peek: Peek<'m, 'f>, seq: SeqKind) -> Result<(usize, Self), Error> {
        Ok(if seq == SeqKind::Set {
            let set = peek.into_set().map_err(reflect_err)?;
            (set.len(), PeekItems::Set(set.iter()))
        } else {
            let list = peek.into_list_like().map_err(reflect_err)?;
            (list.len(), PeekItems::List(list.iter()))
        })
    }
}

impl<'m, 'f> Iterator for PeekItems<'m, 'f> {
    type Item = Peek<'m, 'f>;

    fn next(&mut self) -> Option<Peek<'m, 'f>> {
        match self {
            PeekItems::List(items) => items.next(),
            PeekItems::Set(items) => items.next(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Entry<'m, 'f> {
    Peek(Peek<'m, 'f>),
    Value(&'m Value),
}

fn flatten_into<'m, 'f>(
    value: Peek<'m, 'f>,
    container: &'static Shape,
    f: &mut dyn FnMut(&'m [u8], Entry<'m, 'f>) -> Result<(), Error>,
) -> Result<(), Error> {
    let value = deref(value, container)?;
    let shape = value.shape();
    match kind(shape)? {
        Kind::Compound => {
            for (k, v) in value.get::<Compound>().map_err(reflect_err)? {
                f(k.as_bytes(), Entry::Value(v))?;
            }
            Ok(())
        }
        Kind::Struct(_) => walk_fields(value.into_struct().map_err(reflect_err)?, shape, f),
        Kind::Map(..) => {
            for (k, v) in value.into_map().map_err(reflect_err)?.iter() {
                let Some(v) = unwrap_option(v)? else {
                    continue;
                };
                f(str_bytes(k)?, Entry::Peek(v))?;
            }
            Ok(())
        }
        _ => Err(flatten_unsupported(container)),
    }
}

fn flatten_unsupported(container: &Shape) -> Error {
    unsupported(
        container,
        "only structs, maps and `Compound`s can be flattened",
    )
}

fn misplaced_attribute(
    shape: &Shape,
    field: Option<&'static str>,
    attribute: &'static str,
) -> Error {
    let reason = if attribute == "lenient_width" {
        "it belongs on a field or an enum, not on a struct"
    } else {
        "it belongs on an enum"
    };
    invalid_attribute(shape, field, attribute, reason)
}

pub(crate) fn check_fields(shape: &'static Shape, st: &StructType) -> Result<(), Error> {
    if let Some(attr) = shape.attributes.iter().find(|a| a.ns() == Some("nbt")) {
        return Err(misplaced_attribute(shape, None, attr.key()));
    }
    for field in st.fields {
        if field.has_proxy()
            && !(field.should_skip_serializing_unconditional() && field.should_skip_deserializing())
        {
            return Err(proxy_unsupported(shape));
        }
        if field.get_attr(Some("nbt"), "variant_as").is_some() {
            return Err(misplaced_attribute(shape, Some(field.name), "variant_as"));
        }
        Lenient::of_field(shape, field)?;
    }
    if has_flatten(st) {
        check_flatten(shape, st)?;
    }
    Ok(())
}

fn check_flatten(shape: &'static Shape, st: &StructType) -> Result<(), Error> {
    check_flatten_within(shape, st, &mut vec![shape])
}

fn check_flatten_within(
    shape: &'static Shape,
    st: &StructType,
    outer: &mut Vec<&'static Shape>,
) -> Result<(), Error> {
    for field in st.fields.iter().filter(|f| f.is_flattened()) {
        let mut inner = field.shape();
        while let Ok(Kind::Option(t) | Kind::Pointer(t)) = kind(inner) {
            inner = t;
        }
        match kind(inner) {
            Ok(Kind::Struct(nested)) => {
                if outer.iter().any(|s| s.id == inner.id) {
                    return Err(unsupported(shape, "a struct cannot flatten itself"));
                }
                outer.push(inner);
                check_flatten_within(inner, nested, outer)?;
                outer.pop();
            }
            Ok(Kind::Compound | Kind::Map(..)) => {}
            _ => return Err(flatten_unsupported(shape)),
        }
    }
    Ok(())
}

fn check_skip_predicates(container: &'static Shape, st: &StructType) -> Result<(), Error> {
    for field in serialized_flattened(st) {
        if !facet_reports_fields(container, field.shape())? && field.skip_serializing_if.is_some() {
            return Err(unsupported(
                container,
                "`skip_serializing_if` cannot be used on a field that flattens an `Option` of a pointer",
            ));
        }
    }
    Ok(())
}

fn serialized_flattened(st: &StructType) -> impl Iterator<Item = &'static Field> {
    st.fields
        .iter()
        .filter(|f| f.is_flattened() && !f.should_skip_serializing_unconditional())
}

fn facet_reports_fields(container: &'static Shape, shape: &'static Shape) -> Result<bool, Error> {
    let mut inner = shape;
    let optional = if let Kind::Option(some) = kind(shape)? {
        inner = some;
        true
    } else {
        while let Kind::Pointer(pointee) = kind(inner)? {
            inner = pointee;
        }
        false
    };
    match kind(inner)? {
        Kind::Struct(st) => {
            let mut hidden = false;
            for field in serialized_flattened(st) {
                hidden |= !facet_reports_fields(container, field.shape())?;
            }
            Ok(!hidden
                || st.fields.iter().any(|f| {
                    !f.is_flattened()
                        && !f.should_skip_serializing_unconditional()
                        && f.skip_serializing_if.is_none()
                }))
        }
        Kind::Compound => Ok(true),
        Kind::Map(..) if optional || inner.id == shape.id => Ok(true),
        _ if optional => Ok(false),
        _ => Err(unsupported(
            container,
            "`skip_serializing_if` cannot be used beside a flattened pointer to a map or `Option`",
        )),
    }
}

fn address(peek: Peek) -> usize {
    peek.data().as_byte_ptr().addr()
}

fn kept_fields(st: PeekStruct<'_, '_>) -> Vec<usize> {
    let mut kept: Vec<_> = st
        .fields_for_serialize()
        .map(|(_, peek)| address(peek))
        .collect();
    kept.sort_unstable();
    kept
}

fn is_kept(kept: &[usize], field: &Field, value: Peek) -> Result<bool, Error> {
    let is_kept = |at: usize| kept.binary_search(&at).is_ok();
    if !field.is_flattened() {
        return Ok(is_kept(address(value)));
    }
    let mut found = false;
    flattened_addresses(value, &mut |at| found = found || is_kept(at))?;
    Ok(found)
}

fn flattened_addresses(value: Peek, f: &mut dyn FnMut(usize)) -> Result<(), Error> {
    let Some(value) = unwrap_option(value)? else {
        return Ok(());
    };
    let value = deref(value, value.shape())?;
    f(address(value));
    match kind(value.shape())? {
        Kind::Compound => {
            if let Ok(st) = value.into_struct() {
                for (_, field) in st.fields() {
                    f(address(field));
                }
            }
            for v in value.get::<Compound>().map_err(reflect_err)?.values() {
                f(address(Peek::new(v)));
            }
        }
        Kind::Map(..) => {
            for (_, v) in value.into_map().map_err(reflect_err)?.iter() {
                f(address(v));
            }
        }
        Kind::Struct(_) => {
            let st = value.into_struct().map_err(reflect_err)?;
            for (i, field) in st.ty().fields.iter().enumerate() {
                let inner = st.field(i).map_err(reflect_err)?;
                if field.is_flattened() {
                    flattened_addresses(inner, f)?;
                } else {
                    f(address(inner));
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn has_flatten(st: &StructType) -> bool {
    st.fields.iter().any(Field::is_flattened)
}

pub(crate) fn field_for_key(st: &StructType, key: &[u8]) -> Option<usize> {
    st.fields.iter().position(|f| {
        !f.is_flattened()
            && !f.should_skip_deserializing()
            && (f.effective_name().as_bytes() == key
                || f.alias.is_some_and(|a| a.as_bytes() == key))
    })
}

pub(crate) struct SetFields {
    low: u64,
    high: Vec<u64>,
}

impl SetFields {
    pub(crate) fn new() -> Self {
        SetFields {
            low: 0,
            high: Vec::new(),
        }
    }

    fn insert(&mut self, idx: usize) -> bool {
        let word = match idx / 64 {
            0 => &mut self.low,
            n => {
                if self.high.len() < n {
                    self.high.resize(n, 0);
                }
                &mut self.high[n - 1]
            }
        };
        let bit = 1u64 << (idx % 64);
        let fresh = *word & bit == 0;
        *word |= bit;
        fresh
    }

    pub(crate) fn contains(&self, idx: usize) -> bool {
        let word = match idx / 64 {
            0 => self.low,
            n => self.high.get(n - 1).copied().unwrap_or(0),
        };
        word & (1u64 << (idx % 64)) != 0
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.low == 0 && self.high.is_empty()
    }

    pub(crate) fn begin<'f>(
        &mut self,
        p: Part<'f>,
        idx: usize,
        key: &[u8],
    ) -> Result<Part<'f>, Error> {
        if !self.insert(idx) {
            return Err(duplicate_key(key));
        }
        p.begin_nth_field(idx).map_err(reflect_err)
    }
}

pub(crate) fn reject_borrowed_target(shape: &'static Shape) -> Result<(), Error> {
    if let Def::Pointer(def) = shape.def
        && let Some(pointee) = def.pointee()
    {
        let borrowed = match def.known {
            Some(KnownPointer::Cow) => pointee.id != TypeId::of::<str>(),
            Some(KnownPointer::SharedReference) => true,
            _ => false,
        };
        if borrowed {
            return Err(unsupported(
                shape,
                "decoding into a borrow is not supported, use an owned type",
            ));
        }
    }
    Ok(())
}

pub(crate) fn reject_misplaced_boxed_slice(shape: &'static Shape) -> Result<(), Error> {
    reject_borrowed_target(shape)?;
    if let Def::Pointer(def) = shape.def
        && matches!(
            def.known,
            Some(KnownPointer::Box | KnownPointer::Rc | KnownPointer::Arc)
        )
        && def
            .pointee()
            .is_some_and(|p| matches!(p.def, Def::Slice(_)))
    {
        return Err(unsupported(
            shape,
            "a boxed or shared slice decodes only as a struct field, use `Vec<T>`",
        ));
    }
    Ok(())
}

pub(crate) fn denies_unknown(shape: &Shape) -> bool {
    shape.has_deny_unknown_fields_attr()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VariantAs {
    Str,
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
}

impl VariantAs {
    pub(crate) fn of(shape: &Shape) -> Result<VariantAs, Error> {
        let attr = shape
            .attributes
            .iter()
            .find(|a| a.ns() == Some("nbt") && a.key() == "variant_as")
            .ok_or_else(|| {
                Error::new(ErrorKind::MissingVariantAs {
                    container: shape.type_identifier,
                })
            })?;
        let bad_mode = || {
            invalid_attribute(
                shape,
                None,
                "variant_as",
                "the mode must be one of u8, i8, u16, i16, u32, i32, u64, i64 or str",
            )
        };
        let mode = attr.get_as::<Shape>().ok_or_else(bad_mode)?;

        let id = mode.id.get();
        Ok(if id == TypeId::of::<str>() {
            VariantAs::Str
        } else if id == TypeId::of::<u8>() {
            VariantAs::U8
        } else if id == TypeId::of::<i8>() {
            VariantAs::I8
        } else if id == TypeId::of::<u16>() {
            VariantAs::U16
        } else if id == TypeId::of::<i16>() {
            VariantAs::I16
        } else if id == TypeId::of::<u32>() {
            VariantAs::U32
        } else if id == TypeId::of::<i32>() {
            VariantAs::I32
        } else if id == TypeId::of::<u64>() {
            VariantAs::U64
        } else if id == TypeId::of::<i64>() {
            VariantAs::I64
        } else {
            return Err(bad_mode());
        })
    }

    pub(crate) fn tag(self) -> Tag {
        match self {
            VariantAs::Str => Tag::String,
            VariantAs::U8 | VariantAs::I8 => Tag::Byte,
            VariantAs::U16 | VariantAs::I16 => Tag::Short,
            VariantAs::U32 | VariantAs::I32 => Tag::Int,
            VariantAs::U64 | VariantAs::I64 => Tag::Long,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            VariantAs::Str => "str",
            VariantAs::U8 => "u8",
            VariantAs::I8 => "i8",
            VariantAs::U16 => "u16",
            VariantAs::I16 => "i16",
            VariantAs::U32 => "u32",
            VariantAs::I32 => "i32",
            VariantAs::U64 => "u64",
            VariantAs::I64 => "i64",
        }
    }

    fn narrow(self, disc: i64) -> Option<WireScalar> {
        Some(match self {
            VariantAs::Str => return None,
            VariantAs::U8 => WireScalar::Byte(u8::try_from(disc).ok()?.cast_signed()),
            VariantAs::I8 => WireScalar::Byte(i8::try_from(disc).ok()?),
            VariantAs::U16 => WireScalar::Short(u16::try_from(disc).ok()?.cast_signed()),
            VariantAs::I16 => WireScalar::Short(i16::try_from(disc).ok()?),
            VariantAs::U32 => WireScalar::Int(u32::try_from(disc).ok()?.cast_signed()),
            VariantAs::I32 => WireScalar::Int(i32::try_from(disc).ok()?),
            VariantAs::U64 | VariantAs::I64 => WireScalar::Long(disc),
        })
    }
}

pub(crate) fn enum_tag(shape: &Shape) -> Result<Tag, Error> {
    Ok(VariantAs::of(shape)?.tag())
}

pub(crate) fn enum_out(peek: Peek) -> Result<ScalarOut<'static>, Error> {
    let shape = peek.shape();
    let en = peek.into_enum().map_err(reflect_err)?;
    let variant = en.active_variant().map_err(reflect_err)?;
    if !variant.data.fields.is_empty() {
        return Err(data_variant(shape));
    }

    let mode = VariantAs::of(shape)?;
    if mode == VariantAs::Str {
        return Ok(ScalarOut::Str(variant.effective_name()));
    }
    discriminant(shape, mode, variant).map(ScalarOut::Num)
}

fn discriminant(shape: &Shape, mode: VariantAs, variant: &Variant) -> Result<WireScalar, Error> {
    let disc = variant
        .discriminant
        .ok_or_else(|| unsupported(shape, "the enum has no discriminants"))?;
    mode.narrow(disc).ok_or_else(|| {
        Error::new(ErrorKind::DiscriminantOutOfRange {
            container: shape.type_identifier,
            variant: variant.name,
            discriminant: disc,
            mode: mode.name(),
        })
    })
}

fn unknown_variant(shape: &Shape, variant: String) -> Error {
    Error::new(ErrorKind::UnknownVariant {
        variant,
        container: Some(shape.type_identifier),
    })
}

pub(crate) fn select_named<'f>(p: Part<'f>, shape: &Shape, name: &[u8]) -> Result<Part<'f>, Error> {
    let unknown = || unknown_variant(shape, bstr::BStr::new(name).to_string());
    let name = std::str::from_utf8(name).map_err(|_| unknown())?;
    unit_only(p.select_variant_named(name).map_err(|_| unknown())?, shape)
}

pub(crate) fn select_disc<'f>(p: Part<'f>, shape: &Shape, widened: i64) -> Result<Part<'f>, Error> {
    let p = p
        .select_variant(widened)
        .map_err(|_| unknown_variant(shape, widened.to_string()))?;
    unit_only(p, shape)
}

fn unit_only<'f>(p: Part<'f>, shape: &Shape) -> Result<Part<'f>, Error> {
    match p.selected_variant() {
        Some(variant) if !variant.data.fields.is_empty() => Err(data_variant(shape)),
        _ => Ok(p),
    }
}

fn data_variant(shape: &Shape) -> Error {
    unsupported(shape, "enum variants with data are not supported")
}

pub(crate) fn select_wire<'f>(
    p: Part<'f>,
    shape: &Shape,
    mode: VariantAs,
    wire: WireScalar,
) -> Result<Part<'f>, Error> {
    let disc = match (mode, wire) {
        (VariantAs::U8, WireScalar::Byte(v)) => v.cast_unsigned().into(),
        (VariantAs::U16, WireScalar::Short(v)) => v.cast_unsigned().into(),
        (VariantAs::U32, WireScalar::Int(v)) => v.cast_unsigned().into(),
        (_, WireScalar::Byte(v)) => v.into(),
        (_, WireScalar::Short(v)) => v.into(),
        (_, WireScalar::Int(v)) => v.into(),
        (_, WireScalar::Long(v)) => v,
        (_, other) => return Err(crate::error::unexpected_type(mode.tag(), other.tag())),
    };
    select_disc(p, shape, disc)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WireScalar {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
}

impl std::fmt::Display for WireScalar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WireScalar::Byte(v) => write!(f, "{v}"),
            WireScalar::Short(v) => write!(f, "{v}"),
            WireScalar::Int(v) => write!(f, "{v}"),
            WireScalar::Long(v) => write!(f, "{v}"),
            WireScalar::Float(v) => write!(f, "{v}"),
            WireScalar::Double(v) => write!(f, "{v}"),
        }
    }
}

fn int_fits_float(v: i64, mantissa: u32) -> bool {
    let m = v.unsigned_abs();
    if m == 0 {
        return true;
    }
    (u64::BITS - m.leading_zeros()) - m.trailing_zeros() <= mantissa
}

const I64_LIMIT: f64 = 9_223_372_036_854_775_808.0;

fn float_to_i64(v: f64) -> Option<i64> {
    if !v.is_finite() || v.fract() != 0.0 || !(-I64_LIMIT..I64_LIMIT).contains(&v) {
        return None;
    }
    Some(v as i64)
}

impl WireScalar {
    pub(crate) fn tag(self) -> Tag {
        match self {
            WireScalar::Byte(_) => Tag::Byte,
            WireScalar::Short(_) => Tag::Short,
            WireScalar::Int(_) => Tag::Int,
            WireScalar::Long(_) => Tag::Long,
            WireScalar::Float(_) => Tag::Float,
            WireScalar::Double(_) => Tag::Double,
        }
    }

    pub(crate) fn into_value(self) -> Value {
        match self {
            WireScalar::Byte(v) => Value::Byte(v),
            WireScalar::Short(v) => Value::Short(v),
            WireScalar::Int(v) => Value::Int(v),
            WireScalar::Long(v) => Value::Long(v),
            WireScalar::Float(v) => Value::Float(v),
            WireScalar::Double(v) => Value::Double(v),
        }
    }

    fn to_i64(self) -> Option<i64> {
        Some(match self {
            WireScalar::Byte(v) => i64::from(v),
            WireScalar::Short(v) => i64::from(v),
            WireScalar::Int(v) => i64::from(v),
            WireScalar::Long(v) => v,
            WireScalar::Float(v) => float_to_i64(f64::from(v))?,
            WireScalar::Double(v) => float_to_i64(v)?,
        })
    }

    fn to_int<T: TryFrom<i64>>(self) -> Option<T> {
        T::try_from(self.to_i64()?).ok()
    }

    fn to_f32(self) -> Option<f32> {
        Some(match self {
            WireScalar::Byte(v) => f32::from(v),
            WireScalar::Short(v) => f32::from(v),
            WireScalar::Float(v) => v,
            WireScalar::Int(_) | WireScalar::Long(_) => {
                let v = self.to_i64()?;
                if !int_fits_float(v, f32::MANTISSA_DIGITS) {
                    return None;
                }
                #[allow(clippy::cast_precision_loss)]
                let out = v as f32;
                out
            }
            WireScalar::Double(v) => {
                let narrowed = v as f32;
                #[allow(clippy::float_cmp)]
                let exact = f64::from(narrowed) == v;
                if !v.is_nan() && !exact {
                    return None;
                }
                narrowed
            }
        })
    }

    fn to_f64(self) -> Option<f64> {
        Some(match self {
            WireScalar::Byte(v) => f64::from(v),
            WireScalar::Short(v) => f64::from(v),
            WireScalar::Int(v) => f64::from(v),
            WireScalar::Float(v) => f64::from(v),
            WireScalar::Double(v) => v,
            WireScalar::Long(v) => {
                if !int_fits_float(v, f64::MANTISSA_DIGITS) {
                    return None;
                }
                #[allow(clippy::cast_precision_loss)]
                let out = v as f64;
                out
            }
        })
    }

    fn out_of_range(self, target: &'static str) -> Error {
        Error::new(ErrorKind::LenientWidthOutOfRange {
            value: self.to_string(),
            from: self.tag(),
            target,
        })
    }
}

pub(crate) fn wire_scalar(value: &Value) -> Option<WireScalar> {
    Some(match *value {
        Value::Byte(v) => WireScalar::Byte(v),
        Value::Short(v) => WireScalar::Short(v),
        Value::Int(v) => WireScalar::Int(v),
        Value::Long(v) => WireScalar::Long(v),
        Value::Float(v) => WireScalar::Float(v),
        Value::Double(v) => WireScalar::Double(v),
        _ => return None,
    })
}

pub(crate) fn set_lenient(
    p: Part<'_>,
    target: ScalarType,
    wire: WireScalar,
) -> Result<Part<'_>, Error> {
    macro_rules! int {
        ($t:ty) => {
            wire.to_int::<$t>()
                .ok_or_else(|| wire.out_of_range(stringify!($t)))?
        };
    }
    match target {
        ScalarType::I8 => p.set(int!(i8)),
        ScalarType::I16 => p.set(int!(i16)),
        ScalarType::I32 => p.set(int!(i32)),
        ScalarType::I64 => p.set(int!(i64)),
        ScalarType::F32 => p.set(wire.to_f32().ok_or_else(|| wire.out_of_range("f32"))?),
        ScalarType::F64 => p.set(wire.to_f64().ok_or_else(|| wire.out_of_range("f64"))?),
        _ => return Err(wire.out_of_range("a non-numeric type")),
    }
    .map_err(reflect_err)
}

pub(crate) fn lenient_discriminant(wire: WireScalar, mode: VariantAs) -> Result<i64, Error> {
    wire.to_i64()
        .filter(|&v| mode.narrow(v).is_some() && (mode != VariantAs::U64 || v >= 0))
        .ok_or_else(|| wire.out_of_range(mode.name()))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Lenient(u8);

impl Lenient {
    pub(crate) const NONE: Lenient = Lenient(0);

    pub(crate) fn or(self, other: Lenient) -> Lenient {
        Lenient(self.0 | other.0)
    }

    fn bit(tag: Tag) -> u8 {
        match tag {
            Tag::Byte => 1,
            Tag::Short => 2,
            Tag::Int => 4,
            Tag::Long => 8,
            Tag::Float => 16,
            Tag::Double => 32,
            _ => 0,
        }
    }

    pub(crate) fn accepts(self, tag: Tag) -> bool {
        let bit = Lenient::bit(tag);
        bit != 0 && self.0 & bit != 0
    }

    fn parse(
        attr: &facet_core::Attr,
        container: &Shape,
        field: Option<&'static str>,
    ) -> Result<Lenient, Error> {
        let bad = || {
            invalid_attribute(
                container,
                field,
                "lenient_width",
                "only i8, i16, i32, i64, f32 and f64 may be named",
            )
        };
        let Some(super::Attr::LenientWidth(shapes)) = attr.get_as::<super::Attr>() else {
            return Err(bad());
        };
        let mut bits = 0;
        for shape in shapes.iter().copied() {
            let id = shape.id.get();
            let tag = if id == TypeId::of::<i8>() {
                Tag::Byte
            } else if id == TypeId::of::<i16>() {
                Tag::Short
            } else if id == TypeId::of::<i32>() {
                Tag::Int
            } else if id == TypeId::of::<i64>() {
                Tag::Long
            } else if id == TypeId::of::<f32>() {
                Tag::Float
            } else if id == TypeId::of::<f64>() {
                Tag::Double
            } else {
                return Err(bad());
            };
            bits |= Lenient::bit(tag);
        }
        Ok(Lenient(bits))
    }

    pub(crate) fn of_field(container: &Shape, field: &Field) -> Result<Lenient, Error> {
        let Some(attr) = field.get_attr(Some("nbt"), "lenient_width") else {
            return Ok(Lenient::NONE);
        };
        let lenient = Lenient::parse(attr, container, Some(field.name))?;
        if lenient_leaf(field.shape()).is_none() {
            return Err(invalid_attribute(
                container,
                Some(field.name),
                "lenient_width",
                "only signed integer and float fields can be widened",
            ));
        }
        Ok(lenient)
    }

    pub(crate) fn of_enum(shape: &Shape, mode: VariantAs) -> Result<Lenient, Error> {
        let Some(attr) = shape
            .attributes
            .iter()
            .find(|a| a.ns() == Some("nbt") && a.key() == "lenient_width")
        else {
            return Ok(Lenient::NONE);
        };
        let lenient = Lenient::parse(attr, shape, None)?;
        if mode == VariantAs::Str {
            return Err(invalid_attribute(
                shape,
                None,
                "lenient_width",
                "a `variant_as(str)` enum has no number to widen",
            ));
        }
        Ok(lenient)
    }
}

fn lenient_leaf(shape: &'static Shape) -> Option<ScalarType> {
    let mut shape = shape;
    loop {
        shape = match kind(shape).ok()? {
            Kind::Scalar(scalar) => {
                return matches!(
                    scalar,
                    ScalarType::I8
                        | ScalarType::I16
                        | ScalarType::I32
                        | ScalarType::I64
                        | ScalarType::F32
                        | ScalarType::F64
                )
                .then_some(scalar);
            }
            Kind::Option(inner) | Kind::Pointer(inner) | Kind::Seq(_, inner) => inner,
            Kind::Transparent => shape.inner?,
            _ => return None,
        };
    }
}

pub(crate) fn unwrap_option<'m, 'f>(peek: Peek<'m, 'f>) -> Result<Option<Peek<'m, 'f>>, Error> {
    if let Def::Option(_) = peek.shape().def {
        let opt = peek.into_option().map_err(reflect_err)?;
        Ok(opt.value())
    } else {
        Ok(Some(peek))
    }
}

pub(crate) fn require_some<'m, 'f>(peek: Peek<'m, 'f>) -> Result<Peek<'m, 'f>, Error> {
    let shape = peek.shape();
    unwrap_option(peek)?.ok_or_else(|| none_unsupported(shape))
}

pub(crate) trait ReflectFailure {
    fn into_error(self) -> Error;
}

impl ReflectFailure for facet_reflect::ReflectError {
    fn into_error(self) -> Error {
        match self.kind {
            facet_reflect::ReflectErrorKind::UninitializedField { shape, field_name } => {
                missing_field(shape, field_name)
            }
            kind => Error::new(ErrorKind::Reflect(kind.to_string())),
        }
    }
}

impl ReflectFailure for facet_reflect::AllocError {
    fn into_error(self) -> Error {
        Error::new(ErrorKind::Reflect(self.to_string()))
    }
}

impl ReflectFailure for facet_core::FieldError {
    fn into_error(self) -> Error {
        Error::new(ErrorKind::Reflect(self.to_string()))
    }
}

impl ReflectFailure for facet_reflect::VariantError {
    fn into_error(self) -> Error {
        Error::new(ErrorKind::Reflect(self.to_string()))
    }
}

impl ReflectFailure for facet_reflect::ShapeMismatchError {
    fn into_error(self) -> Error {
        Error::new(ErrorKind::Reflect(self.to_string()))
    }
}

pub(crate) fn reflect_err(e: impl ReflectFailure) -> Error {
    e.into_error()
}

#[cfg(binary)]
pub(crate) struct NamedRoot {
    pub(crate) name_idx: usize,
    pub(crate) value_idx: usize,
    pub(crate) value_shape: &'static Shape,
}

#[cfg(binary)]
pub(crate) fn holds_named_root(shape: &'static Shape) -> bool {
    let mut shape = shape;
    while let Ok(Kind::Option(inner) | Kind::Pointer(inner)) = kind(shape) {
        shape = inner;
    }
    as_named_root(shape).is_some()
}

#[cfg(binary)]
pub(crate) fn as_named_root(shape: &'static Shape) -> Option<NamedRoot> {
    if shape.decl_id != <Named<()> as Facet>::SHAPE.decl_id {
        return None;
    }
    let Type::User(UserType::Struct(st)) = shape.ty else {
        return None;
    };
    let name_idx = st.fields.iter().position(|f| f.name == "name")?;
    let value_idx = st.fields.iter().position(|f| f.name == "value")?;
    debug_assert_eq!(
        st.fields[name_idx].shape().id,
        <BString as Facet>::SHAPE.id,
        "`Named::name` must stay a `BString`"
    );
    Some(NamedRoot {
        name_idx,
        value_idx,
        value_shape: st.fields[value_idx].shape(),
    })
}

pub(crate) fn invalid_utf8(error: std::str::Utf8Error) -> Error {
    Error::new(ErrorKind::InvalidUtf8(error))
}
