use facet::Facet;
use facet_core::{ScalarType, Shape};
use facet_reflect::Partial;

use super::convert::{Route, StructFill, value_into};
use crate::binary::Wire;
use crate::binary::io::{
    Input, KeySet, Reader, key_copy_cost, read_compound, read_list, read_value,
};
use crate::error::{duplicate_key, unexpected_end, unexpected_type};
use crate::options::ENTRY_OVERHEAD;

use super::reflect::{
    Kind, Lenient, NumVec, Part, SeqKind, Step, VariantAs, WireScalar, check_seq_tag,
    holds_named_root, kind, lenient_discriminant, reflect_err, reject_borrowed_target,
    reject_misplaced_boxed_slice, scalar_tag, select_disc, select_named, select_wire, set_lenient,
    set_scalar, set_str, size_of_shape, transparent_lenient, unsupported,
};
use crate::{ByteArray, DecodeOptions, Error, ErrorKind, IntArray, Key, LongArray, Tag, Value};

#[derive(Clone, Copy)]
struct Task {
    shape: &'static Shape,
    tag: Tag,
    depth: usize,
    lenient: Lenient,
}

enum Building {
    Wrapper,
    Seq {
        seq: SeqKind,
        elem: &'static Shape,
        elem_tag: Tag,
        len: usize,
        next: usize,
        depth: usize,
        lenient: Lenient,
    },
    Map {
        key: &'static Shape,
        value: &'static Shape,
        entry_size: usize,
        depth: usize,
        keys: KeySet,
    },
    Struct {
        fill: StructFill,
        depth: usize,
        unknown: KeySet,
    },
}

fn read_into<'f, W: Wire, I: Input>(
    p: Part<'f>,
    task: Task,
    r: &mut Reader<I>,
) -> Result<Part<'f>, Error> {
    let mut stack = Vec::new();
    let mut step = Step::Child(p, task);
    loop {
        let p = match step {
            Step::Child(p, task) => {
                step = open::<W, I>(p, task, r, &mut stack)?;
                continue;
            }
            Step::Done(p) => p,
        };
        let Some(parent) = stack.last() else {
            return Ok(p);
        };
        let p = p.end().map_err(reflect_err)?;
        step = match parent {
            Building::Wrapper => {
                stack.pop();
                Step::Done(p)
            }
            _ => resume::<W, I>(p, r, &mut stack)?,
        };
    }
}

fn open<'f, W: Wire, I: Input>(
    p: Part<'f>,
    task: Task,
    r: &mut Reader<I>,
    stack: &mut Vec<Building>,
) -> Result<Step<'f, Task>, Error> {
    let Task {
        shape,
        tag,
        depth,
        lenient,
    } = task;
    match kind(shape)? {
        dynamic @ (Kind::Value | Kind::List | Kind::Compound) => {
            Ok(Step::Done(read_dynamic::<W, I>(p, dynamic, tag, r, depth)?))
        }
        Kind::Option(inner) => {
            reject_misplaced_boxed_slice(inner)?;
            let p = p.begin_some().map_err(reflect_err)?;
            stack.push(Building::Wrapper);
            Ok(Step::Child(
                p,
                Task {
                    shape: inner,
                    ..task
                },
            ))
        }
        Kind::Pointer(pointee) => {
            reject_borrowed_target(shape)?;
            reject_misplaced_boxed_slice(pointee)?;
            r.charge(size_of_shape(pointee))?;
            let p = p.begin_smart_ptr().map_err(reflect_err)?;
            stack.push(Building::Wrapper);
            if p.is_building_smart_ptr_slice() {
                let Kind::Seq(_, elem) = kind(pointee)? else {
                    return Err(unsupported(shape, "expected a slice"));
                };
                return open_seq::<W, I>(p, shape, SeqKind::Slice, elem, task, r, stack);
            }
            let inner = p.shape();
            Ok(Step::Child(
                p,
                Task {
                    shape: inner,
                    ..task
                },
            ))
        }
        Kind::Transparent => {
            let lenient = lenient.or(transparent_lenient(shape)?);
            let p = p.begin_inner().map_err(reflect_err)?;
            stack.push(Building::Wrapper);
            let inner = p.shape();
            Ok(Step::Child(
                p,
                Task {
                    shape: inner,
                    lenient,
                    ..task
                },
            ))
        }
        Kind::Seq(seq, elem) => open_seq::<W, I>(p, shape, seq, elem, task, r, stack),
        Kind::Map(key, value) => {
            if tag != Tag::Compound {
                return Err(unexpected_type(Tag::Compound, tag));
            }
            r.enter(depth)?;
            reject_misplaced_boxed_slice(value)?;
            let entry_size = ENTRY_OVERHEAD + size_of_shape(key) + size_of_shape(value);
            let p = p.init_map().map_err(reflect_err)?;
            stack.push(Building::Map {
                key,
                value,
                entry_size,
                depth,
                keys: r.keys.open(),
            });
            resume::<W, I>(p, r, stack)
        }
        Kind::Struct(st) => {
            if tag != Tag::Compound {
                return Err(unexpected_type(Tag::Compound, tag));
            }
            if r.budget().allows_duplicate_keys() {
                return last_wins_struct::<W, I>(p, shape, lenient, depth, r);
            }
            r.enter(depth)?;
            let fill = StructFill::new(shape, st)?;
            stack.push(Building::Struct {
                fill,
                depth,
                unknown: r.keys.open(),
            });
            resume::<W, I>(p, r, stack)
        }
        Kind::ByteArray | Kind::IntArray | Kind::LongArray => {
            Ok(Step::Done(read_typed_array::<W, I>(p, tag, r)?))
        }
        leaf @ (Kind::BString | Kind::Scalar(_) | Kind::Enum) => {
            let p = read_leaf::<W, I>(p, shape, leaf, tag, r, lenient)?;
            Ok(Step::Done(p))
        }
    }
}

fn resume<'f, W: Wire, I: Input>(
    p: Part<'f>,
    r: &mut Reader<I>,
    stack: &mut Vec<Building>,
) -> Result<Step<'f, Task>, Error> {
    let step = match stack.last_mut() {
        Some(Building::Seq {
            seq,
            elem,
            elem_tag,
            len,
            next,
            depth,
            lenient,
        }) => {
            if *next == *len {
                Step::Done(p)
            } else {
                let p = match seq {
                    SeqKind::Array(_) => p.begin_nth_field(*next),
                    SeqKind::Set => p.begin_set_item(),
                    SeqKind::List | SeqKind::Slice => p.begin_list_item(),
                }
                .map_err(reflect_err)?;
                *next += 1;
                let task = Task {
                    shape: elem,
                    tag: *elem_tag,
                    depth: *depth + 1,
                    lenient: *lenient,
                };
                Step::Child(p, task)
            }
        }
        Some(Building::Map {
            key,
            value,
            entry_size,
            depth,
            keys,
        }) => next_map_entry::<W, I>(p, key, value, *entry_size, *depth, keys, r)?,
        Some(Building::Struct {
            fill,
            depth,
            unknown,
        }) => next_field::<W, I>(p, fill, *depth, unknown, r)?,
        Some(Building::Wrapper) | None => unreachable!("only containers are resumed"),
    };
    if let Step::Done(_) = step
        && let Some(Building::Map { keys, .. } | Building::Struct { unknown: keys, .. }) =
            stack.pop()
    {
        r.keys.close(&keys);
    }
    Ok(step)
}

fn next_map_entry<'f, W: Wire, I: Input>(
    p: Part<'f>,
    key_shape: &'static Shape,
    value_shape: &'static Shape,
    entry_size: usize,
    depth: usize,
    keys: &mut KeySet,
    r: &mut Reader<I>,
) -> Result<Step<'f, Task>, Error> {
    let entry_tag = r.read_tag()?;
    if entry_tag == Tag::End {
        return Ok(Step::Done(p));
    }
    let at = r.position();
    let key = r.read_str::<W>()?;
    if !r.keys.insert(keys, &key) {
        r.repeated_key(&key, at)?;
    }
    r.charge(entry_size + key_copy_cost(key.len()))?;
    let p = p.begin_key().map_err(reflect_err)?;
    let p = set_str(p, key_shape, key)?;
    let p = p.end().map_err(reflect_err)?;
    let p = p.begin_value().map_err(reflect_err)?;
    Ok(Step::Child(
        p,
        Task {
            shape: value_shape,
            tag: entry_tag,
            depth: depth + 1,
            lenient: Lenient::NONE,
        },
    ))
}

fn next_field<'f, W: Wire, I: Input>(
    mut p: Part<'f>,
    fill: &mut StructFill,
    depth: usize,
    unknown: &mut KeySet,
    r: &mut Reader<I>,
) -> Result<Step<'f, Task>, Error> {
    loop {
        let entry_tag = r.read_tag()?;
        if entry_tag == Tag::End {
            return Ok(Step::Done(fill.finish(
                p,
                r.depth().nested(depth),
                r.budget(),
            )?));
        }
        let at = r.position();
        let key = r.read_key::<W>()?;
        match fill.route(&key).map_err(|e| at_key(e, at))? {
            Route::Field(idx) => {
                let (field, shape, lenient) =
                    fill.begin(p, idx, &key).map_err(|e| at_key(e, at))?;
                let task = Task {
                    shape,
                    tag: entry_tag,
                    depth: depth + 1,
                    lenient,
                };
                match read_if_leaf::<W, I>(field, task, r)? {
                    Step::Done(field) => p = field.end().map_err(reflect_err)?,
                    Step::Child(field, task) => {
                        r.reuse_key(key);
                        return Ok(Step::Child(field, task));
                    }
                }
            }
            Route::Flattened(bucket) => {
                r.charge(ENTRY_OVERHEAD + size_of::<Value>())?;
                let value = read_value::<W, I>(r, entry_tag, depth + 1)?;
                fill.stash(bucket, Key::from(key.as_slice()), value);
            }
            Route::Unknown => {
                if !r.keys.insert(unknown, &key) {
                    return Err(duplicate_key(&key).or_offset(at));
                }
                r.charge(key_copy_cost(key.len()))?;
                r.skip_payload::<W>(entry_tag, depth + 1)?;
            }
        }
        r.reuse_key(key);
    }
}

fn read_if_leaf<'f, W: Wire, I: Input>(
    p: Part<'f>,
    task: Task,
    r: &mut Reader<I>,
) -> Result<Step<'f, Task>, Error> {
    Ok(match kind(task.shape)? {
        leaf @ (Kind::BString | Kind::Scalar(_) | Kind::Enum) => Step::Done(read_leaf::<W, I>(
            p,
            task.shape,
            leaf,
            task.tag,
            r,
            task.lenient,
        )?),
        _ => Step::Child(p, task),
    })
}

fn read_typed_array<'f, W: Wire, I: Input>(
    p: Part<'f>,
    tag: Tag,
    r: &mut Reader<I>,
) -> Result<Part<'f>, Error> {
    let expected = if p.shape().is_type::<ByteArray>() {
        Tag::ByteArray
    } else if p.shape().is_type::<IntArray>() {
        Tag::IntArray
    } else {
        Tag::LongArray
    };
    if tag != expected {
        return Err(unexpected_type(expected, tag));
    }
    let p = match expected {
        Tag::ByteArray => {
            let len = r.read_len::<W>(Tag::Byte)?;
            p.set(ByteArray(r.read_bytes(len)?))
        }
        Tag::IntArray => p.set(IntArray(r.read_int_array::<W>()?)),
        _ => p.set(LongArray(r.read_long_array::<W>()?)),
    };
    p.map_err(reflect_err)
}

fn last_wins_struct<'f, W: Wire, I: Input>(
    p: Part<'f>,
    shape: &'static Shape,
    lenient: Lenient,
    depth: usize,
    r: &mut Reader<I>,
) -> Result<Step<'f, Task>, Error> {
    let at = r.position();
    let value = Value::Compound(read_compound::<W, I>(r, depth)?);
    let p = value_into(
        p,
        shape,
        value,
        r.depth().nested(depth),
        lenient,
        r.budget(),
    )
    .map_err(|e| e.or_offset(at))?;
    Ok(Step::Done(p))
}

fn at_key(e: Error, at: u64) -> Error {
    if matches!(e.kind(), ErrorKind::DuplicateKey { .. }) {
        e.or_offset(at)
    } else {
        e
    }
}

fn read_dynamic<'f, W: Wire, I: Input>(
    p: Part<'f>,
    dynamic: Kind,
    tag: Tag,
    r: &mut Reader<I>,
    depth: usize,
) -> Result<Part<'f>, Error> {
    match dynamic {
        Kind::List => {
            if tag != Tag::List {
                return Err(unexpected_type(Tag::List, tag));
            }
            p.set(read_list::<W, I>(r, depth)?)
        }
        Kind::Compound => {
            if tag != Tag::Compound {
                return Err(unexpected_type(Tag::Compound, tag));
            }
            p.set(read_compound::<W, I>(r, depth)?)
        }
        _ => p.set(read_value::<W, I>(r, tag, depth)?),
    }
    .map_err(reflect_err)
}

fn read_leaf<'f, W: Wire, I: Input>(
    p: Part<'f>,
    shape: &'static Shape,
    leaf: Kind,
    tag: Tag,
    r: &mut Reader<I>,
    lenient: Lenient,
) -> Result<Part<'f>, Error> {
    match leaf {
        Kind::Scalar(scalar) => read_scalar::<W, I>(p, shape, scalar, tag, r, lenient),
        Kind::Enum => read_enum::<W, I>(p, shape, tag, r),
        _ => {
            if tag != Tag::String {
                return Err(unexpected_type(Tag::String, tag));
            }
            set_str(p, shape, r.read_str::<W>()?)
        }
    }
}

fn read_enum<'f, W: Wire, I: Input>(
    p: Part<'f>,
    shape: &'static Shape,
    tag: Tag,
    r: &mut Reader<I>,
) -> Result<Part<'f>, Error> {
    let mode = VariantAs::of(shape)?;
    let lenient = Lenient::of_enum(shape, mode)?;
    let expected = mode.tag();
    if tag != expected {
        if lenient.accepts(tag) {
            let disc = lenient_discriminant(read_wire::<W, I>(r, tag)?, mode)?;
            return select_disc(p, shape, disc);
        }
        return Err(unexpected_type(expected, tag));
    }
    if mode == VariantAs::Str {
        let name = r.read_str::<W>()?;
        return select_named(p, shape, &name);
    }
    select_wire(p, shape, mode, read_wire::<W, I>(r, tag)?)
}

fn read_wire<W: Wire, I: Input>(r: &mut Reader<I>, tag: Tag) -> Result<WireScalar, Error> {
    Ok(match tag {
        Tag::Byte => WireScalar::Byte(r.read_num::<W, i8>()?),
        Tag::Short => WireScalar::Short(r.read_num::<W, i16>()?),
        Tag::Int => WireScalar::Int(r.read_num::<W, i32>()?),
        Tag::Long => WireScalar::Long(r.read_num::<W, i64>()?),
        Tag::Float => WireScalar::Float(r.read_num::<W, f32>()?),
        Tag::Double => WireScalar::Double(r.read_num::<W, f64>()?),
        _ => unreachable!("only number tags are read as numbers"),
    })
}

fn read_scalar<'f, W: Wire, I: Input>(
    p: Part<'f>,
    shape: &'static Shape,
    scalar: ScalarType,
    tag: Tag,
    r: &mut Reader<I>,
    lenient: Lenient,
) -> Result<Part<'f>, Error> {
    let expected =
        scalar_tag(scalar).ok_or_else(|| unsupported(shape, "NBT has no tag for this scalar"))?;
    if tag != expected {
        if lenient.accepts(tag) {
            return set_lenient(p, scalar, read_wire::<W, I>(r, tag)?);
        }
        return Err(unexpected_type(expected, tag));
    }
    if expected == Tag::String {
        return set_str(p, shape, r.read_str::<W>()?);
    }
    set_scalar(p, shape, scalar, read_wire::<W, I>(r, tag)?)
}

fn read_seq_header<W: Wire, I: Input>(tag: Tag, r: &mut Reader<I>) -> Result<(Tag, usize), Error> {
    let elem = match tag {
        Tag::List => r.read_tag()?,
        Tag::ByteArray => Tag::Byte,
        Tag::IntArray => Tag::Int,
        Tag::LongArray => Tag::Long,
        other => return Err(unexpected_type(Tag::List, other)),
    };
    let len = r.read_len::<W>(elem)?;
    if elem == Tag::End && len != 0 {
        return Err(unexpected_end());
    }
    Ok((elem, len))
}

fn read_num_vec<'f, W: Wire, I: Input>(
    p: Part<'f>,
    vec: NumVec,
    len: usize,
    r: &mut Reader<I>,
) -> Result<Part<'f>, Error> {
    match vec {
        NumVec::U8 => p.set(r.read_bytes(len)?),
        NumVec::I8 => p.set(r.read_nums::<W, i8>(len)?),
        NumVec::I16 => p.set(r.read_nums::<W, i16>(len)?),
        NumVec::I32 => p.set(r.read_nums::<W, i32>(len)?),
        NumVec::I64 => p.set(r.read_nums::<W, i64>(len)?),
        NumVec::F32 => p.set(r.read_nums::<W, f32>(len)?),
        NumVec::F64 => p.set(r.read_nums::<W, f64>(len)?),
    }
    .map_err(reflect_err)
}

fn open_seq<'f, W: Wire, I: Input>(
    p: Part<'f>,
    shape: &'static Shape,
    seq: SeqKind,
    elem: &'static Shape,
    task: Task,
    r: &mut Reader<I>,
    stack: &mut Vec<Building>,
) -> Result<Step<'f, Task>, Error> {
    let Task {
        tag,
        depth,
        lenient,
        ..
    } = task;
    check_seq_tag(elem, tag, true, lenient)?;
    if tag == Tag::List {
        r.enter(depth)?;
    }
    reject_misplaced_boxed_slice(elem)?;
    let (elem_tag, len) = read_seq_header::<W, I>(tag, r)?;
    check_seq_tag(elem, tag, len == 0, lenient)?;
    if let Some(vec) = NumVec::of(shape)
        && (elem_tag == vec.elem_tag() || len == 0)
    {
        return Ok(Step::Done(read_num_vec::<W, I>(p, vec, len, r)?));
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
        SeqKind::Set => {
            r.charge_n(len, size_of_shape(elem))?;
            p.init_set().map_err(reflect_err)?
        }
        SeqKind::List => {
            r.charge_n(len, size_of_shape(elem))?;
            p.init_list_with_capacity(r.prealloc(len))
                .map_err(reflect_err)?
        }
        SeqKind::Slice => {
            r.charge_n(len, size_of_shape(elem))?;
            p
        }
    };
    stack.push(Building::Seq {
        seq,
        elem,
        elem_tag,
        len,
        next: 0,
        depth,
        lenient,
    });
    resume::<W, I>(p, r, stack)
}

pub(crate) fn read_document<W: Wire, T: Facet<'static>, I: Input>(
    input: I,
    options: &DecodeOptions,
) -> Result<(T, I), Error> {
    Reader::read_document(input, options, read_root::<W, T, I>)
}

fn read_root<W: Wire, T: Facet<'static>, I: Input>(r: &mut Reader<I>) -> Result<T, Error> {
    let shape = T::SHAPE;
    reject_misplaced_boxed_slice(shape)?;
    let root_tag = r.read_tag()?;
    let p = Partial::alloc::<T>().map_err(reflect_err)?;

    let p = if root_tag == Tag::End {
        if !matches!(kind(shape)?, Kind::Option(_)) {
            return Err(unexpected_end());
        }
        p.set_default().map_err(reflect_err)?
    } else {
        let root_name = if W::ROOT_NAME {
            r.read_str::<W>()?
        } else {
            Vec::new()
        };
        read_named_root::<W, I>(p, shape, root_tag, root_name, r)?
    };

    let built = p.build().map_err(reflect_err)?;
    built.materialize::<T>().map_err(reflect_err)
}

fn read_named_root<'f, W: Wire, I: Input>(
    p: Part<'f>,
    shape: &'static Shape,
    root_tag: Tag,
    root_name: Vec<u8>,
    r: &mut Reader<I>,
) -> Result<Part<'f>, Error> {
    let Some(nr) = super::reflect::as_named_root(shape) else {
        let (p, inner) = match kind(shape)? {
            Kind::Option(inner) if holds_named_root(inner) => {
                (p.begin_some().map_err(reflect_err)?, inner)
            }
            Kind::Pointer(inner) if holds_named_root(inner) => {
                reject_borrowed_target(shape)?;
                r.charge(size_of_shape(inner))?;
                (p.begin_smart_ptr().map_err(reflect_err)?, inner)
            }
            _ => return read_into::<W, I>(p, root_task(shape, root_tag), r),
        };
        return read_named_root::<W, I>(p, inner, root_tag, root_name, r)?
            .end()
            .map_err(reflect_err);
    };
    let p = p
        .begin_nth_field(nr.name_idx)
        .map_err(reflect_err)?
        .set(bstr::BString::from(root_name))
        .map_err(reflect_err)?
        .end()
        .map_err(reflect_err)?
        .begin_nth_field(nr.value_idx)
        .map_err(reflect_err)?;
    read_into::<W, I>(p, root_task(nr.value_shape, root_tag), r)?
        .end()
        .map_err(reflect_err)
}

fn root_task(shape: &'static Shape, tag: Tag) -> Task {
    Task {
        shape,
        tag,
        depth: 0,
        lenient: Lenient::NONE,
    }
}
