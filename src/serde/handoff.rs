use std::cell::Cell;

use serde::de::{self, EnumAccess, VariantAccess, Visitor, value::BorrowedStrDeserializer};

use crate::{Error, Result, Value};

const VARIANT: &str = "$nbt::private::Handoff";

thread_local! {
    static SLOT: Cell<Option<Value>> = const { Cell::new(None) };
}

struct ClearOnExit;

impl Drop for ClearOnExit {
    fn drop(&mut self) {
        SLOT.take();
    }
}

pub(crate) fn hand_off<'de, V: Visitor<'de>>(value: Value, visitor: V) -> Result<V::Value> {
    SLOT.set(Some(value));
    let _clear = ClearOnExit;
    visitor.visit_enum(BorrowedStrDeserializer::<Error>::new(VARIANT))
}

pub(crate) fn take_handoff<'de, A: EnumAccess<'de>>(data: A) -> Result<Value, A::Error> {
    let not_handed_off = || de::Error::invalid_type(de::Unexpected::Enum, &"an NBT value");
    let (name, variant) = data.variant::<&str>().map_err(|_| not_handed_off())?;
    if name != VARIANT {
        return Err(not_handed_off());
    }
    variant.unit_variant().map_err(|_| not_handed_off())?;
    SLOT.take().ok_or_else(not_handed_off)
}
