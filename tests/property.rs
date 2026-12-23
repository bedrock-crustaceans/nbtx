use bstr::BString;
use nbt::{Compound, Encoding, List, Value, from_reader, to_vec};
use proptest::prelude::*;
use proptest::strategy::Union;

const ENCODINGS: [Encoding; 4] = [
    Encoding::BigEndian,
    Encoding::LittleEndian,
    Encoding::NetworkLittleEndian,
    Encoding::NetworkBigEndian,
];

fn arb_utf8_string(max: usize) -> impl Strategy<Value = String> {
    proptest::collection::vec(any::<char>(), 0..max).prop_map(|cs| cs.into_iter().collect())
}

fn arb_raw_string(max: usize) -> impl Strategy<Value = BString> {
    proptest::collection::vec(any::<u8>(), 0..max).prop_map(|mut bytes| {
        if std::str::from_utf8(&bytes).is_err() {
            bytes.push(0xFF);
        }
        BString::from(bytes)
    })
}

fn arb_key(utf8: bool) -> BoxedStrategy<BString> {
    if utf8 {
        arb_utf8_string(6).prop_map(BString::from).boxed()
    } else {
        arb_raw_string(6).boxed()
    }
}

fn arb_leaf(utf8: bool) -> BoxedStrategy<Value> {
    let string = if utf8 {
        arb_utf8_string(8)
            .prop_map(|s| Value::String(BString::from(s)))
            .boxed()
    } else {
        arb_raw_string(8).prop_map(Value::String).boxed()
    };
    prop_oneof![
        any::<i8>().prop_map(Value::Byte),
        any::<i16>().prop_map(Value::Short),
        any::<i32>().prop_map(Value::Int),
        any::<i64>().prop_map(Value::Long),
        any::<u32>().prop_map(|b| Value::Float(f32::from_bits(b))),
        any::<u64>().prop_map(|b| Value::Double(f64::from_bits(b))),
        proptest::collection::vec(any::<u8>(), 0..12).prop_map(Value::ByteArray),
        string,
        proptest::collection::vec(any::<i32>(), 0..6).prop_map(Value::IntArray),
        proptest::collection::vec(any::<i64>(), 0..6).prop_map(Value::LongArray),
    ]
    .boxed()
}

fn as_list(v: Value) -> List {
    match v {
        Value::List(list) => list,
        other => List::try_from(vec![other]).expect("one element is homogeneous"),
    }
}

fn as_compound(v: Value) -> Compound {
    match v {
        Value::Compound(map) => map,
        other => Compound::from_iter([(BString::from("v"), other)]),
    }
}

fn arb_list(utf8: bool, inner: BoxedStrategy<Value>) -> BoxedStrategy<List> {
    use proptest::collection::vec;
    let string = if utf8 {
        vec(arb_utf8_string(8).prop_map(BString::from), 0..4)
            .prop_map(List::String)
            .boxed()
    } else {
        vec(arb_raw_string(8), 0..4).prop_map(List::String).boxed()
    };
    Union::new(vec![
        Just(List::End).boxed(),
        vec(any::<i8>(), 0..4).prop_map(List::Byte).boxed(),
        vec(any::<i16>(), 0..4).prop_map(List::Short).boxed(),
        vec(any::<i32>(), 0..4).prop_map(List::Int).boxed(),
        vec(any::<i64>(), 0..4).prop_map(List::Long).boxed(),
        vec(any::<u32>(), 0..4)
            .prop_map(|bits| List::Float(bits.into_iter().map(f32::from_bits).collect()))
            .boxed(),
        vec(any::<u64>(), 0..4)
            .prop_map(|bits| List::Double(bits.into_iter().map(f64::from_bits).collect()))
            .boxed(),
        vec(vec(any::<u8>(), 0..6), 0..3)
            .prop_map(List::ByteArray)
            .boxed(),
        string,
        vec(inner.clone(), 0..3)
            .prop_map(|items| List::List(items.into_iter().map(as_list).collect()))
            .boxed(),
        vec(inner, 0..3)
            .prop_map(|items| List::Compound(items.into_iter().map(as_compound).collect()))
            .boxed(),
        vec(vec(any::<i32>(), 0..4), 0..3)
            .prop_map(List::IntArray)
            .boxed(),
        vec(vec(any::<i64>(), 0..4), 0..3)
            .prop_map(List::LongArray)
            .boxed(),
    ])
    .boxed()
}

fn arb_value(utf8: bool) -> BoxedStrategy<Value> {
    arb_leaf(utf8)
        .prop_recursive(4, 40, 4, move |inner| {
            prop_oneof![
                arb_list(utf8, inner.clone()).prop_map(Value::List),
                proptest::collection::vec((arb_key(utf8), inner), 0..4)
                    .prop_map(|entries| Value::Compound(entries.into_iter().collect::<Compound>())),
            ]
        })
        .boxed()
}

#[cfg(feature = "snbt")]
fn vanilla_str(s: BString) -> BString {
    BString::from(s.to_string())
}

#[cfg(feature = "snbt")]
fn vanilla_compound(c: Compound) -> Compound {
    c.into_iter()
        .map(|(k, v)| {
            let k = if k.is_empty() {
                BString::from("_")
            } else {
                vanilla_str(k.into())
            };
            (k, vanilla(v))
        })
        .collect()
}

#[cfg(feature = "snbt")]
fn vanilla_list(list: List) -> List {
    let finite32 = |v: f32| if v.is_finite() { v } else { 0.0 };
    let finite64 = |v: f64| if v.is_finite() { v } else { 0.0 };
    match list {
        List::Float(items) => List::Float(items.into_iter().map(finite32).collect()),
        List::Double(items) => List::Double(items.into_iter().map(finite64).collect()),
        List::String(items) => List::String(items.into_iter().map(vanilla_str).collect()),
        List::List(items) => List::List(items.into_iter().map(vanilla_list).collect()),
        List::Compound(items) => List::Compound(items.into_iter().map(vanilla_compound).collect()),
        other => other,
    }
}

#[cfg(feature = "snbt")]
fn vanilla(v: Value) -> Value {
    match v {
        Value::Float(f) if !f.is_finite() => Value::Float(0.0),
        Value::Double(f) if !f.is_finite() => Value::Double(0.0),
        Value::String(s) => Value::String(vanilla_str(s)),
        Value::List(list) => Value::List(vanilla_list(list)),
        Value::Compound(c) => Value::Compound(vanilla_compound(c)),
        other => other,
    }
}

fn bit_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Float(x), Value::Float(y)) => x.to_bits() == y.to_bits(),
        (Value::Double(x), Value::Double(y)) => x.to_bits() == y.to_bits(),
        (Value::List(x), Value::List(y)) => list_bit_eq(x, y),
        (Value::Compound(x), Value::Compound(y)) => compound_bit_eq(x, y),
        _ => a == b,
    }
}

fn list_bit_eq(a: &List, b: &List) -> bool {
    match (a, b) {
        (List::Float(x), List::Float(y)) => {
            x.len() == y.len() && std::iter::zip(x, y).all(|(p, q)| p.to_bits() == q.to_bits())
        }
        (List::Double(x), List::Double(y)) => {
            x.len() == y.len() && std::iter::zip(x, y).all(|(p, q)| p.to_bits() == q.to_bits())
        }
        (List::List(x), List::List(y)) => {
            x.len() == y.len() && std::iter::zip(x, y).all(|(p, q)| list_bit_eq(p, q))
        }
        (List::Compound(x), List::Compound(y)) => {
            x.len() == y.len() && std::iter::zip(x, y).all(|(p, q)| compound_bit_eq(p, q))
        }
        _ => a == b,
    }
}

fn compound_bit_eq(a: &Compound, b: &Compound) -> bool {
    a.len() == b.len()
        && std::iter::zip(a, b).all(|((ka, va), (kb, vb))| ka == kb && bit_eq(va, vb))
}

#[cfg(feature = "snbt")]
fn nan_or_bits_eq<T: Copy + PartialEq>(nan: [bool; 2], negative: [bool; 2], bits: [T; 2]) -> bool {
    match nan {
        [true, true] => negative[0] == negative[1],
        [false, false] => bits[0] == bits[1],
        _ => false,
    }
}

#[cfg(feature = "snbt")]
fn f32_snbt_eq(p: f32, q: f32) -> bool {
    nan_or_bits_eq(
        [p.is_nan(), q.is_nan()],
        [p.is_sign_negative(), q.is_sign_negative()],
        [p.to_bits(), q.to_bits()],
    )
}

#[cfg(feature = "snbt")]
fn f64_snbt_eq(p: f64, q: f64) -> bool {
    nan_or_bits_eq(
        [p.is_nan(), q.is_nan()],
        [p.is_sign_negative(), q.is_sign_negative()],
        [p.to_bits(), q.to_bits()],
    )
}

#[cfg(feature = "snbt")]
fn snbt_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Float(x), Value::Float(y)) => f32_snbt_eq(*x, *y),
        (Value::Double(x), Value::Double(y)) => f64_snbt_eq(*x, *y),
        (Value::List(x), Value::List(y)) => list_snbt_eq(x, y),
        (Value::Compound(x), Value::Compound(y)) => compound_snbt_eq(x, y),
        _ => bit_eq(a, b),
    }
}

#[cfg(feature = "snbt")]
fn list_snbt_eq(a: &List, b: &List) -> bool {
    if a.is_empty() && b.is_empty() {
        return true;
    }
    match (a, b) {
        (List::Float(x), List::Float(y)) => {
            x.len() == y.len() && std::iter::zip(x, y).all(|(p, q)| f32_snbt_eq(*p, *q))
        }
        (List::Double(x), List::Double(y)) => {
            x.len() == y.len() && std::iter::zip(x, y).all(|(p, q)| f64_snbt_eq(*p, *q))
        }
        (List::List(x), List::List(y)) => {
            x.len() == y.len() && std::iter::zip(x, y).all(|(p, q)| list_snbt_eq(p, q))
        }
        (List::Compound(x), List::Compound(y)) => {
            x.len() == y.len() && std::iter::zip(x, y).all(|(p, q)| compound_snbt_eq(p, q))
        }
        _ => list_bit_eq(a, b),
    }
}

#[cfg(feature = "snbt")]
fn compound_snbt_eq(a: &Compound, b: &Compound) -> bool {
    a.len() == b.len()
        && std::iter::zip(a, b).all(|((ka, va), (kb, vb))| ka == kb && snbt_eq(va, vb))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    #[test]
    fn any_value_roundtrips_in_every_variant(v in arb_value(false)) {
        let be = to_vec(&v, Encoding::BigEndian).unwrap();
        prop_assert!(bit_eq(&from_reader::<Value>(&mut be.as_slice(), Encoding::BigEndian).unwrap(), &v));

        let le = to_vec(&v, Encoding::LittleEndian).unwrap();
        prop_assert!(bit_eq(&from_reader::<Value>(&mut le.as_slice(), Encoding::LittleEndian).unwrap(), &v));

        let var = to_vec(&v, Encoding::NetworkLittleEndian).unwrap();
        prop_assert!(bit_eq(&from_reader::<Value>(&mut var.as_slice(), Encoding::NetworkLittleEndian).unwrap(), &v));
    }

    #[test]
    fn encoding_is_a_byte_level_fixpoint(v in arb_value(false)) {
        for encoding in ENCODINGS {
            let bytes = to_vec(&v, encoding).unwrap();
            let back: Value = from_reader(&mut bytes.as_slice(), encoding).unwrap();
            prop_assert_eq!(to_vec(&back, encoding).unwrap(), bytes);
        }
    }

    #[test]
    fn all_three_variants_decode_to_the_same_value(v in arb_value(false)) {
        let be: Value = from_reader(&mut to_vec(&v, Encoding::BigEndian).unwrap().as_slice(), Encoding::BigEndian).unwrap();
        let le: Value = from_reader(&mut to_vec(&v, Encoding::LittleEndian).unwrap().as_slice(), Encoding::LittleEndian).unwrap();
        let var: Value = from_reader(&mut to_vec(&v, Encoding::NetworkLittleEndian).unwrap().as_slice(), Encoding::NetworkLittleEndian).unwrap();
        prop_assert!(bit_eq(&be, &le));
        prop_assert!(bit_eq(&le, &var));
    }

    #[test]
    fn transcoding_between_variants_is_lossless(v in arb_value(false)) {
        let be = to_vec(&v, Encoding::BigEndian).unwrap();
        let via_le: Value = from_reader(&mut be.as_slice(), Encoding::BigEndian).unwrap();
        let le = to_vec(&via_le, Encoding::LittleEndian).unwrap();
        let via_var: Value = from_reader(&mut le.as_slice(), Encoding::LittleEndian).unwrap();
        let var = to_vec(&via_var, Encoding::NetworkLittleEndian).unwrap();
        let back: Value = from_reader(&mut var.as_slice(), Encoding::NetworkLittleEndian).unwrap();
        prop_assert_eq!(to_vec(&back, Encoding::BigEndian).unwrap(), be);
    }

    #[test]
    fn every_truncation_of_any_document_errors(v in arb_value(false)) {
        let bytes = to_vec(&v, Encoding::BigEndian).unwrap();
        for cut in 0..bytes.len() {
            prop_assert!(
                from_reader::<Value>(&mut &bytes[..cut], Encoding::BigEndian).is_err(),
                "truncation at {} of {} must error", cut, bytes.len()
            );
        }
    }

    #[test]
    fn single_bit_corruption_never_panics(v in arb_value(false), seed in any::<u16>()) {
        let mut bytes = to_vec(&v, Encoding::BigEndian).unwrap();
        if bytes.is_empty() {
            return Ok(());
        }
        let idx = seed as usize % bytes.len();
        bytes[idx] ^= 1 << (seed as usize / 8 % 8);
        let _ = from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian);
        let _ = from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian);
        let _ = from_reader::<Value>(&mut bytes.as_slice(), Encoding::NetworkLittleEndian);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1024, ..ProptestConfig::default() })]

    #[test]
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..96)) {
        let _ = from_reader::<Value>(&mut bytes.as_slice(), Encoding::BigEndian);
        let _ = from_reader::<Value>(&mut bytes.as_slice(), Encoding::LittleEndian);
        let _ = from_reader::<Value>(&mut bytes.as_slice(), Encoding::NetworkLittleEndian);
    }

    #[cfg(feature = "facet")]
    #[test]
    fn arbitrary_bytes_never_panic_for_a_derived_struct(
        bytes in proptest::collection::vec(any::<u8>(), 0..96)
    ) {
        #[derive(facet::Facet, Debug)]
        struct S {
            a: i32,
            b: Option<String>,
            c: Vec<i64>,
        }
        let _ = nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::BigEndian);
        let _ = nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::LittleEndian);
        let _ = nbt::facet::from_reader::<S>(&mut bytes.as_slice(), Encoding::NetworkLittleEndian);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    #[cfg(feature = "facet")]
    #[test]
    fn any_derived_struct_roundtrips(
        b in any::<i8>(),
        s in any::<i16>(),
        i in any::<i32>(),
        l in any::<i64>(),
        f in any::<u32>(),
        d in any::<u64>(),
        text in arb_utf8_string(10),
        bytes in proptest::collection::vec(any::<u8>(), 0..10),
        ints in proptest::collection::vec(any::<i32>(), 0..6),
        opt in proptest::option::of(any::<i64>()),
    ) {
        #[derive(facet::Facet, Debug)]
        struct S {
            b: i8,
            s: i16,
            i: i32,
            l: i64,
            f: f32,
            d: f64,
            text: String,
            bytes: Vec<u8>,
            ints: Vec<i32>,
            opt: Option<i64>,
        }
        let v = S {
            b, s, i, l,
            f: f32::from_bits(f),
            d: f64::from_bits(d),
            text, bytes, ints, opt,
        };
        for encoding in ENCODINGS {
            let enc = nbt::facet::to_vec(&v, encoding).unwrap();
            let back: S = nbt::facet::from_reader(&mut enc.as_slice(), encoding).unwrap();
            prop_assert_eq!(back.b, v.b);
            prop_assert_eq!(back.s, v.s);
            prop_assert_eq!(back.i, v.i);
            prop_assert_eq!(back.l, v.l);
            prop_assert_eq!(back.f.to_bits(), v.f.to_bits());
            prop_assert_eq!(back.d.to_bits(), v.d.to_bits());
            prop_assert_eq!(&back.text, &v.text);
            prop_assert_eq!(&back.bytes, &v.bytes);
            prop_assert_eq!(&back.ints, &v.ints);
            prop_assert_eq!(back.opt, v.opt);
            prop_assert_eq!(nbt::facet::to_vec(&back, encoding).unwrap(), enc);
        }
    }

    #[test]
    fn compound_key_order_survives_any_key_set(
        keys in proptest::collection::vec(arb_utf8_string(5), 0..12)
    ) {
        let mut map = Compound::new();
        for (i, k) in keys.iter().enumerate() {
            map.insert(BString::from(k.as_str()), Value::Int(i as i32));
        }
        let original: Vec<BString> = map.keys().cloned().map(BString::from).collect();
        let doc = Value::Compound(map);
        let bytes = to_vec(&doc, Encoding::BigEndian).unwrap();
        let back: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
        let got: Vec<BString> = back.as_compound().unwrap().keys().cloned().map(BString::from).collect();
        prop_assert_eq!(got, original);
    }
}

#[cfg(feature = "snbt")]
proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    #[test]
    fn any_value_roundtrips_through_snbt(v in arb_value(false).prop_map(vanilla)) {
        for text in [nbt::snbt::to_string(&v).unwrap(), nbt::snbt::to_string_pretty(&v).unwrap()] {
            let back: Value = nbt::snbt::from_str(&text)
                .unwrap_or_else(|e| panic!("failed to re-parse {text:?}: {e}"));
            prop_assert!(snbt_eq(&back, &v), "{:?} != {:?} (via {})", back, v, text);
        }
    }

    #[test]
    fn snbt_rendering_is_a_text_level_fixpoint(v in arb_value(false).prop_map(vanilla)) {
        let text = nbt::snbt::to_string(&v).unwrap();
        let back: Value = nbt::snbt::from_str(&text).unwrap();
        prop_assert_eq!(nbt::snbt::to_string(&back).unwrap(), text);
    }

    #[test]
    fn the_binary_and_textual_codecs_agree(v in arb_value(false).prop_map(vanilla)) {
        let via_binary: Value =
            from_reader(&mut to_vec(&v, Encoding::BigEndian).unwrap().as_slice(), Encoding::BigEndian).unwrap();
        let via_snbt: Value = nbt::snbt::from_str(&nbt::snbt::to_string(&v).unwrap()).unwrap();
        prop_assert!(snbt_eq(&via_binary, &via_snbt));
    }

    #[test]
    fn display_never_fails_and_to_string_refuses_only_what_vanilla_cannot_read(
        v in arb_value(false)
    ) {
        use std::fmt::Write;
        let mut shown = String::new();
        let compact = write!(shown, "{}", v);
        let pretty = write!(shown, "{:#}", v);
        prop_assert!(compact.is_ok() && pretty.is_ok());
        let representable = vanilla(v.clone()) == v;
        match nbt::snbt::to_string(&v) {
            Ok(text) => prop_assert_eq!(text, v.to_string()),
            Err(e) => {
                prop_assert!(matches!(e.kind(), nbt::ErrorKind::NotSnbt { .. }), "{}", e);
                prop_assert!(!representable);
            }
        }
    }

    #[test]
    fn arbitrary_text_never_panics_the_snbt_parser(text in arb_utf8_string(40)) {
        let _: Result<Value, _> = nbt::snbt::from_str(&text);
    }
}
