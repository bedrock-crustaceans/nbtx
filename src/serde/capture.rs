use std::marker::PhantomData;

use serde::Serialize;
use serde::ser::{self, Impossible};

use super::{not_a_key, unsupported};
use crate::error::unexpected_type;
use crate::{Error, ErrorKind, Result, Tag};

const MAX_PRESIZE: usize = 4096;

macro_rules! reject {
    ($ok:ty; $($method:ident($($t:ty),*) => $name:literal $tag:ident;)*) => {$(
        fn $method(self, $(_: $t),*) -> Result<$ok> {
            Err(self.reject($name, Tag::$tag))
        }
    )*};
}

macro_rules! reject_seqs {
    () => {
        fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq> {
            Err(self.reject("sequence", Tag::List))
        }

        fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple> {
            Err(self.reject("tuple", Tag::List))
        }
    };
}

macro_rules! reject_containers {
    ($ok:ty) => {
        fn serialize_some<V: Serialize + ?Sized>(self, _: &V) -> Result<$ok> {
            Err(self.reject("Option", Tag::End))
        }

        fn serialize_newtype_variant<V: Serialize + ?Sized>(
            self,
            _: &'static str,
            _: u32,
            _: &'static str,
            _: &V,
        ) -> Result<$ok> {
            Err(self.reject("enum", Tag::Compound))
        }

        fn serialize_tuple_struct(
            self,
            _: &'static str,
            _: usize,
        ) -> Result<Self::SerializeTupleStruct> {
            Err(self.reject("tuple struct", Tag::Compound))
        }

        fn serialize_tuple_variant(
            self,
            _: &'static str,
            _: u32,
            _: &'static str,
            _: usize,
        ) -> Result<Self::SerializeTupleVariant> {
            Err(self.reject("enum", Tag::Compound))
        }

        fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap> {
            Err(self.reject("map", Tag::Compound))
        }

        fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeStruct> {
            Err(self.reject("struct", Tag::Compound))
        }

        fn serialize_struct_variant(
            self,
            _: &'static str,
            _: u32,
            _: &'static str,
            _: usize,
        ) -> Result<Self::SerializeStructVariant> {
            Err(self.reject("enum", Tag::Compound))
        }
    };
}

pub(crate) struct TextSer(fn(&'static str) -> Error);

impl TextSer {
    pub(crate) const KEY: TextSer = TextSer(not_a_key);
    pub(crate) const STRING: TextSer =
        TextSer(|type_name| unsupported(type_name, "expected a string"));

    fn reject(&self, type_name: &'static str, _: Tag) -> Error {
        (self.0)(type_name)
    }
}

impl ser::Serializer for TextSer {
    type Ok = Vec<u8>;
    type Error = Error;
    type SerializeSeq = Impossible<Vec<u8>, Error>;
    type SerializeTuple = Impossible<Vec<u8>, Error>;
    type SerializeTupleStruct = Impossible<Vec<u8>, Error>;
    type SerializeTupleVariant = Impossible<Vec<u8>, Error>;
    type SerializeMap = Impossible<Vec<u8>, Error>;
    type SerializeStruct = Impossible<Vec<u8>, Error>;
    type SerializeStructVariant = Impossible<Vec<u8>, Error>;

    fn serialize_str(self, v: &str) -> Result<Vec<u8>> {
        Ok(v.as_bytes().to_vec())
    }

    fn serialize_bytes(self, v: &[u8]) -> Result<Vec<u8>> {
        Ok(v.to_vec())
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<Vec<u8>> {
        Ok(variant.as_bytes().to_vec())
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        v: &T,
    ) -> Result<Vec<u8>> {
        v.serialize(self)
    }

    reject! { Vec<u8>;
        serialize_bool(bool) => "bool" Byte;
        serialize_i8(i8) => "i8" Byte;
        serialize_i16(i16) => "i16" Short;
        serialize_i32(i32) => "i32" Int;
        serialize_i64(i64) => "i64" Long;
        serialize_i128(i128) => "i128" End;
        serialize_u8(u8) => "u8" Byte;
        serialize_u16(u16) => "u16" Short;
        serialize_u32(u32) => "u32" Int;
        serialize_u64(u64) => "u64" Long;
        serialize_u128(u128) => "u128" End;
        serialize_f32(f32) => "f32" Float;
        serialize_f64(f64) => "f64" Double;
        serialize_char(char) => "char" String;
        serialize_none() => "Option" End;
        serialize_unit() => "()" End;
        serialize_unit_struct(&'static str) => "unit struct" Compound;
    }

    fn is_human_readable(&self) -> bool {
        true
    }

    reject_seqs!();
    reject_containers!(Vec<u8>);
}

pub(crate) trait ArrayElem: Sized {
    const ARRAY: Tag;
    const TAG: Tag;

    fn from_wide(v: i64) -> Self;
}

impl ArrayElem for i32 {
    const ARRAY: Tag = Tag::IntArray;
    const TAG: Tag = Tag::Int;

    fn from_wide(v: i64) -> i32 {
        v as i32
    }
}

impl ArrayElem for i64 {
    const ARRAY: Tag = Tag::LongArray;
    const TAG: Tag = Tag::Long;

    fn from_wide(v: i64) -> i64 {
        v
    }
}

pub(crate) struct ArraySer<T>(PhantomData<T>);

impl<T: ArrayElem> ArraySer<T> {
    pub(crate) fn new() -> Self {
        ArraySer(PhantomData)
    }

    #[allow(clippy::unused_self)]
    fn reject(&self, _: &'static str, found: Tag) -> Error {
        unexpected_type(T::ARRAY, found)
    }
}

impl<T: ArrayElem> ser::Serializer for ArraySer<T> {
    type Ok = Vec<T>;
    type Error = Error;
    type SerializeSeq = ArraySeq<T>;
    type SerializeTuple = ArraySeq<T>;
    type SerializeTupleStruct = Impossible<Vec<T>, Error>;
    type SerializeTupleVariant = Impossible<Vec<T>, Error>;
    type SerializeMap = Impossible<Vec<T>, Error>;
    type SerializeStruct = Impossible<Vec<T>, Error>;
    type SerializeStructVariant = Impossible<Vec<T>, Error>;

    fn serialize_seq(self, len: Option<usize>) -> Result<ArraySeq<T>> {
        Ok(ArraySeq(Vec::with_capacity(
            len.unwrap_or(0).min(MAX_PRESIZE),
        )))
    }

    fn serialize_tuple(self, len: usize) -> Result<ArraySeq<T>> {
        self.serialize_seq(Some(len))
    }

    fn serialize_newtype_struct<V: Serialize + ?Sized>(
        self,
        _: &'static str,
        v: &V,
    ) -> Result<Vec<T>> {
        v.serialize(self)
    }

    reject! { Vec<T>;
        serialize_bool(bool) => "bool" Byte;
        serialize_i8(i8) => "i8" Byte;
        serialize_i16(i16) => "i16" Short;
        serialize_i32(i32) => "i32" Int;
        serialize_i64(i64) => "i64" Long;
        serialize_i128(i128) => "i128" End;
        serialize_u8(u8) => "u8" Byte;
        serialize_u16(u16) => "u16" Short;
        serialize_u32(u32) => "u32" Int;
        serialize_u64(u64) => "u64" Long;
        serialize_u128(u128) => "u128" End;
        serialize_f32(f32) => "f32" Float;
        serialize_f64(f64) => "f64" Double;
        serialize_char(char) => "char" String;
        serialize_str(&str) => "str" String;
        serialize_bytes(&[u8]) => "bytes" ByteArray;
        serialize_none() => "Option" End;
        serialize_unit() => "()" End;
        serialize_unit_struct(&'static str) => "unit struct" Compound;
        serialize_unit_variant(&'static str, u32, &'static str) => "enum" String;
    }

    fn is_human_readable(&self) -> bool {
        false
    }

    reject_containers!(Vec<T>);
}

pub(crate) struct ArraySeq<T>(Vec<T>);

impl<T: ArrayElem> ser::SerializeSeq for ArraySeq<T> {
    type Ok = Vec<T>;
    type Error = Error;

    fn serialize_element<V: Serialize + ?Sized>(&mut self, v: &V) -> Result<()> {
        self.0.push(v.serialize(ElemSer(PhantomData))?);
        Ok(())
    }

    fn end(self) -> Result<Vec<T>> {
        Ok(self.0)
    }
}

impl<T: ArrayElem> ser::SerializeTuple for ArraySeq<T> {
    type Ok = Vec<T>;
    type Error = Error;

    fn serialize_element<V: Serialize + ?Sized>(&mut self, v: &V) -> Result<()> {
        ser::SerializeSeq::serialize_element(self, v)
    }

    fn end(self) -> Result<Vec<T>> {
        Ok(self.0)
    }
}

struct ElemSer<T>(PhantomData<T>);

impl<T: ArrayElem> ElemSer<T> {
    #[allow(clippy::unused_self)]
    fn reject(&self, _: &'static str, found: Tag) -> Error {
        Error::new(ErrorKind::HeterogeneousList {
            expected: T::TAG,
            found,
        })
    }

    fn accept(self, tag: Tag, v: i64) -> Result<T> {
        if tag == T::TAG {
            Ok(T::from_wide(v))
        } else {
            Err(self.reject("", tag))
        }
    }
}

impl<T: ArrayElem> ser::Serializer for ElemSer<T> {
    type Ok = T;
    type Error = Error;
    type SerializeSeq = Impossible<T, Error>;
    type SerializeTuple = Impossible<T, Error>;
    type SerializeTupleStruct = Impossible<T, Error>;
    type SerializeTupleVariant = Impossible<T, Error>;
    type SerializeMap = Impossible<T, Error>;
    type SerializeStruct = Impossible<T, Error>;
    type SerializeStructVariant = Impossible<T, Error>;

    fn serialize_i32(self, v: i32) -> Result<T> {
        self.accept(Tag::Int, v.into())
    }

    fn serialize_u32(self, v: u32) -> Result<T> {
        self.accept(Tag::Int, v.cast_signed().into())
    }

    fn serialize_i64(self, v: i64) -> Result<T> {
        self.accept(Tag::Long, v)
    }

    fn serialize_u64(self, v: u64) -> Result<T> {
        self.accept(Tag::Long, v.cast_signed())
    }

    fn serialize_newtype_struct<V: Serialize + ?Sized>(self, _: &'static str, v: &V) -> Result<T> {
        v.serialize(self)
    }

    reject! { T;
        serialize_bool(bool) => "bool" Byte;
        serialize_i8(i8) => "i8" Byte;
        serialize_i16(i16) => "i16" Short;
        serialize_i128(i128) => "i128" End;
        serialize_u8(u8) => "u8" Byte;
        serialize_u16(u16) => "u16" Short;
        serialize_u128(u128) => "u128" End;
        serialize_f32(f32) => "f32" Float;
        serialize_f64(f64) => "f64" Double;
        serialize_char(char) => "char" String;
        serialize_str(&str) => "str" String;
        serialize_bytes(&[u8]) => "bytes" ByteArray;
        serialize_none() => "Option" End;
        serialize_unit() => "()" End;
        serialize_unit_struct(&'static str) => "unit struct" Compound;
        serialize_unit_variant(&'static str, u32, &'static str) => "enum" String;
    }

    fn is_human_readable(&self) -> bool {
        false
    }

    reject_seqs!();
    reject_containers!(T);
}
