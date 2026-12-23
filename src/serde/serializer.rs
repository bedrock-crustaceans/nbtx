use std::io::Write;

use serde::Serialize;
use serde::ser;

use super::write::{Open, RootSer};
use crate::binary::dispatch;
use crate::{EncodeOptions, Encoding, Error, Result};

/// A serde serializer that encodes NBT documents into a writer.
///
/// Each value serialized through `&mut Serializer` is a whole document, following the same
/// rules as [`to_vec`](super::to_vec), with an empty root name unless the value is a
/// [`Named`](crate::Named), and a lone `TAG_End` for `None`. It is meant for places where
/// serde needs a serializer instead of a function, such as `serde_transcode`, or for
/// writing several documents to the same writer.
///
/// Each document is built in memory and written once it is complete, so a document that
/// fails to encode writes nothing. The buffer is reused between documents.
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "network-little-endian")]
/// # {
/// use nbt::Encoding;
/// use nbt::serde::Serializer;
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// struct Player {
///     name: String,
///     level: i32,
/// }
///
/// let mut ser = Serializer::new(Vec::new(), Encoding::NetworkLittleEndian);
/// Player { name: "Steve".into(), level: 30 }.serialize(&mut ser)?;
/// let bytes = ser.into_inner();
///
/// let value: nbt::Value = nbt::from_slice(&bytes, Encoding::NetworkLittleEndian)?;
/// assert_eq!(value.get("level"), Some(&nbt::Value::Int(30)));
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
pub struct Serializer<W> {
    writer: W,
    buf: Vec<u8>,
    encoding: Encoding,
    max_depth: usize,
}

impl<W: Write> Serializer<W> {
    /// Creates a serializer writing to `writer`, with the same limits as
    /// [`to_writer`](super::to_writer).
    pub fn new(writer: W, encoding: Encoding) -> Self {
        Self::new_with(writer, encoding, &EncodeOptions::new())
    }

    /// Creates a serializer writing to `writer`, with custom limits.
    pub fn new_with(writer: W, encoding: Encoding, options: &EncodeOptions) -> Self {
        Serializer {
            writer,
            buf: Vec::new(),
            encoding,
            max_depth: super::encode_depth(options),
        }
    }

    /// Returns a reference to the inner writer of the serializer.
    pub fn get_ref(&self) -> &W {
        &self.writer
    }

    /// Returns a mutable reference to the inner writer of the serializer, for writing to it
    /// between documents.
    pub fn get_mut(&mut self) -> &mut W {
        &mut self.writer
    }

    /// Returns the inner writer of the serializer.
    pub fn into_inner(self) -> W {
        self.writer
    }

    fn write(&mut self) -> Result<()> {
        flush(&mut self.writer, &mut self.buf)
    }
}

fn flush<W: Write>(writer: &mut W, buf: &mut Vec<u8>) -> Result<()> {
    let written = writer.write_all(buf);
    buf.clear();
    Ok(written?)
}

/// The root sequence, map or struct of a document being written by a [`Serializer`],
/// writing the document once it ends.
pub struct SerializeRoot<'a, W> {
    open: Encoded<'a>,
    writer: &'a mut W,
}

macro_rules! encoded {
    ($($feature:literal => $wire:ident,)*) => {
        enum Encoded<'a> {
            $(
                #[cfg(feature = $feature)]
                $wire(Open<'a, crate::binary::$wire>),
            )*
        }

        $(
            #[cfg(feature = $feature)]
            impl<'a> From<Open<'a, crate::binary::$wire>> for Encoded<'a> {
                fn from(open: Open<'a, crate::binary::$wire>) -> Self {
                    Encoded::$wire(open)
                }
            }
        )*
    };
}

encoded! {
    "big-endian" => Be,
    "little-endian" => Le,
    "network-little-endian" => Net,
    "network-big-endian" => NetBe,
}

macro_rules! each {
    ($open:expr, $o:ident => $body:expr) => {
        match $open {
            #[cfg(feature = "big-endian")]
            Encoded::Be($o) => $body,
            #[cfg(feature = "little-endian")]
            Encoded::Le($o) => $body,
            #[cfg(feature = "network-little-endian")]
            Encoded::Net($o) => $body,
            #[cfg(feature = "network-big-endian")]
            Encoded::NetBe($o) => $body,
        }
    };
}

macro_rules! root {
    ($ser:ident, $root:ident => $body:expr) => {{
        $ser.buf.clear();
        dispatch!($ser.encoding, E => {
            let $root = RootSer::<E>::new(&mut $ser.buf, $ser.max_depth);
            $body
        })
    }};
}

macro_rules! scalars {
    ($($method:ident($($arg:ident: $t:ty),*);)*) => {$(
        fn $method(self, $($arg: $t),*) -> Result<()> {
            root!(self, root => root.$method($($arg),*))?;
            self.write()
        }
    )*};
}

macro_rules! opens {
    ($($method:ident($($arg:ident: $t:ty),*) => $kind:ident;)*) => {$(
        fn $method(self, $($arg: $t),*) -> Result<SerializeRoot<'a, W>> {
            let open = root!(self, root => Encoded::from(Open::$kind(root.$method($($arg),*)?)));
            Ok(SerializeRoot { open, writer: &mut self.writer })
        }
    )*};
}

impl<'a, W: Write> ser::Serializer for &'a mut Serializer<W> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = SerializeRoot<'a, W>;
    type SerializeTuple = SerializeRoot<'a, W>;
    type SerializeTupleStruct = SerializeRoot<'a, W>;
    type SerializeTupleVariant = SerializeRoot<'a, W>;
    type SerializeMap = SerializeRoot<'a, W>;
    type SerializeStruct = SerializeRoot<'a, W>;
    type SerializeStructVariant = SerializeRoot<'a, W>;

    scalars! {
        serialize_bool(v: bool);
        serialize_i8(v: i8);
        serialize_i16(v: i16);
        serialize_i32(v: i32);
        serialize_i64(v: i64);
        serialize_i128(v: i128);
        serialize_u8(v: u8);
        serialize_u16(v: u16);
        serialize_u32(v: u32);
        serialize_u64(v: u64);
        serialize_u128(v: u128);
        serialize_f32(v: f32);
        serialize_f64(v: f64);
        serialize_char(v: char);
        serialize_str(v: &str);
        serialize_bytes(v: &[u8]);
        serialize_none();
        serialize_unit();
        serialize_unit_struct(name: &'static str);
        serialize_unit_variant(name: &'static str, index: u32, variant: &'static str);
    }

    opens! {
        serialize_seq(len: Option<usize>) => Seq;
        serialize_tuple(len: usize) => Seq;
        serialize_tuple_struct(name: &'static str, len: usize) => TupleStruct;
        serialize_tuple_variant(name: &'static str, index: u32, variant: &'static str, len: usize) => Seq;
        serialize_map(len: Option<usize>) => Map;
        serialize_struct(name: &'static str, len: usize) => Struct;
        serialize_struct_variant(name: &'static str, index: u32, variant: &'static str, len: usize) => Map;
    }

    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> Result<()> {
        root!(self, root => root.serialize_some(v))?;
        self.write()
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        v: &T,
    ) -> Result<()> {
        root!(self, root => root.serialize_newtype_struct(name, v))?;
        self.write()
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        v: &T,
    ) -> Result<()> {
        root!(self, root => root.serialize_newtype_variant(name, index, variant, v))?;
        self.write()
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

impl<W: Write> SerializeRoot<'_, W> {
    fn end(self) -> Result<()> {
        let buf = each!(self.open, o => o.finish())?;
        flush(self.writer, buf)
    }
}

impl<W: Write> ser::SerializeSeq for SerializeRoot<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        each!(&mut self.open, o => o.element(v))
    }

    fn end(self) -> Result<()> {
        SerializeRoot::end(self)
    }
}

impl<W: Write> ser::SerializeTuple for SerializeRoot<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        each!(&mut self.open, o => o.element(v))
    }

    fn end(self) -> Result<()> {
        SerializeRoot::end(self)
    }
}

impl<W: Write> ser::SerializeTupleStruct for SerializeRoot<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        each!(&mut self.open, o => o.element(v))
    }

    fn end(self) -> Result<()> {
        SerializeRoot::end(self)
    }
}

impl<W: Write> ser::SerializeTupleVariant for SerializeRoot<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        each!(&mut self.open, o => o.element(v))
    }

    fn end(self) -> Result<()> {
        SerializeRoot::end(self)
    }
}

impl<W: Write> ser::SerializeMap for SerializeRoot<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<()> {
        each!(&mut self.open, o => o.key(key))
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<()> {
        each!(&mut self.open, o => o.value(v))
    }

    fn end(self) -> Result<()> {
        SerializeRoot::end(self)
    }
}

impl<W: Write> ser::SerializeStruct for SerializeRoot<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, v: &T) -> Result<()> {
        each!(&mut self.open, o => o.field(key, v))
    }

    fn end(self) -> Result<()> {
        SerializeRoot::end(self)
    }
}

impl<W: Write> ser::SerializeStructVariant for SerializeRoot<'_, W> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, v: &T) -> Result<()> {
        each!(&mut self.open, o => o.field(key, v))
    }

    fn end(self) -> Result<()> {
        SerializeRoot::end(self)
    }
}
