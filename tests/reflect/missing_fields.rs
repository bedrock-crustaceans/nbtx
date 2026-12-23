use std::sync::atomic::{AtomicIsize, Ordering};

use facet::Facet;
use nbt::facet::from_value;
use nbt::{Compound, DecodeOptions, Encoding, ErrorKind, Value, compound};
use serde::Deserialize;

fn decode<T: Facet<'static>>(doc: &Value) -> Result<T, nbt::Error> {
    let encoding = Encoding::LittleEndian;
    let bytes = nbt::to_vec(doc, encoding).unwrap();
    let last_wins = DecodeOptions::new().with_allow_duplicate_keys(true);
    let results = [
        from_value::<T>(doc.clone()),
        nbt::facet::from_slice(&bytes, encoding),
        nbt::facet::from_slice_with(&bytes, encoding, &last_wins),
    ];
    let messages: Vec<_> = results
        .iter()
        .map(|r| r.as_ref().err().map(|e| format!("{:?}", e.kind())))
        .collect();
    assert_eq!(messages[0], messages[1]);
    assert_eq!(messages[0], messages[2]);
    results.into_iter().next_back().unwrap()
}

fn missing<T: Facet<'static>>(doc: &Value) -> (&'static str, &'static str) {
    let Err(err) = decode::<T>(doc) else {
        panic!("a missing field was accepted");
    };
    match err.into_kind() {
        ErrorKind::MissingField {
            field,
            container: Some(container),
            ..
        } => (field, container),
        other => panic!("expected MissingField, got {other:?}"),
    }
}

#[derive(Facet, Deserialize, Debug, Default, PartialEq)]
struct Derived {
    x: i32,
    name: String,
    note: Option<String>,
}

#[test]
fn a_default_impl_does_not_make_fields_optional() {
    let empty = Value::from(Compound::new());
    assert_eq!(missing::<Derived>(&empty), ("x", "Derived"));
    assert_eq!(
        missing::<Derived>(&compound! { "x" => 1 }.into()),
        ("name", "Derived")
    );
    for doc in [empty, compound! { "x" => 1 }.into()] {
        assert!(nbt::serde::from_value::<Derived>(doc).is_err());
    }
}

#[test]
fn a_default_impl_does_not_make_nested_or_flattened_fields_optional() {
    #[derive(Facet, Debug)]
    struct Outer {
        #[facet(flatten)]
        flat: Derived,
        items: Vec<Derived>,
    }
    let item = || compound! { "x" => 1, "name" => "a" };
    let doc = compound! { "x" => 1, "items" => vec![item()] };
    assert_eq!(missing::<Outer>(&doc.into()), ("name", "Derived"));
    let doc = compound! {
        "x" => 1, "name" => "a", "items" => vec![item(), compound! { "x" => 1 }],
    };
    assert_eq!(missing::<Outer>(&doc.into()), ("name", "Derived"));
}

#[test]
fn a_missing_option_is_none_whatever_the_default_impl_says() {
    #[derive(Facet, Deserialize, Debug, PartialEq)]
    struct Custom {
        a: Option<i32>,
        #[facet(default)]
        #[serde(default)]
        b: i32,
    }
    impl Default for Custom {
        fn default() -> Self {
            Custom { a: Some(1), b: 2 }
        }
    }
    let doc = Value::from(Compound::new());
    let expected = Custom { a: None, b: 0 };
    assert_eq!(decode::<Custom>(&doc).unwrap(), expected);
    assert_eq!(nbt::serde::from_value::<Custom>(doc).unwrap(), expected);
}

#[test]
fn explicit_defaults_and_skipped_fields_may_be_missing() {
    #[derive(Facet, Debug, Default, PartialEq)]
    #[facet(default)]
    struct Container {
        x: i32,
        name: String,
    }
    #[derive(Facet, Debug, PartialEq)]
    struct Fields {
        #[facet(default = 7)]
        x: i32,
        #[facet(default)]
        name: String,
        #[facet(skip)]
        cache: Vec<i32>,
        #[facet(skip_deserializing)]
        written: i32,
        #[facet(flatten, default = Derived { x: 5, name: "d".into(), note: None })]
        derived: Derived,
        container: Container,
    }
    let doc = compound! { "container" => compound! { "x" => 3 } };
    assert_eq!(
        decode::<Fields>(&doc.into()).unwrap(),
        Fields {
            x: 7,
            name: String::new(),
            cache: Vec::new(),
            written: 0,
            derived: Derived {
                x: 5,
                name: "d".into(),
                note: None,
            },
            container: Container {
                x: 3,
                name: String::new(),
            },
        }
    );
}

#[test]
fn field_defaults_apply_over_the_struct_default() {
    static LIVE: AtomicIsize = AtomicIsize::new(0);

    #[derive(Facet, Debug, PartialEq)]
    struct Counted(String);
    impl Counted {
        fn new(name: &str) -> Self {
            LIVE.fetch_add(1, Ordering::Relaxed);
            Counted(name.into())
        }
    }
    impl Drop for Counted {
        fn drop(&mut self) {
            LIVE.fetch_sub(1, Ordering::Relaxed);
        }
    }

    #[derive(Facet, Debug, PartialEq)]
    #[facet(default)]
    struct Stats {
        #[facet(skip, default = Counted::new("field"))]
        both: Counted,
        #[facet(skip)]
        inherited: Counted,
        #[facet(default = 7)]
        hp: i32,
        xp: i32,
    }
    impl Default for Stats {
        fn default() -> Self {
            Stats {
                both: Counted::new("struct"),
                inherited: Counted::new("struct"),
                hp: 20,
                xp: 5,
            }
        }
    }

    #[derive(Facet, Debug)]
    struct Outer {
        stats: Vec<Stats>,
    }

    let doc = compound! { "stats" => vec![compound! {}, compound! {}] };
    let outer: Outer = decode(&doc.into()).unwrap();
    assert_eq!(outer.stats.len(), 2);
    for stats in &outer.stats {
        assert_eq!(stats.both.0, "field");
        assert_eq!(stats.inherited.0, "struct");
        assert_eq!((stats.hp, stats.xp), (7, 5));
    }
    assert_eq!(LIVE.load(Ordering::Relaxed), 4);
    drop(outer);
    assert_eq!(LIVE.load(Ordering::Relaxed), 0);
}

#[test]
fn a_struct_default_is_only_used_when_no_field_is_present() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(default)]
    struct Stats {
        hp: i32,
        #[facet(default = 5)]
        xp: i32,
        name: Option<String>,
        items: Vec<i32>,
    }
    impl Default for Stats {
        fn default() -> Self {
            Stats {
                hp: 20,
                xp: 5,
                name: Some("a".into()),
                items: vec![1, 2],
            }
        }
    }
    let unknown_only = compound! { "other" => 1 };
    for doc in [compound! {}, unknown_only] {
        assert_eq!(decode::<Stats>(&doc.into()).unwrap(), Stats::default());
    }
    assert_eq!(
        decode::<Stats>(&compound! { "items" => vec![3] }.into()).unwrap(),
        Stats {
            hp: 0,
            xp: 5,
            name: None,
            items: vec![3],
        }
    );
}
