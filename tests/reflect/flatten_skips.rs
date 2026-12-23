#![allow(clippy::box_collection)]

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use facet::Facet;
use nbt::facet::{from_value, to_value};
use nbt::{Compound, Encoding, ErrorKind, Value, compound};

#[derive(Facet, Debug, PartialEq)]
struct Inner {
    x: i32,
    y: Option<i32>,
}

fn is_zero(n: &i32) -> bool {
    *n == 0
}

fn unsupported_reason<T: for<'a> Facet<'a>>(value: &T) -> &'static str {
    let bytes = nbt::facet::to_vec(value, Encoding::LittleEndian).unwrap_err();
    let tree = to_value(value).unwrap_err();
    match (bytes.kind(), tree.kind()) {
        (ErrorKind::Unsupported { reason, .. }, ErrorKind::Unsupported { reason: other, .. }) => {
            assert_eq!(reason, other);
            reason
        }
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

fn encodes<T: for<'a> Facet<'a>>(value: &T, expected: &Value) {
    assert_eq!(&to_value(value).unwrap(), expected);
    let bytes = nbt::facet::to_vec(value, Encoding::LittleEndian).unwrap();
    assert_eq!(
        bytes,
        nbt::to_vec(expected, Encoding::LittleEndian).unwrap()
    );
}

#[test]
fn a_predicate_on_an_option_of_a_pointer_is_unsupported_rather_than_dropping_it() {
    #[derive(Facet)]
    struct BoxedStruct {
        n: i32,
        #[facet(flatten, skip_serializing_if = Option::is_none)]
        extra: Option<Box<Inner>>,
    }
    #[derive(Facet)]
    struct SharedCompound {
        n: i32,
        #[facet(flatten, skip_serializing_if = Option::is_none)]
        extra: Option<Arc<Compound>>,
    }
    #[derive(Facet)]
    struct Middle {
        #[facet(flatten)]
        inner: Option<Box<Inner>>,
    }
    #[derive(Facet)]
    struct Nested {
        n: i32,
        #[facet(flatten, skip_serializing_if = Option::is_none)]
        extra: Option<Middle>,
    }
    let inner = || Box::new(Inner { x: 1, y: None });
    let reasons = [
        unsupported_reason(&BoxedStruct {
            n: 1,
            extra: Some(inner()),
        }),
        unsupported_reason(&SharedCompound {
            n: 1,
            extra: Some(Arc::new(compound! { "a" => 1 })),
        }),
        unsupported_reason(&Nested {
            n: 1,
            extra: Some(Middle {
                inner: Some(inner()),
            }),
        }),
    ];
    for reason in reasons {
        assert!(reason.contains("skip_serializing_if"), "{reason}");
    }
}

#[test]
fn a_predicate_beside_a_flattened_pointer_to_a_map_is_unsupported_rather_than_a_panic() {
    #[derive(Facet)]
    struct Boxed {
        #[facet(skip_serializing_if = is_zero)]
        n: i32,
        #[facet(flatten)]
        extra: Box<HashMap<String, i32>>,
    }
    #[derive(Facet)]
    struct Shared {
        #[facet(flatten)]
        extra: Arc<BTreeMap<String, i32>>,
    }
    #[derive(Facet)]
    struct Nested {
        #[facet(skip_serializing_if = is_zero)]
        n: i32,
        #[facet(flatten)]
        shared: Shared,
    }
    #[derive(Facet)]
    struct BoxedOption {
        #[facet(skip_serializing_if = is_zero)]
        n: i32,
        #[facet(flatten)]
        extra: Box<Option<Inner>>,
    }
    let reasons = [
        unsupported_reason(&Boxed {
            n: 1,
            extra: Box::default(),
        }),
        unsupported_reason(&Nested {
            n: 1,
            shared: Shared {
                extra: Arc::default(),
            },
        }),
        unsupported_reason(&BoxedOption {
            n: 1,
            extra: Box::new(None),
        }),
    ];
    for reason in reasons {
        assert!(reason.contains("skip_serializing_if"), "{reason}");
    }
}

#[test]
fn flattened_pointers_without_a_conflicting_predicate_encode() {
    #[derive(Facet)]
    struct Plain {
        n: i32,
        #[facet(flatten)]
        extra: Option<Box<Inner>>,
        #[facet(flatten)]
        rest: Box<BTreeMap<String, i32>>,
    }
    #[derive(Facet)]
    struct Sibling {
        #[facet(skip_serializing_if = is_zero)]
        n: i32,
        #[facet(flatten)]
        extra: Option<Box<Inner>>,
        #[facet(flatten)]
        rest: Box<Compound>,
    }
    #[derive(Facet)]
    struct Middle {
        id: i32,
        #[facet(flatten)]
        inner: Option<Box<Inner>>,
    }
    #[derive(Facet)]
    struct Nested {
        #[facet(flatten, skip_serializing_if = Option::is_none)]
        middle: Option<Middle>,
    }
    let inner = || Some(Box::new(Inner { x: 1, y: None }));
    encodes(
        &Plain {
            n: 1,
            extra: inner(),
            rest: Box::new([("a".into(), 2)].into()),
        },
        &compound! { "n" => 1, "x" => 1, "a" => 2 }.into(),
    );
    encodes(
        &Sibling {
            n: 0,
            extra: inner(),
            rest: Box::new(compound! { "a" => 2 }),
        },
        &compound! { "x" => 1, "a" => 2 }.into(),
    );
    encodes(
        &Nested {
            middle: Some(Middle {
                id: 5,
                inner: inner(),
            }),
        },
        &compound! { "id" => 5, "x" => 1 }.into(),
    );
}

#[test]
fn a_predicate_on_a_large_flattened_map_encodes_in_linear_time() {
    #[derive(Facet)]
    struct Large {
        #[facet(flatten, skip_serializing_if = BTreeMap::is_empty)]
        entries: BTreeMap<String, i32>,
    }
    let entries: BTreeMap<String, i32> = (0..60_000).map(|i| (i.to_string(), i)).collect();
    let start = std::time::Instant::now();
    let value = to_value(&Large { entries }).unwrap();
    assert_eq!(value.as_compound().unwrap().len(), 60_000);
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}

#[test]
fn skipped_flattened_fields_are_not_decoded() {
    #[derive(Facet, Debug, PartialEq)]
    struct Skipped {
        #[facet(flatten, skip, default = Inner { x: 9, y: None })]
        inner: Inner,
        #[facet(flatten, skip_deserializing)]
        extra: Option<Inner>,
        #[facet(flatten)]
        rest: BTreeMap<String, i32>,
    }
    let doc: Value = compound! { "x" => 1, "y" => 2 }.into();
    let expected = Skipped {
        inner: Inner { x: 9, y: None },
        extra: None,
        rest: [("x".into(), 1), ("y".into(), 2)].into(),
    };
    let bytes = nbt::to_vec(&doc, Encoding::LittleEndian).unwrap();
    assert_eq!(
        nbt::facet::from_slice::<Skipped>(&bytes, Encoding::LittleEndian).unwrap(),
        expected
    );
    assert_eq!(from_value::<Skipped>(doc).unwrap(), expected);
}

#[test]
fn a_skipped_flattened_field_does_not_make_its_keys_known() {
    #[derive(Facet, Debug)]
    struct Middle {
        #[facet(flatten, skip)]
        inner: Option<Inner>,
    }
    #[derive(Facet, Debug)]
    #[facet(deny_unknown_fields)]
    struct Denied {
        #[facet(flatten)]
        middle: Middle,
    }
    let doc: Value = compound! { "y" => 2 }.into();
    let err = from_value::<Denied>(doc).unwrap_err();
    assert!(
        matches!(err.kind(), ErrorKind::UnknownField { field, .. } if field == "y"),
        "{err}"
    );
}
