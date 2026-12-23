use bstr::BString;

use crate::error::{unexpected_end, unexpected_type};
use crate::value::discard;
use crate::{Compound, Error, List, Named, Result, Tag, Value};

pub(crate) mod sealed {
    use crate::{Compound, List, Result, Tag, Value};

    #[derive(Clone, Copy)]
    pub enum NodeRef<'a> {
        Value(&'a Value),
        Compound(&'a Compound),
        List(&'a List),
    }

    impl NodeRef<'_> {
        pub fn tag(&self) -> Tag {
            match self {
                NodeRef::Value(v) => v.tag(),
                NodeRef::Compound(_) => Tag::Compound,
                NodeRef::List(_) => Tag::List,
            }
        }
    }

    pub trait Node: Sized {
        const TAG: Option<Tag>;

        fn from_value(value: Value) -> Result<Self>;

        fn as_node(&self) -> NodeRef<'_>;
    }

    pub trait Document: Sized {
        const TAG: Option<Tag>;

        fn from_root(root: Option<(Vec<u8>, Value)>) -> Result<Self>;

        fn as_root(&self) -> Option<(&[u8], NodeRef<'_>)>;
    }
}

use sealed::NodeRef;

/// A dynamic NBT tree, implemented by [`Value`], [`Compound`] and [`List`].
///
/// The `nbt::snbt` functions read and write these with the `snbt` feature. Decoding into a
/// [`Compound`] or [`List`] requires that tag, while a [`Value`] accepts any.
///
/// This trait is sealed.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a dynamic NBT type",
    label = "expected `Value`, `Compound`, `List` or `Named`",
    note = "to use your own types, call the function of the same name in `nbt::facet` or `nbt::serde`"
)]
pub trait Node: sealed::Node {}

/// A binary document root: a [`Node`], optionally wrapped in [`Named`] and [`Option`].
///
/// [`Named`] keeps the root name, and [`Option`] accepts the lone `TAG_End` root that
/// Bedrock sends for a missing document. The binary functions at the crate root, such as
/// [`from_slice`](crate::from_slice) and [`to_vec`](crate::to_vec), read and write these.
///
/// This trait is sealed.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a dynamic NBT type",
    label = "expected `Value`, `Compound`, `List` or `Named`",
    note = "to use your own types, call the function of the same name in `nbt::facet` or `nbt::serde`"
)]
pub trait Document: sealed::Document {}

fn reject(expected: Tag, value: Value) -> Error {
    let found = value.tag();
    discard(value);
    unexpected_type(expected, found)
}

impl sealed::Node for Value {
    const TAG: Option<Tag> = None;

    fn from_value(value: Value) -> Result<Self> {
        Ok(value)
    }

    fn as_node(&self) -> NodeRef<'_> {
        NodeRef::Value(self)
    }
}

impl sealed::Node for Compound {
    const TAG: Option<Tag> = Some(Tag::Compound);

    fn from_value(value: Value) -> Result<Self> {
        match value {
            Value::Compound(c) => Ok(c),
            other => Err(reject(Tag::Compound, other)),
        }
    }

    fn as_node(&self) -> NodeRef<'_> {
        NodeRef::Compound(self)
    }
}

impl sealed::Node for List {
    const TAG: Option<Tag> = Some(Tag::List);

    fn from_value(value: Value) -> Result<Self> {
        match value {
            Value::List(l) => Ok(l),
            other => Err(reject(Tag::List, other)),
        }
    }

    fn as_node(&self) -> NodeRef<'_> {
        NodeRef::List(self)
    }
}

impl Node for Value {}
impl Node for Compound {}
impl Node for List {}

impl<T: Node> sealed::Document for T {
    const TAG: Option<Tag> = <T as sealed::Node>::TAG;

    fn from_root(root: Option<(Vec<u8>, Value)>) -> Result<Self> {
        let (_, value) = root.ok_or_else(unexpected_end)?;
        T::from_value(value)
    }

    fn as_root(&self) -> Option<(&[u8], NodeRef<'_>)> {
        Some((b"", self.as_node()))
    }
}

impl<T: Node> sealed::Document for Named<T> {
    const TAG: Option<Tag> = <T as sealed::Node>::TAG;

    fn from_root(root: Option<(Vec<u8>, Value)>) -> Result<Self> {
        let (name, value) = root.ok_or_else(unexpected_end)?;
        Ok(Named::new(BString::from(name), T::from_value(value)?))
    }

    fn as_root(&self) -> Option<(&[u8], NodeRef<'_>)> {
        Some((self.name.as_slice(), self.value.as_node()))
    }
}

impl<T: Node> sealed::Document for Option<T> {
    const TAG: Option<Tag> = <T as sealed::Node>::TAG;

    fn from_root(root: Option<(Vec<u8>, Value)>) -> Result<Self> {
        root.map(|(_, value)| T::from_value(value)).transpose()
    }

    fn as_root(&self) -> Option<(&[u8], NodeRef<'_>)> {
        self.as_ref().map(|node| (&b""[..], node.as_node()))
    }
}

impl<T: Node> sealed::Document for Option<Named<T>> {
    const TAG: Option<Tag> = <T as sealed::Node>::TAG;

    fn from_root(root: Option<(Vec<u8>, Value)>) -> Result<Self> {
        root.map(|root| <Named<T> as sealed::Document>::from_root(Some(root)))
            .transpose()
    }

    fn as_root(&self) -> Option<(&[u8], NodeRef<'_>)> {
        self.as_ref().and_then(sealed::Document::as_root)
    }
}

impl<T: Node> Document for T {}
impl<T: Node> Document for Named<T> {}
impl<T: Node> Document for Option<T> {}
impl<T: Node> Document for Option<Named<T>> {}
