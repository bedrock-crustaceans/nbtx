use bstr::BString;

/// A document root together with its name.
///
/// Every binary NBT document has a root name, which the plain functions write as empty and
/// discard when reading. That suits most files, including `level.dat` on both editions.
/// Wrapping the root in `Named` keeps the name, for files where it matters such as a
/// classic `.schematic` (named `Schematic`), or to preserve it when writing data back.
///
/// ```
/// # #[cfg(feature = "big-endian")]
/// # {
/// use nbt::{Encoding, Named, Value};
///
/// let doc = Named::new("hello world", Value::Int(1));
/// let bytes = nbt::to_vec(&doc, Encoding::BigEndian)?;
/// let back: Named<Value> = nbt::from_slice(&bytes, Encoding::BigEndian)?;
/// assert_eq!(back, doc);
/// # }
/// # Ok::<(), nbt::Error>(())
/// ```
///
/// `Named` only has this meaning at the root. Anywhere else, `nbt::facet` writes it as an
/// ordinary compound with two fields, while `nbt::serde` rejects it with
/// [`ErrorKind::Unsupported`](crate::ErrorKind::Unsupported), as it does inside a
/// [`Value`](crate::Value) or SNBT. User types with the same fields are not affected.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "facet", derive(facet::Facet))]
pub struct Named<T> {
    /// The root name, stored as raw bytes like any other NBT string.
    pub name: BString,
    /// The root value.
    pub value: T,
}

impl<T> Named<T> {
    pub fn new(name: impl Into<BString>, value: T) -> Self {
        Self {
            name: name.into(),
            value,
        }
    }

    pub fn into_inner(self) -> T {
        self.value
    }
}
