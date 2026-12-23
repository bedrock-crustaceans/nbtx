#![cfg(feature = "snbt")]

use nbt::{Compound, ErrorKind, List, Tag, Value, compound, snbt};

fn parse(text: &str) -> Value {
    snbt::from_str(text).unwrap_or_else(|e| panic!("{text:?} should parse: {e}"))
}

fn kind(text: &str) -> ErrorKind {
    snbt::from_str::<Value>(text)
        .map(|v| panic!("{text:?} should fail, parsed {v:?}"))
        .unwrap_or_else(nbt::Error::into_kind)
}

fn invalid_number(text: &str) -> &'static str {
    match kind(text) {
        ErrorKind::InvalidNumber { reason, .. } => reason,
        other => panic!("{text:?}: expected InvalidNumber, got {other:?}"),
    }
}

#[test]
fn integer_suffixes_pick_the_tag() {
    assert_eq!(parse("1b"), Value::Byte(1));
    assert_eq!(parse("1B"), Value::Byte(1));
    assert_eq!(parse("1s"), Value::Short(1));
    assert_eq!(parse("1i"), Value::Int(1));
    assert_eq!(parse("1"), Value::Int(1));
    assert_eq!(parse("1l"), Value::Long(1));
    assert_eq!(parse("1L"), Value::Long(1));
    assert_eq!(parse("-128b"), Value::Byte(-128));
    assert_eq!(parse("+5s"), Value::Short(5));
    assert_eq!(parse("-9223372036854775808L"), Value::Long(i64::MIN));
}

#[test]
fn signedness_prefixes_reinterpret_the_range() {
    assert_eq!(parse("255ub"), Value::Byte(-1));
    assert_eq!(parse("65535us"), Value::Short(-1));
    assert_eq!(parse("4294967295ui"), Value::Int(-1));
    assert_eq!(parse("18446744073709551615ul"), Value::Long(-1));
    assert_eq!(parse("-1sb"), Value::Byte(-1));
    assert_eq!(parse("127SB"), Value::Byte(127));
    assert_eq!(invalid_number("256ub"), "out of range for Byte");
    assert_eq!(invalid_number("128sb"), "out of range for Byte");
    assert_eq!(
        invalid_number("-1ub"),
        "unsigned numbers cannot be negative"
    );
    assert_eq!(invalid_number("82u"), "unknown suffix");
}

#[test]
fn hexadecimal_and_binary_default_to_unsigned() {
    assert_eq!(parse("0x10"), Value::Int(16));
    assert_eq!(parse("0XfF"), Value::Int(255));
    assert_eq!(parse("0xFFFFFFFF"), Value::Int(-1));
    assert_eq!(parse("0xFFub"), Value::Byte(-1));
    assert_eq!(parse("0x7Fsb"), Value::Byte(127));
    assert_eq!(parse("-0x10si"), Value::Int(-16));
    assert_eq!(parse("0x1b"), Value::Int(0x1b), "b is a hex digit");
    assert_eq!(parse("0x1Fs"), Value::Short(0x1f));
    assert_eq!(parse("0b101"), Value::Int(5));
    assert_eq!(parse("0b101b"), Value::Byte(5));
    assert_eq!(parse("0B1111_1111ub"), Value::Byte(-1));
    assert_eq!(parse("0b"), Value::Byte(0), "zero with a byte suffix");
    assert_eq!(invalid_number("0xFFsb"), "out of range for Byte");
    assert_eq!(invalid_number("0x100000000"), "out of range for Int");
    assert_eq!(
        invalid_number("-0x1"),
        "unsigned numbers cannot be negative"
    );
    assert_eq!(invalid_number("0x"), "missing digits");
    assert_eq!(invalid_number("0xG"), "missing digits");
    assert_eq!(
        invalid_number("0b1f"),
        "hexadecimal and binary numbers must be integers"
    );
}

#[test]
fn underscores_sit_between_digits() {
    assert_eq!(parse("1_000"), Value::Int(1000));
    assert_eq!(parse("1__0b"), Value::Byte(10));
    assert_eq!(parse("1_0.2_5e1_0"), Value::Double(10.25e10));
    assert_eq!(parse("0xFF_FF"), Value::Int(0xffff));
    for bad in ["1_", "1_b", "0x_1", "1._5", "1.5_", "1e_5", "1e5_"] {
        assert_eq!(
            invalid_number(bad),
            "underscores must sit between digits",
            "{bad}"
        );
    }
}

#[test]
fn decimal_integers_cannot_have_leading_zeros() {
    assert_eq!(parse("0"), Value::Int(0));
    assert_eq!(parse("-0"), Value::Int(0));
    assert_eq!(
        invalid_number("007"),
        "decimal integers cannot start with 0"
    );
    assert_eq!(parse("00.5"), Value::Double(0.5));
}

#[test]
fn unsuffixed_integers_out_of_int_range_are_errors() {
    assert_eq!(parse("2147483647"), Value::Int(i32::MAX));
    assert_eq!(parse("-2147483648"), Value::Int(i32::MIN));
    assert_eq!(invalid_number("2147483648"), "out of range for Int");
    assert_eq!(invalid_number("99999999999999999999L"), "out of range");
}

#[test]
fn floats_take_their_tag_from_suffix_fraction_or_exponent() {
    assert_eq!(parse("1.5"), Value::Double(1.5));
    assert_eq!(parse("1.5d"), Value::Double(1.5));
    assert_eq!(parse("1.5D"), Value::Double(1.5));
    assert_eq!(parse("1.5f"), Value::Float(1.5));
    assert_eq!(parse("1.5F"), Value::Float(1.5));
    assert_eq!(parse("3f"), Value::Float(3.0));
    assert_eq!(parse("3d"), Value::Double(3.0));
    assert_eq!(parse(".5"), Value::Double(0.5));
    assert_eq!(parse("5."), Value::Double(5.0));
    assert_eq!(parse("1e3"), Value::Double(1000.0));
    assert_eq!(parse("1E-3f"), Value::Float(1e-3));
    assert_eq!(parse("-2.5e+2"), Value::Double(-250.0));
    assert!(parse("-0d").as_double().unwrap().is_sign_negative());
    assert_eq!(parse("1e-400"), Value::Double(0.0));
}

#[test]
fn malformed_floats_are_errors() {
    assert_eq!(invalid_number("1e400"), "out of range for Double");
    assert_eq!(invalid_number("3.5e39f"), "out of range for Float");
    assert_eq!(
        invalid_number("1.5b"),
        "integer suffix on a fractional number"
    );
    assert_eq!(invalid_number("1.2.3"), "unknown suffix");
    assert_eq!(invalid_number("1e"), "unknown suffix");
    assert_eq!(invalid_number("."), "missing digits");
    assert_eq!(invalid_number("-"), "missing digits");
    assert_eq!(invalid_number("5z"), "unknown suffix");
    assert_eq!(invalid_number("1bs"), "unknown suffix");
}

#[test]
fn non_finite_floats_have_no_spelling() {
    for signed in [
        "+NaNd",
        "-NaNf",
        "-InfinityF",
        "+Infinityd",
        "-Infinityd",
        "-NaN",
    ] {
        assert!(
            matches!(kind(signed), ErrorKind::InvalidNumber { .. }),
            "{signed}"
        );
    }
    assert_eq!(
        parse("NaNd"),
        "NaNd",
        "vanilla reads unsigned spellings as strings"
    );
    assert_eq!(parse("NaNf"), "NaNf");
    assert_eq!(parse("Infinityd"), "Infinityd");
    assert_eq!(parse("{a:Infinityf}").get("a").unwrap(), "Infinityf");
    assert_eq!(invalid_number("+NaN"), "missing digits");
    assert_eq!(parse("NaN"), "NaN");
    assert_eq!(parse("Infinity"), "Infinity");
    assert_eq!(parse("nand"), "nand");
    assert_eq!(parse("infd"), "infd");
}

#[test]
fn booleans_are_bytes_in_any_case() {
    for text in ["true", "True", "TRUE", "tRuE", "bool(True)"] {
        assert_eq!(parse(text), Value::Byte(1), "{text}");
    }
    for text in ["false", "False", "FALSE", "bool(FALSE)"] {
        assert_eq!(parse(text), Value::Byte(0), "{text}");
    }
    assert_eq!(parse("\"True\""), "True");
    assert_eq!(parse("{True:1}"), Value::from(compound! { "True" => 1 }));
    assert_eq!(
        invalid_number("[B;True]"),
        "booleans are not allowed in arrays"
    );
}

#[test]
fn strings_that_look_like_booleans_are_quoted() {
    for text in ["true", "True", "TRUE", "false", "False", "FALSE"] {
        let value = Value::from(text);
        let written = snbt::to_string(&value).unwrap();
        assert_eq!(written, format!("\"{text}\""));
        assert_eq!(parse(&written), value);
    }
}

#[test]
fn unquoted_strings_use_the_vanilla_charset() {
    assert_eq!(parse("minecraft.stone_1+a-b"), "minecraft.stone_1+a-b");
    assert_eq!(parse("{a:b}"), Value::from(compound! { "a" => "b" }));
    assert!(matches!(
        kind("{id:minecraft:stone}"),
        ErrorKind::UnexpectedChar { found: ':', .. }
    ));
    assert!(matches!(
        kind("{a:b@c}"),
        ErrorKind::UnexpectedChar { found: '@', .. }
    ));
    assert!(matches!(
        kind("{a\u{a0}:1}"),
        ErrorKind::UnexpectedChar {
            found: '\u{a0}',
            ..
        }
    ));
    assert!(matches!(
        kind("{a:\u{e9}}"),
        ErrorKind::UnexpectedChar { .. }
    ));
}

#[test]
fn unquoted_strings_cannot_start_like_a_number() {
    for bad in ["1abc", "+abc", "-abc", ".abc", "1.2.3"] {
        assert!(
            matches!(kind(bad), ErrorKind::InvalidNumber { .. }),
            "{bad}"
        );
    }
}

#[test]
fn keys_may_start_with_digits_and_be_quoted_either_way() {
    let v = parse(r#"{0:1,'a b':2,"c'd":3}"#);
    let c = v.as_compound().unwrap();
    assert_eq!(c["0"], 1);
    assert_eq!(c["a b"], 2);
    assert_eq!(c["c'd"], 3);
    assert!(matches!(
        kind("{:1}"),
        ErrorKind::UnexpectedChar { found: ':', .. }
    ));
}

#[test]
fn both_quote_styles_read_the_same() {
    assert_eq!(parse("'a\"b'"), "a\"b");
    assert_eq!(parse("\"a'b\""), "a'b");
    assert_eq!(parse(r"'it\'s'"), "it's");
    assert_eq!(parse(r#""say \"hi\"""#), "say \"hi\"");
    assert_eq!(parse("'  padded  '"), "  padded  ");
    assert_eq!(parse("'line\nbreak'"), "line\nbreak");
}

#[test]
fn every_escape_decodes() {
    assert_eq!(
        parse(r#""\\ \' \" \b \f \n \r \s \t""#),
        "\\ ' \" \u{8} \u{c} \n \r   \t"
    );
    assert_eq!(parse(r#""\x41\xe9""#), "A\u{e9}");
    assert_eq!(parse(r#""\u0041\u00E9\u2603""#), "A\u{e9}\u{2603}");
    assert_eq!(parse(r#""\U0001F600""#), "\u{1f600}");
    assert_eq!(parse(r#""\uD83D\uDE00""#), "\u{1f600}");
}

#[test]
fn bad_escapes_are_errors() {
    for (text, escape) in [
        (r#""\q""#, r"\q"),
        (r#""\x4""#, r"\x4"),
        (r#""\u12G4""#, r"\u12"),
        (r#""\U00110000""#, r"\U00110000"),
        (r#""\uD800""#, r"\uD800"),
        (r#""\uDE00""#, r"\uDE00"),
        (r#""\uD83Dx""#, r"\uD83D"),
        (r#""\uD83D\u0041""#, r"\uD83D"),
        (r#""\N{SNOWMAN}""#, r"\N"),
        ("\"\\\u{e9}\"", "\\\u{e9}"),
    ] {
        match kind(text) {
            ErrorKind::InvalidEscape { escape: got, .. } => assert_eq!(got, escape, "{text}"),
            other => panic!("{text}: {other:?}"),
        }
    }
}

#[test]
fn empty_keys_are_errors_at_the_key() {
    for (text, at) in [
        (r#"{"":1}"#, 1),
        ("{a:1,'':2}", 5),
        (r#"{a:{"":{}}}"#, 4),
        (r#"[{"":2}]"#, 2),
    ] {
        let err = snbt::from_str::<Value>(text).unwrap_err();
        assert!(matches!(err.kind(), ErrorKind::EmptyKey), "{text}: {err}");
        assert_eq!(err.offset(), Some(at), "{text}");
        assert_eq!(
            err.to_string(),
            format!("empty compound key at offset {at}")
        );
    }
}

#[test]
fn lone_surrogate_escapes_are_errors() {
    for (text, escape) in [
        (r#""a\uDCFF""#, r"\uDCFF"),
        (r#""a\uDC80b""#, r"\uDC80"),
        (r#""\uDBFF""#, r"\uDBFF"),
        (r#""\uDFFF\uD800""#, r"\uDFFF"),
        (r#""\U0000DC80""#, r"\U0000DC80"),
    ] {
        match kind(text) {
            ErrorKind::InvalidEscape { escape: got, .. } => assert_eq!(got, escape, "{text}"),
            other => panic!("{text}: {other:?}"),
        }
    }
    assert_eq!(parse(r#""\uDBFF\uDFFF""#), "\u{10ffff}");
}

#[test]
fn whitespace_follows_java() {
    assert_eq!(
        parse("\t{\u{2003}a\u{3000}:\n1\r,\u{1c}b : 2 }\u{2028}"),
        Value::from(compound! { "a" => 1, "b" => 2 })
    );
    assert!(snbt::from_str::<Value>("[\u{a0}1]").is_err());
    assert!(snbt::from_str::<Value>("[\u{feff}1]").is_err());
}

#[test]
fn trailing_commas_are_allowed_once() {
    assert_eq!(parse("{a:1,}"), Value::from(compound! { "a" => 1 }));
    assert_eq!(parse("[1,2,]"), Value::List(List::Int(vec![1, 2])));
    assert_eq!(parse("[B;1b,]"), Value::ByteArray(vec![1]));
    assert_eq!(parse("bool(1,)"), Value::Byte(1));
    for bad in ["{,}", "[,]", "[1,,]", "{a:1,,}", "[B;,]"] {
        assert!(snbt::from_str::<Value>(bad).is_err(), "{bad}");
    }
}

#[test]
fn typed_arrays_accept_elements_no_wider_than_the_array() {
    assert_eq!(parse("[B; 1b, -2B, 3]"), Value::ByteArray(vec![1, 254, 3]));
    assert_eq!(parse("[B;255ub,0xFF]"), Value::ByteArray(vec![255, 255]));
    assert_eq!(
        parse("[I; 1b, -1s, 3, 4i]"),
        Value::IntArray(vec![1, -1, 3, 4])
    );
    assert_eq!(
        parse("[L; 1b, 2s, 3, 4L]"),
        Value::LongArray(vec![1, 2, 3, 4])
    );
    assert_eq!(
        parse("[L;5000000000]"),
        Value::LongArray(vec![5_000_000_000])
    );
    assert_eq!(parse("[I;]"), Value::IntArray(vec![]));
    assert_eq!(parse("[B; ]"), Value::ByteArray(vec![]));

    for (text, expected, found) in [
        ("[B;1s]", Tag::Byte, Tag::Short),
        ("[I;1L]", Tag::Int, Tag::Long),
        ("[I;1.5]", Tag::Int, Tag::Double),
        ("[L;1f]", Tag::Long, Tag::Float),
        ("[B;a]", Tag::Byte, Tag::String),
        ("[I;\"1\"]", Tag::Int, Tag::String),
    ] {
        match kind(text) {
            ErrorKind::UnexpectedType {
                expected: e,
                found: f,
                ..
            } => assert_eq!((e, f), (expected, found), "{text}"),
            other => panic!("{text}: {other:?}"),
        }
    }
    assert_eq!(invalid_number("[B;128]"), "out of range for Byte");
    assert_eq!(
        invalid_number("[B;true]"),
        "booleans are not allowed in arrays"
    );
    assert_eq!(invalid_number("[I;5z]"), "unknown suffix");
}

#[test]
fn typed_array_prefixes_are_exact() {
    assert!(snbt::from_str::<Value>("[ B;1b]").is_err());
    assert!(snbt::from_str::<Value>("[B ;1b]").is_err());
    assert!(snbt::from_str::<Value>("[b;1b]").is_err());
    assert_eq!(parse("[B]"), Value::List(List::String(vec!["B".into()])));
}

#[test]
fn mixed_lists_become_wrapped_compound_lists() {
    let wrapped = |v: Value| Compound::from_iter([("", v)]);
    assert_eq!(
        parse(r#"[1b, "abc", {a:1}]"#),
        Value::List(List::Compound(vec![
            wrapped(Value::Byte(1)),
            wrapped("abc".into()),
            compound! { "a" => 1 },
        ]))
    );
    assert_eq!(
        parse("[[1], [a]]"),
        Value::List(List::List(vec![
            List::Int(vec![1]),
            List::String(vec!["a".into()])
        ])),
        "a list of lists is not mixed"
    );
    assert_eq!(
        parse("[{a:1}, {b:2}]"),
        Value::List(List::Compound(vec![
            compound! { "a" => 1 },
            compound! { "b" => 2 }
        ])),
        "compounds alone are not mixed"
    );
}

#[test]
fn operations() {
    assert_eq!(parse("bool(true)"), Value::Byte(1));
    assert_eq!(parse("bool(0)"), Value::Byte(0));
    assert_eq!(parse("bool( 2.5d )"), Value::Byte(1));
    assert_eq!(parse("bool(0L)"), Value::Byte(0));
    assert_eq!(parse("bool(1b)"), Value::Byte(1));
    assert_eq!(parse("bool(1s)"), Value::Byte(1));
    assert_eq!(parse("bool(0s)"), Value::Byte(0));
    assert_eq!(parse("bool(0.5f)"), Value::Byte(1));
    assert_eq!(
        parse(r#"uuid("f81d4fae-7dec-11d0-a765-00a0c91e6bf6")"#),
        Value::IntArray(vec![
            0xf81d_4fae_u32.cast_signed(),
            0x7dec_11d0,
            0xa765_00a0_u32.cast_signed(),
            0xc91e_6bf6_u32.cast_signed()
        ])
    );
    assert_eq!(
        parse("uuid('1-2-3-4-5')"),
        Value::IntArray(vec![1, 0x0002_0003, 0x0004_0000, 5])
    );
    for (text, reason) in [
        ("bool(\"x\")", "expected a number or boolean"),
        ("uuid(\"nope\")", "malformed uuid"),
        ("uuid(\"1-2-3-4-5-6\")", "malformed uuid"),
        ("uuid(\"123456789-2-3-4-5\")", "malformed uuid"),
        ("uuid(1)", "expected one argument of the right type"),
        ("bool()", "expected one argument of the right type"),
        ("bool(1, 2)", "expected one argument of the right type"),
        ("frob(1)", "unknown operation"),
    ] {
        match kind(text) {
            ErrorKind::InvalidOperation { reason: got, .. } => assert_eq!(got, reason, "{text}"),
            other => panic!("{text}: {other:?}"),
        }
    }
    assert!(snbt::from_str::<Value>("bool(bool(1))").is_err());
    assert!(snbt::from_str::<Value>("bool({})").is_err());
}

#[test]
fn allowed_duplicate_keys_keep_the_last_value_at_the_first_position() {
    assert!(matches!(
        kind("{a:1,b:2,a:3}"),
        ErrorKind::DuplicateKey { .. }
    ));
    let options = nbt::DecodeOptions::new().with_allow_duplicate_keys(true);
    let v: Value = snbt::from_str_with("{a:1,b:2,a:3}", &options).unwrap();
    let entries: Vec<_> = v.as_compound().unwrap().iter().collect();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].0, "a");
    assert_eq!(*entries[0].1, 3);
}

#[test]
fn any_value_is_a_root() {
    assert_eq!(parse("  5b  "), Value::Byte(5));
    assert_eq!(parse("'x'"), "x");
    assert_eq!(parse("[]"), Value::List(List::End));
    assert_eq!(parse("{}"), Value::Compound(Compound::new()));
}

#[test]
fn structural_errors_report_what_was_expected_and_where() {
    for (text, found, expected, offset) in [
        ("{a 1}", '1', "`:`", 3),
        ("{a:1 b:2}", 'b', "`,` or `}`", 5),
        ("[1 2]", '2', "`,` or `]`", 3),
        ("{,}", ',', "a key", 1),
        ("[,]", ',', "a value", 1),
        ("}", '}', "a value", 0),
    ] {
        let err = snbt::from_str::<Value>(text).unwrap_err();
        assert_eq!(err.offset(), Some(offset), "{text}");
        match err.into_kind() {
            ErrorKind::UnexpectedChar {
                found: f,
                expected: e,
                ..
            } => assert_eq!((f, e), (found, expected), "{text}"),
            other => panic!("{text}: {other:?}"),
        }
    }
}

#[test]
fn truncated_input_is_unexpected_eof() {
    for text in [
        "", "  ", "{", "{a", "{a:", "{a:1", "[1,", "\"abc", "'a\\", "[B;1", "bool(",
    ] {
        let kind = kind(text);
        assert!(
            matches!(kind, ErrorKind::UnexpectedEof),
            "{text:?}: {kind:?}"
        );
    }
}

#[test]
fn trailing_input_is_rejected() {
    for (text, offset) in [("{a:1} x", 6), ("1 2", 2), ("{a:1}}", 5), ("[]]", 2)] {
        let err = snbt::from_str::<Value>(text).unwrap_err();
        assert!(matches!(err.kind(), ErrorKind::TrailingData), "{text}");
        assert_eq!(err.offset(), Some(offset), "{text}");
    }
    assert_eq!(parse("{a:1} \n\t"), Value::from(compound! { "a" => 1 }));
}

#[test]
fn number_errors_point_at_the_literal() {
    let err = snbt::from_str::<Value>("{a: 128b}").unwrap_err();
    assert_eq!(err.offset(), Some(4));
    assert_eq!(
        err.to_string(),
        "invalid number `128b`: out of range for Byte at offset 4"
    );
}
