# Migrating from nbtx

`nbt` replaces `nbtx`. Most of the change is renaming, which the compiler points out. The
[behavior changes](#behavior-changes) compile without errors but change the bytes written or
the input accepted, so check those first.

### Behavior changes

Typed structs, when encoding:

| Type or attribute | `nbtx` | `nbt::facet` | To keep the old bytes |
| --- | --- | --- | --- |
| `Vec<i32>`, `[i32; N]` | `IntArray` | `List` of `Int` | use `nbt::IntArray` |
| `Vec<i64>`, `[i64; N]` | `LongArray` | `List` of `Long` | use `nbt::LongArray` |
| `skip`, `skip_serializing_if` | ignored, always written | left out | remove the attribute |
| `flatten` | ignored, a nested compound | merged into the parent | remove the attribute |
| `transparent` newtypes | ignored, `{"0": value}` | the inner value | remove the attribute |

Typed structs, when decoding:

| Input | `nbtx` | `nbt::facet` | To keep the old behavior |
| --- | --- | --- | --- |
| unknown key | error | ignored | add `#[facet(deny_unknown_fields)]` |
| missing field, in a type implementing `Default` | the default | error | add `#[facet(default)]` |
| an `IntArray` or `LongArray` for a `Vec` | accepted | error | see below |
| a `List` of `Byte` for a `Vec<u8>` | accepted | error | |
| `Byte` other than 0 or 1 for a `bool` | `false` | `true` | |

Minecraft often stores these integers as a `List`, which is what `Vec<i32>` now writes. To
write lists but still read the arrays that `nbtx` wrote, use `lenient_width` with the type of
the elements:

```rust
use facet::Facet;

#[derive(Facet)]
struct Piston {
    #[facet(nbt::lenient_width(i32))]
    attached_blocks: Vec<i32>,
}
```

Everywhere:

| Input | `nbtx` | `nbt` |
| --- | --- | --- |
| repeated key in a compound | keeps the first | error, or keeps the last with `with_allow_duplicate_keys` |
| a string over 32,767 bytes | error when written, in every encoding | written up to 65,535 bytes in `BigEndian`, and longer in `NetworkLittleEndian` |
| a string over 32,767 bytes, read from `NetworkLittleEndian` | error | accepted, but an error when written to `LittleEndian`, so check the length of untrusted text you save |
| nesting | up to 128 deep | up to 512 deep, see `DecodeOptions::with_max_depth` |
| data after the document | ignored | ignored by `from_reader`, an error in `from_slice` |

### Functions

The encoding is now an argument. The functions in the crate root take a `Value`, `Compound`,
`List` or `Named`, and those in `nbt::facet` or `nbt::serde` take your own types.

| `nbtx` | `nbt` |
| --- | --- |
| `from_be_bytes(&mut reader)` | `from_reader(&mut reader, Encoding::BigEndian)`, or `from_slice` for a whole slice |
| `from_le_bytes(&mut reader)` | the same with `Encoding::LittleEndian` |
| `from_varint_bytes(&mut reader)` | the same with `Encoding::NetworkLittleEndian` |
| `from_le_bytes_or_default(&mut reader)` | `from_reader::<Option<T>>(..)?.unwrap_or_default()` |
| `from_le_bytes_with(&mut reader, options)` | `from_reader_with(&mut reader, encoding, &options)` |
| `to_le_bytes(&value)` | `to_vec(&value, Encoding::LittleEndian)` |
| `to_le_bytes_in(&mut writer, &value)` | `to_writer(&mut writer, &value, Encoding::LittleEndian)`, or `append_to_vec` for a `Vec<u8>` |
| `to_value`, `from_value` | `nbt::facet::to_value`, `nbt::facet::from_value` |
| `to_string`, `from_string` | `nbt::snbt::to_string`, `nbt::snbt::from_str`, or the same in `nbt::facet::snbt` |

`DecodeOptions` is built with `DecodeOptions::new().with_max_bytes(..)`, and `max_nodes` is
replaced by `max_memory`, a limit in bytes.

### Types

| `nbtx` | `nbt` |
| --- | --- |
| `ValueList` | `List` |
| `ValueList::iter()`, `get(i)` | `iter_cloned()`, `get_cloned(i)`, or `as_ints()`, `as_compounds()` and so on to borrow |
| `ValueList::element_type()` | `List::element_tag()` |
| `FieldType` | `Tag` |
| `Compound`, an `IndexMap` alias | `Compound`, its own type with typed getters such as `get_int` |
| `compound.insert("key".into(), value)` | `compound.insert("key", value)` |
| `shift_remove` or `swap_remove`, `sort_unstable_keys` | `remove`, `sort_keys` |
| `compound.insert("key".into(), bytes.into())` with a `&[u8]` | the same bytes become a `ByteArray`, so use `BStr::new(bytes)` for a `String` |
| `key.as_slice()` | `key.as_bytes()` |
| `value.discriminant()` | `value.tag()` |
| `value.as_int()` returning `Option<&i32>` | returns `Option<i32>`, for every number type |
| `as_string`, `into_string` | `as_bstr` or `as_str`, `into_bstring` |
| the `Error` enum | `Error::kind()`, returning an `ErrorKind` |

### Attributes

| `nbtx` | `nbt` |
| --- | --- |
| `#[facet(nbtx::allow_unknown_fields)]` | remove it |
| `#[facet(nbtx::variant_as(..))]` | `#[facet(nbt::variant_as(..))]` |
| `#[facet(nbtx::lenient_width(..))]` | `#[facet(nbt::lenient_width(..))]` |
