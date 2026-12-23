use bstr::BString;
use facet::Facet;
use facet_core::{Characteristic, Def, Field, ScalarType, Shape, StructType};
use facet_reflect::{Partial, Peek, PeekMapIter};

use super::reflect::{
    Entry, Kind, Lenient, NumVec, Part, PeekItems, ScalarOut, SeqKind, SetFields, Step, VariantAs,
    WireScalar, check_fields, check_seq_tag, collect_fields, denies_unknown, deref, enum_out,
    field_for_key, has_flatten, kind, lenient_discriminant, missing_field, reflect_err,
    reject_borrowed_target, reject_misplaced_boxed_slice, require_some, scalar_out, scalar_tag,
    select_disc, select_named, select_wire, seq_tag, set_lenient, set_scalar, set_str,
    size_of_shape, str_bytes, tag_of_shape, transparent_inner, transparent_lenient, unknown_field,
    unsupported, unwrap_option, wire_scalar,
};
use crate::compound;
use crate::error::{duplicate_key, unexpected_type};
use crate::options::{Budget, Depth, ENTRY_OVERHEAD};
use crate::split::Container;
use crate::value::discard;
use crate::{
    ByteArray, Compound, DecodeOptions, EncodeOptions, Error, ErrorKind, IntArray, Key, List,
    LongArray, Tag, Value,
};

/// Converts `value` into a [`Value`], mapping types to tags the same way as encoding.
///
/// # Errors
///
/// Fails on:
///
/// - a type with no NBT equivalent
/// - an enum without `nbt::variant_as`
/// - a list whose elements have different tags
/// - nesting deeper than [`EncodeOptions::DEFAULT_MAX_DEPTH`]
///
/// # Examples
///
/// ```
/// use facet::Facet;
///
/// #[derive(Facet)]
/// struct Player {
///     name: String,
///     health: f32,
/// }
///
/// let value = nbt::facet::to_value(&Player { name: "Steve".into(), health: 20.0 })?;
/// assert_eq!(value.get("name").and_then(nbt::Value::as_str), Some("Steve"));
/// assert_eq!(value.get("health").and_then(nbt::Value::as_float), Some(20.0));
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn to_value<'f, T: Facet<'f> + ?Sized>(value: &T) -> Result<Value, Error> {
    to_value_with(value, &EncodeOptions::new())
}

/// Similar to [`to_value`], but with custom limits.
///
/// # Errors
///
/// Similar to [`to_value`].
pub fn to_value_with<'f, T: Facet<'f> + ?Sized>(
    value: &T,
    options: &EncodeOptions,
) -> Result<Value, Error> {
    peek_to_value(Peek::new(value), Depth::new(options.max_depth_or_default()))
}

enum Converting<'m, 'f> {
    Struct {
        left: usize,
        error: Option<Error>,
        out: Compound,
        key: &'m [u8],
        depth: Depth,
    },
    Map {
        entries: PeekMapIter<'m, 'f>,
        out: Compound,
        key: &'m [u8],
        depth: Depth,
    },
    List {
        items: PeekItems<'m, 'f>,
        values: Vec<Value>,
        elem: &'static Shape,
        depth: Depth,
    },
}

impl Converting<'_, '_> {
    fn push(&mut self, child: Value) {
        match self {
            Converting::Struct { out, key, .. } | Converting::Map { out, key, .. } => {
                out.insert(Key::from(*key), child);
            }
            Converting::List { values, .. } => values.push(child),
        }
    }
}

enum Next<'m, 'f> {
    Child(Peek<'m, 'f>, Depth),
    Done(Value),
}

fn peek_to_value(peek: Peek, depth: Depth) -> Result<Value, Error> {
    let mut stack = Vec::new();
    let mut entries = Vec::new();
    let mut next = Next::Child(peek, depth);
    loop {
        let value = match next {
            Next::Child(peek, depth) => {
                next = open_to_value(peek, depth, &mut stack, &mut entries)?;
                continue;
            }
            Next::Done(value) => value,
        };
        let Some(parent) = stack.last_mut() else {
            return Ok(value);
        };
        parent.push(value);
        next = resume_to_value(&mut stack, &mut entries)?;
    }
}

fn open_to_value<'m, 'f>(
    peek: Peek<'m, 'f>,
    depth: Depth,
    stack: &mut Vec<Converting<'m, 'f>>,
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
                v.check_depth(depth)?;
                return Ok(Next::Done(v.clone()));
            }
            Kind::List => {
                let list: &List = peek.get::<List>().map_err(reflect_err)?;
                Container::List(list).check_depth(depth)?;
                return Ok(Next::Done(Value::List(list.clone())));
            }
            Kind::Compound => {
                let c: &Compound = peek.get::<Compound>().map_err(reflect_err)?;
                Container::Compound(c).check_depth(depth)?;
                return Ok(Next::Done(Value::Compound(c.clone())));
            }
            Kind::BString => return Ok(Next::Done(Value::String(BString::from(str_bytes(peek)?)))),
            Kind::ByteArray => {
                let array = peek.get::<ByteArray>().map_err(reflect_err)?;
                return Ok(Next::Done(Value::ByteArray(array.0.clone())));
            }
            Kind::IntArray => {
                let array = peek.get::<IntArray>().map_err(reflect_err)?;
                return Ok(Next::Done(Value::IntArray(array.0.clone())));
            }
            Kind::LongArray => {
                let array = peek.get::<LongArray>().map_err(reflect_err)?;
                return Ok(Next::Done(Value::LongArray(array.0.clone())));
            }
            Kind::Scalar(scalar) => {
                return Ok(Next::Done(scalar_out(peek, scalar)?.into_value()));
            }
            Kind::Enum => return Ok(Next::Done(enum_out(peek)?.into_value())),
            Kind::Seq(seq, elem) => {
                return open_seq_to_value(peek, seq, elem, depth, stack, entries);
            }
            Kind::Map(..) => {
                depth.check()?;
                let map = peek.into_map().map_err(reflect_err)?;
                stack.push(Converting::Map {
                    out: Compound::with_capacity(map.len()),
                    entries: map.iter(),
                    key: b"",
                    depth,
                });
                return resume_to_value(stack, entries);
            }
            Kind::Struct(_) => {
                depth.check()?;
                let (left, error) = collect_fields(peek, entries);
                stack.push(Converting::Struct {
                    left,
                    error,
                    out: Compound::with_capacity(left),
                    key: b"",
                    depth,
                });
                return resume_to_value(stack, entries);
            }
        };
    }
}

fn resume_to_value<'m, 'f>(
    stack: &mut Vec<Converting<'m, 'f>>,
    entries: &mut Vec<(&'m [u8], Entry<'m, 'f>)>,
) -> Result<Next<'m, 'f>, Error> {
    let Some(top) = stack.last_mut() else {
        unreachable!("only open containers are resumed");
    };
    match top {
        Converting::Struct {
            left,
            error,
            out,
            key,
            depth,
        } => loop {
            if *left == 0 {
                if let Some(error) = error.take() {
                    return Err(error);
                }
                break;
            }
            *left -= 1;
            let Some((name, entry)) = entries.pop() else {
                unreachable!("a struct's entries stay on the stack until it is converted");
            };
            match entry {
                Entry::Peek(peek) => {
                    *key = name;
                    return Ok(Next::Child(peek, depth.nested(1)));
                }
                Entry::Value(v) => {
                    v.check_depth(depth.nested(1))?;
                    out.insert(Key::from(name), v.clone());
                }
            }
        },
        Converting::Map {
            entries: map,
            key,
            depth,
            ..
        } => {
            for (k, v) in map.by_ref() {
                let Some(v) = unwrap_option(v)? else {
                    continue;
                };
                *key = str_bytes(k)?;
                return Ok(Next::Child(v, depth.nested(1)));
            }
        }
        Converting::List { items, depth, .. } => {
            if let Some(item) = items.next() {
                return Ok(Next::Child(item, depth.nested(1)));
            }
        }
    }
    let Some(done) = stack.pop() else {
        unreachable!("the container converted is on the stack");
    };
    Ok(Next::Done(match done {
        Converting::Struct { out, .. } | Converting::Map { out, .. } => Value::Compound(out),
        Converting::List { values, elem, .. } => {
            if values.is_empty() {
                Value::List(List::empty(tag_of_shape(elem).unwrap_or(Tag::End)))
            } else {
                Value::List(List::try_from(values)?)
            }
        }
    }))
}

fn num_vec_to_value(peek: Peek, vec: NumVec) -> Result<Value, Error> {
    macro_rules! get {
        ($t:ty) => {
            peek.get::<Vec<$t>>().map_err(reflect_err)?
        };
    }
    Ok(match vec {
        NumVec::U8 => Value::ByteArray(get!(u8).clone()),
        NumVec::I8 => Value::List(List::Byte(get!(i8).clone())),
        NumVec::I16 => Value::List(List::Short(get!(i16).clone())),
        NumVec::I32 => Value::List(List::Int(get!(i32).clone())),
        NumVec::I64 => Value::List(List::Long(get!(i64).clone())),
        NumVec::F32 => Value::List(List::Float(get!(f32).clone())),
        NumVec::F64 => Value::List(List::Double(get!(f64).clone())),
    })
}

fn open_seq_to_value<'m, 'f>(
    peek: Peek<'m, 'f>,
    seq: SeqKind,
    elem: &'static Shape,
    depth: Depth,
    stack: &mut Vec<Converting<'m, 'f>>,
    entries: &mut Vec<(&'m [u8], Entry<'m, 'f>)>,
) -> Result<Next<'m, 'f>, Error> {
    if let Some(vec) = NumVec::of(peek.shape()) {
        if vec.is_list() {
            depth.check()?;
        }
        return Ok(Next::Done(num_vec_to_value(peek, vec)?));
    }
    let (len, items) = PeekItems::of(peek, seq)?;
    if seq_tag(elem) == Tag::ByteArray {
        let mut bytes = Vec::with_capacity(len);
        for item in items {
            let item = deref(item, elem)?;
            let byte = match kind(item.shape())? {
                Kind::Scalar(scalar) => match scalar_out(item, scalar)? {
                    ScalarOut::Num(WireScalar::Byte(v)) => v.cast_unsigned(),
                    _ => return Err(unsupported(elem, "expected a number")),
                },
                _ => return Err(unsupported(elem, "expected a number")),
            };
            bytes.push(byte);
        }
        return Ok(Next::Done(Value::ByteArray(bytes)));
    }
    depth.check()?;
    stack.push(Converting::List {
        items,
        values: Vec::with_capacity(len),
        elem,
        depth,
    });
    resume_to_value(stack, entries)
}

/// Converts a [`Value`] into `T`, following the same rules as decoding.
///
/// # Errors
///
/// Fails on:
///
/// - a value whose tag does not fit its target
/// - a string that is not valid UTF-8, decoded into a `String`
/// - a missing required field
/// - an unknown key in a struct with `#[facet(deny_unknown_fields)]`
/// - a compound containing both a field's name and its alias ([`ErrorKind::DuplicateKey`])
/// - nesting deeper than [`DecodeOptions::DEFAULT_MAX_DEPTH`]
/// - a `T` larger than [`DecodeOptions::DEFAULT_MAX_MEMORY`]
///
/// # Examples
///
/// ```
/// use facet::Facet;
///
/// #[derive(Facet, Debug, PartialEq)]
/// struct Player {
///     name: String,
///     health: f32,
/// }
///
/// let value = nbt::Value::from(nbt::compound! { "name" => "Steve", "health" => 20.0f32 });
/// let player: Player = nbt::facet::from_value(value)?;
/// assert_eq!(player, Player { name: "Steve".into(), health: 20.0 });
/// # Ok::<(), nbt::Error>(())
/// ```
pub fn from_value<T: Facet<'static>>(value: Value) -> Result<T, Error> {
    from_value_with(value, &DecodeOptions::new())
}

/// Similar to [`from_value`], but with custom limits.
///
/// Only [`max_depth`](DecodeOptions::max_depth) and
/// [`max_memory`](DecodeOptions::max_memory) are used, with the memory limit covering what
/// `T` takes up in addition to the strings and arrays moved out of `value`.
///
/// # Errors
///
/// Similar to [`from_value`].
pub fn from_value_with<T: Facet<'static>>(
    value: Value,
    options: &DecodeOptions,
) -> Result<T, Error> {
    let mut budget = Budget::new(options);
    let depth = Depth::new(options.max_depth_or_default());
    reject_misplaced_boxed_slice(T::SHAPE)?;
    let p = Partial::alloc::<T>().map_err(reflect_err)?;
    let p = value_into(p, T::SHAPE, value, depth, Lenient::NONE, &mut budget)?;
    let built = p.build().map_err(reflect_err)?;
    built.materialize::<T>().map_err(reflect_err)
}

struct Task {
    shape: &'static Shape,
    value: Value,
    depth: Depth,
    lenient: Lenient,
}

enum Filling {
    Wrapper,
    Seq {
        seq: SeqKind,
        elem: &'static Shape,
        items: Box<dyn Iterator<Item = Value>>,
        next: usize,
        depth: Depth,
        lenient: Lenient,
    },
    Map {
        key: &'static Shape,
        value: &'static Shape,
        entries: compound::IntoIter,
        depth: Depth,
    },
    Struct {
        fill: StructFill,
        entries: compound::IntoIter,
        depth: Depth,
    },
}

pub(crate) fn value_into<'f>(
    p: Part<'f>,
    shape: &'static Shape,
    value: Value,
    depth: Depth,
    lenient: Lenient,
    budget: &mut Budget,
) -> Result<Part<'f>, Error> {
    let mut stack = Vec::new();
    let task = Task {
        shape,
        value,
        depth,
        lenient,
    };
    let mut step = Step::Child(p, task);
    loop {
        let p = match step {
            Step::Child(p, task) => {
                step = open_fill(p, task, budget, &mut stack)?;
                continue;
            }
            Step::Done(p) => p,
        };
        let Some(parent) = stack.last() else {
            return Ok(p);
        };
        let p = p.end().map_err(reflect_err)?;
        step = match parent {
            Filling::Wrapper => {
                stack.pop();
                Step::Done(p)
            }
            _ => resume_fill(p, &mut stack)?,
        };
    }
}

fn open_fill<'f>(
    p: Part<'f>,
    task: Task,
    budget: &mut Budget,
    stack: &mut Vec<Filling>,
) -> Result<Step<'f, Task>, Error> {
    let shape = task.shape;
    match kind(shape)? {
        Kind::Option(t) => {
            reject_misplaced_boxed_slice(t)?;
            let p = p.begin_some().map_err(reflect_err)?;
            stack.push(Filling::Wrapper);
            Ok(Step::Child(p, Task { shape: t, ..task }))
        }
        Kind::Pointer(pointee) => {
            reject_borrowed_target(shape)?;
            reject_misplaced_boxed_slice(pointee)?;
            budget.charge(size_of_shape(pointee))?;
            let p = p.begin_smart_ptr().map_err(reflect_err)?;
            stack.push(Filling::Wrapper);
            if p.is_building_smart_ptr_slice() {
                let Kind::Seq(_, elem) = kind(pointee)? else {
                    return Err(unsupported(shape, "expected a slice"));
                };
                return open_seq_fill(p, shape, SeqKind::Slice, elem, task, budget, stack);
            }
            let t = p.shape();
            Ok(Step::Child(p, Task { shape: t, ..task }))
        }
        Kind::Transparent => {
            let lenient = task.lenient.or(transparent_lenient(shape)?);
            let p = p.begin_inner().map_err(reflect_err)?;
            stack.push(Filling::Wrapper);
            let t = p.shape();
            Ok(Step::Child(
                p,
                Task {
                    shape: t,
                    lenient,
                    ..task
                },
            ))
        }
        Kind::Seq(seq, elem) => open_seq_fill(p, shape, seq, elem, task, budget, stack),
        Kind::Map(key, val) => {
            let Value::Compound(entries) = task.value else {
                return Err(unexpected_type(Tag::Compound, task.value.tag()));
            };
            task.depth.check()?;
            reject_misplaced_boxed_slice(val)?;
            let entry_size = ENTRY_OVERHEAD + size_of_shape(key) + size_of_shape(val);
            let size = entries.len().saturating_mul(entry_size);
            budget.charge(size)?;
            let p = p.init_map().map_err(reflect_err)?;
            stack.push(Filling::Map {
                key,
                value: val,
                entries: entries.into_iter(),
                depth: task.depth,
            });
            resume_fill(p, stack)
        }
        Kind::Struct(st) => {
            let Value::Compound(entries) = task.value else {
                return Err(unexpected_type(Tag::Compound, task.value.tag()));
            };
            task.depth.check()?;
            let fill = StructFill::new(shape, st)?;
            stack.push(Filling::Struct {
                fill,
                entries: entries.into_iter(),
                depth: task.depth,
            });
            resume_fill(p, stack)
        }
        leaf => Ok(Step::Done(fill_leaf(p, leaf, task)?)),
    }
}

fn fill_if_leaf(p: Part<'_>, task: Task) -> Result<Step<'_, Task>, Error> {
    Ok(match kind(task.shape)? {
        Kind::Option(_)
        | Kind::Pointer(_)
        | Kind::Transparent
        | Kind::Seq(..)
        | Kind::Map(..)
        | Kind::Struct(_) => Step::Child(p, task),
        leaf => Step::Done(fill_leaf(p, leaf, task)?),
    })
}

fn fill_leaf(p: Part<'_>, kind: Kind, task: Task) -> Result<Part<'_>, Error> {
    let Task {
        shape,
        value,
        depth,
        lenient,
    } = task;
    match kind {
        Kind::Value => {
            value.check_depth(depth)?;
            p.set(value).map_err(reflect_err)
        }
        Kind::List => {
            let Value::List(list) = value else {
                return Err(unexpected_type(Tag::List, value.tag()));
            };
            Container::List(&list).check_depth(depth)?;
            p.set(list).map_err(reflect_err)
        }
        Kind::Compound => {
            let Value::Compound(c) = value else {
                return Err(unexpected_type(Tag::Compound, value.tag()));
            };
            Container::Compound(&c).check_depth(depth)?;
            p.set(c).map_err(reflect_err)
        }
        Kind::BString => match value {
            Value::String(s) => set_str(p, shape, s.into()),
            other => Err(unexpected_type(Tag::String, other.tag())),
        },
        Kind::Scalar(scalar) => value_into_scalar(p, shape, scalar, value, lenient),
        Kind::Enum => enum_from_value(p, shape, value),
        Kind::ByteArray => match value {
            Value::ByteArray(v) => p.set(ByteArray(v)).map_err(reflect_err),
            other => Err(unexpected_type(Tag::ByteArray, other.tag())),
        },
        Kind::IntArray => match value {
            Value::IntArray(v) => p.set(IntArray(v)).map_err(reflect_err),
            other => Err(unexpected_type(Tag::IntArray, other.tag())),
        },
        Kind::LongArray => match value {
            Value::LongArray(v) => p.set(LongArray(v)).map_err(reflect_err),
            other => Err(unexpected_type(Tag::LongArray, other.tag())),
        },
        Kind::Option(_)
        | Kind::Pointer(_)
        | Kind::Transparent
        | Kind::Seq(..)
        | Kind::Map(..)
        | Kind::Struct(_) => unreachable!("open_fill opens wrappers and containers"),
    }
}

fn resume_fill<'f>(p: Part<'f>, stack: &mut Vec<Filling>) -> Result<Step<'f, Task>, Error> {
    let step = match stack.last_mut() {
        Some(Filling::Seq {
            seq,
            elem,
            items,
            next,
            depth,
            lenient,
        }) => match items.next() {
            None => Step::Done(p),
            Some(item) => {
                let p = match seq {
                    SeqKind::Array(_) => p.begin_nth_field(*next),
                    SeqKind::Set => p.begin_set_item(),
                    SeqKind::List | SeqKind::Slice => p.begin_list_item(),
                }
                .map_err(reflect_err)?;
                *next += 1;
                let task = Task {
                    shape: elem,
                    value: item,
                    depth: depth.nested(1),
                    lenient: *lenient,
                };
                Step::Child(p, task)
            }
        },
        Some(Filling::Map {
            key,
            value,
            entries,
            depth,
        }) => match entries.next() {
            None => Step::Done(p),
            Some((name, entry)) => {
                let p = p.begin_key().map_err(reflect_err)?;
                let p = set_str(p, key, name.into())?;
                let p = p.end().map_err(reflect_err)?;
                let p = p.begin_value().map_err(reflect_err)?;
                let task = Task {
                    shape: value,
                    value: entry,
                    depth: depth.nested(1),
                    lenient: Lenient::NONE,
                };
                Step::Child(p, task)
            }
        },
        Some(Filling::Struct {
            fill,
            entries,
            depth,
        }) => next_field(p, fill, entries, *depth)?,
        Some(Filling::Wrapper) | None => unreachable!("only containers are resumed"),
    };
    if let Step::Done(_) = step {
        stack.pop();
    }
    Ok(step)
}

fn next_field<'f>(
    mut p: Part<'f>,
    fill: &mut StructFill,
    entries: &mut compound::IntoIter,
    depth: Depth,
) -> Result<Step<'f, Task>, Error> {
    for (key, entry) in entries.by_ref() {
        match fill.route(&key)? {
            Route::Field(idx) => {
                let (field, shape, lenient) = fill.begin(p, idx, &key)?;
                let task = Task {
                    shape,
                    value: entry,
                    depth: depth.nested(1),
                    lenient,
                };
                match fill_if_leaf(field, task)? {
                    Step::Done(field) => p = field.end().map_err(reflect_err)?,
                    Step::Child(field, task) => return Ok(Step::Child(field, task)),
                }
            }
            Route::Flattened(bucket) => fill.stash(bucket, key, entry),
            Route::Unknown => discard(entry),
        }
    }
    Ok(match fill.next_flattened(p)? {
        Flattened::Field(p, shape, bucket) => {
            let task = Task {
                shape,
                value: Value::Compound(bucket),
                depth,
                lenient: Lenient::NONE,
            };
            Step::Child(p, task)
        }
        Flattened::Done(p) => Step::Done(p),
    })
}

fn enum_from_value<'f>(
    p: Part<'f>,
    shape: &'static Shape,
    value: Value,
) -> Result<Part<'f>, Error> {
    let mode = VariantAs::of(shape)?;
    let lenient = Lenient::of_enum(shape, mode)?;
    let expected = mode.tag();
    let actual = value.tag();
    if actual != expected {
        if lenient.accepts(actual)
            && let Some(wire) = wire_scalar(&value)
        {
            return select_disc(p, shape, lenient_discriminant(wire, mode)?);
        }
        return Err(unexpected_type(expected, actual));
    }
    match value {
        Value::String(name) => select_named(p, shape, &name),
        other => {
            let wire = wire_scalar(&other).ok_or_else(|| unexpected_type(expected, other.tag()))?;
            select_wire(p, shape, mode, wire)
        }
    }
}

fn value_into_scalar<'f>(
    p: Part<'f>,
    shape: &'static Shape,
    scalar: ScalarType,
    value: Value,
    lenient: Lenient,
) -> Result<Part<'f>, Error> {
    let expected =
        scalar_tag(scalar).ok_or_else(|| unsupported(shape, "NBT has no tag for this scalar"))?;
    let actual = value.tag();
    if actual != expected {
        if lenient.accepts(actual)
            && let Some(wire) = wire_scalar(&value)
        {
            return set_lenient(p, scalar, wire);
        }
        return Err(unexpected_type(expected, actual));
    }
    match value {
        Value::String(s) => set_str(p, shape, s.into()),
        other => {
            let wire = wire_scalar(&other).ok_or_else(|| unexpected_type(expected, other.tag()))?;
            set_scalar(p, shape, scalar, wire)
        }
    }
}

fn value_into_num_vec(
    p: Part<'_>,
    vec: NumVec,
    value: Value,
) -> Result<Result<Part<'_>, (Part<'_>, Value)>, Error> {
    let set = match (vec, value) {
        (NumVec::U8, Value::ByteArray(v)) => p.set(v),
        (NumVec::U8, Value::List(List::Byte(v))) => {
            p.set(v.into_iter().map(i8::cast_unsigned).collect::<Vec<u8>>())
        }
        (NumVec::I8, Value::ByteArray(v)) => {
            p.set(v.into_iter().map(u8::cast_signed).collect::<Vec<i8>>())
        }
        (NumVec::I8, Value::List(List::Byte(v))) => p.set(v),
        (NumVec::I16, Value::List(List::Short(v))) => p.set(v),
        (NumVec::I32, Value::IntArray(v) | Value::List(List::Int(v))) => p.set(v),
        (NumVec::I64, Value::LongArray(v) | Value::List(List::Long(v))) => p.set(v),
        (NumVec::F32, Value::List(List::Float(v))) => p.set(v),
        (NumVec::F64, Value::List(List::Double(v))) => p.set(v),
        (_, value) => return Ok(Err((p, value))),
    };
    set.map(Ok).map_err(reflect_err)
}

fn open_seq_fill<'f>(
    p: Part<'f>,
    shape: &'static Shape,
    seq: SeqKind,
    elem: &'static Shape,
    task: Task,
    budget: &mut Budget,
    stack: &mut Vec<Filling>,
) -> Result<Step<'f, Task>, Error> {
    let Task {
        value,
        depth,
        lenient,
        ..
    } = task;
    let empty = matches!(&value, Value::List(list) if list.is_empty());
    check_seq_tag(elem, value.tag(), empty, lenient)?;
    if value.tag() == Tag::List {
        depth.check()?;
    }
    reject_misplaced_boxed_slice(elem)?;
    let (p, value) = match NumVec::of(shape) {
        Some(vec) => match value_into_num_vec(p, vec, value)? {
            Ok(p) => return Ok(Step::Done(p)),
            Err(back) => back,
        },
        None => (p, value),
    };
    let tag = value.tag();
    let (len, items): (usize, Box<dyn Iterator<Item = Value>>) = match value {
        Value::List(list) => (list.len(), Box::new(list.into_iter())),
        Value::ByteArray(bytes) => (
            bytes.len(),
            Box::new(bytes.into_iter().map(|b| Value::Byte(b.cast_signed()))),
        ),
        Value::IntArray(ints) => (ints.len(), Box::new(ints.into_iter().map(Value::Int))),
        Value::LongArray(longs) => (longs.len(), Box::new(longs.into_iter().map(Value::Long))),
        _ => return Err(unexpected_type(Tag::List, tag)),
    };
    if !matches!(seq, SeqKind::Array(_)) {
        let size = len.saturating_mul(size_of_shape(elem));
        budget.charge(size)?;
    }
    let p = match seq {
        SeqKind::Array(n) => {
            if len != n {
                return Err(Error::new(ErrorKind::LengthMismatch {
                    expected: n,
                    found: len,
                }));
            }
            p.init_array().map_err(reflect_err)?
        }
        SeqKind::Set => p.init_set().map_err(reflect_err)?,
        SeqKind::List => p.init_list_with_capacity(len).map_err(reflect_err)?,
        SeqKind::Slice => p,
    };
    stack.push(Filling::Seq {
        seq,
        elem,
        items,
        next: 0,
        depth,
        lenient,
    });
    resume_fill(p, stack)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    Nothing,
    Known,
    Everything,
}

fn is_decoded_flattened(field: &Field) -> bool {
    field.is_flattened() && !field.should_skip_deserializing()
}

fn takes(shape: &'static Shape, key: &[u8]) -> Takes {
    match kind(shape) {
        Ok(Kind::Option(inner) | Kind::Pointer(inner)) => takes(inner, key),
        Ok(Kind::Compound | Kind::Map(..)) => Takes::Everything,
        Ok(Kind::Struct(st)) => {
            if field_for_key(st, key).is_some() {
                return Takes::Known;
            }
            let mut out = Takes::Nothing;
            for field in st.fields.iter().filter(|f| is_decoded_flattened(f)) {
                match takes(field.shape(), key) {
                    Takes::Known => return Takes::Known,
                    Takes::Everything => out = Takes::Everything,
                    Takes::Nothing => {}
                }
            }
            out
        }
        _ => Takes::Nothing,
    }
}

fn nested_field(shape: &'static Shape, key: &[u8]) -> Option<&'static Field> {
    match kind(shape) {
        Ok(Kind::Option(inner) | Kind::Pointer(inner)) => nested_field(inner, key),
        Ok(Kind::Struct(st)) => field_for_key(st, key)
            .map(|idx| &st.fields[idx])
            .or_else(|| {
                st.fields
                    .iter()
                    .filter(|f| is_decoded_flattened(f))
                    .find_map(|f| nested_field(f.shape(), key))
            }),
        _ => None,
    }
}

fn field_keys(field: &'static Field) -> impl Iterator<Item = &'static str> {
    std::iter::once(field.effective_name()).chain(field.alias)
}

fn may_be_missing(container: &Shape, field: &Field) -> bool {
    matches!(field.shape().def, Def::Option(_))
        || field.has_default()
        || field.should_skip_deserializing()
        || container.has_default_attr()
}

pub(crate) enum Route {
    Field(usize),
    Flattened(usize),
    Unknown,
}

pub(crate) struct StructFill {
    shape: &'static Shape,
    st: &'static StructType,
    set: SetFields,
    flattened: Vec<(usize, Compound)>,
    next_flattened: usize,
}

impl StructFill {
    pub(crate) fn new(shape: &'static Shape, st: &'static StructType) -> Result<Self, Error> {
        check_fields(shape, st)?;
        let flattened = if has_flatten(st) {
            st.fields
                .iter()
                .enumerate()
                .filter(|(_, f)| is_decoded_flattened(f))
                .map(|(i, _)| (i, Compound::new()))
                .collect()
        } else {
            Vec::new()
        };
        Ok(StructFill {
            shape,
            st,
            set: SetFields::new(),
            flattened,
            next_flattened: 0,
        })
    }

    pub(crate) fn route(&mut self, key: &[u8]) -> Result<Route, Error> {
        if let Some(idx) = field_for_key(self.st, key) {
            return Ok(Route::Field(idx));
        }
        let found = [Takes::Known, Takes::Everything]
            .into_iter()
            .find_map(|wanted| {
                self.flattened
                    .iter()
                    .position(|(i, _)| takes(self.st.fields[*i].shape(), key) == wanted)
                    .map(|b| (b, wanted))
            });
        match found {
            Some((b, _)) if self.flattened[b].1.contains_key(key) => Err(duplicate_key(key)),
            Some((b, Takes::Known)) => {
                let (idx, _) = self.flattened[b];
                let bucket = &self.flattened[b].1;
                match nested_field(self.st.fields[idx].shape(), key) {
                    Some(field)
                        if field_keys(field)
                            .any(|k| k.as_bytes() != key && bucket.contains_key(k)) =>
                    {
                        Err(duplicate_key(key))
                    }
                    _ => Ok(Route::Flattened(b)),
                }
            }
            Some((b, _)) => Ok(Route::Flattened(b)),
            None if denies_unknown(self.shape) => Err(unknown_field(self.shape, key)),
            None => Ok(Route::Unknown),
        }
    }

    pub(crate) fn begin<'f>(
        &mut self,
        p: Part<'f>,
        idx: usize,
        key: &[u8],
    ) -> Result<(Part<'f>, &'static Shape, Lenient), Error> {
        let field = &self.st.fields[idx];
        let lenient = Lenient::of_field(self.shape, field)?;
        Ok((self.set.begin(p, idx, key)?, field.shape(), lenient))
    }

    pub(crate) fn stash(&mut self, bucket: usize, key: Key, value: Value) {
        self.flattened[bucket].1.insert(key, value);
    }

    fn next_flattened<'f>(&mut self, p: Part<'f>) -> Result<Flattened<'f>, Error> {
        while let Some((idx, bucket)) = self.flattened.get_mut(self.next_flattened) {
            self.next_flattened += 1;
            let field = &self.st.fields[*idx];
            if bucket.is_empty() && may_be_missing(self.shape, field) {
                continue;
            }
            let bucket = std::mem::take(bucket);
            let p = self.set.begin(p, *idx, field.name.as_bytes())?;
            return Ok(Flattened::Field(p, field.shape(), bucket));
        }
        Ok(Flattened::Done(self.fill_missing(p)?))
    }

    fn fill_missing<'f>(&self, p: Part<'f>) -> Result<Part<'f>, Error> {
        let mut unset = (0..self.st.fields.len()).filter(|&i| !self.set.contains(i));
        if let Some(field) = unset
            .clone()
            .map(|i| &self.st.fields[i])
            .find(|f| !may_be_missing(self.shape, f))
        {
            return Err(missing_field(self.shape, field.name));
        }
        if !self.set.is_empty() || !self.shape.is(Characteristic::Default) {
            return Ok(p);
        }
        if self.shape.has_default_attr() {
            let p = p.set_default().map_err(reflect_err)?;
            return unset
                .filter(|&i| self.st.fields[i].has_default())
                .try_fold(p, Partial::set_nth_field_to_default)
                .map_err(reflect_err);
        }
        let default = unset.find(|&i| {
            let field = &self.st.fields[i];
            field.has_default() || field.shape().is(Characteristic::Default)
        });
        match default {
            Some(i) => p.set_nth_field_to_default(i).map_err(reflect_err),
            None => Ok(p),
        }
    }

    #[cfg(binary)]
    pub(crate) fn finish<'f>(
        &mut self,
        mut p: Part<'f>,
        depth: Depth,
        budget: &mut Budget,
    ) -> Result<Part<'f>, Error> {
        loop {
            p = match self.next_flattened(p)? {
                Flattened::Field(p, shape, bucket) => {
                    let value = Value::Compound(bucket);
                    value_into(p, shape, value, depth, Lenient::NONE, budget)?
                        .end()
                        .map_err(reflect_err)?
                }
                Flattened::Done(p) => return Ok(p),
            };
        }
    }
}

enum Flattened<'f> {
    Field(Part<'f>, &'static Shape, Compound),
    Done(Part<'f>),
}
