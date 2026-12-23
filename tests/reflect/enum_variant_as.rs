use facet::Facet;
use nbt::facet::{from_value, to_value};
use nbt::{Encoding, ErrorKind, Value};

#[derive(Facet, Debug, Clone, PartialEq)]
#[facet(nbt::variant_as(str))]
#[repr(u8)]
enum ModeStr {
    Survival,
    #[facet(rename = "creative")]
    Creative,
}

#[derive(Facet, Debug, Clone, PartialEq)]
#[facet(nbt::variant_as(u8))]
#[repr(u8)]
enum ModeU8 {
    Low = 1,
    High = 200,
}

#[derive(Facet, Debug, Clone, PartialEq)]
#[facet(nbt::variant_as(i8))]
#[repr(i8)]
enum ModeI8 {
    Low = 1,
    High = -100,
}

#[derive(Facet, Debug, Clone, PartialEq)]
#[facet(nbt::variant_as(u16))]
#[repr(u16)]
enum ModeU16 {
    Low = 1,
    High = 40_000,
}

#[derive(Facet, Debug, Clone, PartialEq)]
#[facet(nbt::variant_as(i16))]
#[repr(i16)]
enum ModeI16 {
    Low = 1,
    High = -30_000,
}

#[derive(Facet, Debug, Clone, PartialEq)]
#[facet(nbt::variant_as(u32))]
#[repr(u32)]
enum ModeU32 {
    Low = 1,
    High = 3_000_000_000,
}

#[derive(Facet, Debug, Clone, PartialEq)]
#[facet(nbt::variant_as(i32))]
#[repr(i32)]
enum ModeI32 {
    Low = 1,
    High = -2_000_000_000,
}

#[derive(Facet, Debug, Clone, PartialEq)]
#[facet(nbt::variant_as(u64))]
#[repr(u64)]
enum ModeU64 {
    Low = 1,
    High = 9_000_000_000_000,
}

#[derive(Facet, Debug, Clone, PartialEq)]
#[facet(nbt::variant_as(i64))]
#[repr(i64)]
enum ModeI64 {
    Low = 1,
    High = -9_000_000_000_000,
}

#[derive(Facet, Debug, Clone, PartialEq)]
struct Settings {
    mode: ModeStr,
    difficulty: ModeU8,
    seed: ModeI64,
}

fn settings() -> Settings {
    Settings {
        mode: ModeStr::Creative,
        difficulty: ModeU8::High,
        seed: ModeI64::High,
    }
}

macro_rules! for_each_mode {
    ($check:ident) => {
        $check!(ModeStr, ModeStr::Creative);
        $check!(ModeU8, ModeU8::High);
        $check!(ModeI8, ModeI8::High);
        $check!(ModeU16, ModeU16::High);
        $check!(ModeI16, ModeI16::High);
        $check!(ModeU32, ModeU32::High);
        $check!(ModeI32, ModeI32::High);
        $check!(ModeU64, ModeU64::High);
        $check!(ModeI64, ModeI64::High);
        $check!(ModeStr, ModeStr::Survival);
        $check!(ModeU8, ModeU8::Low);
        $check!(ModeI8, ModeI8::Low);
        $check!(ModeU16, ModeU16::Low);
        $check!(ModeI16, ModeI16::Low);
        $check!(ModeU32, ModeU32::Low);
        $check!(ModeI32, ModeI32::Low);
        $check!(ModeU64, ModeU64::Low);
        $check!(ModeI64, ModeI64::Low);
    };
}

#[test]
fn every_mode_roundtrips_through_value() {
    macro_rules! check {
        ($ty:ty, $value:expr) => {{
            let original: $ty = $value;
            let value = to_value(&original).expect("a declared enum converts");
            let back: $ty = from_value(value).expect("and converts back");
            assert_eq!(back, original, "{} lost its variant", stringify!($ty));
        }};
    }
    for_each_mode!(check);
}

#[test]
fn each_mode_produces_the_tag_its_width_implies() {
    assert_eq!(
        to_value(&ModeStr::Survival).unwrap(),
        Value::String("Survival".into())
    );
    assert_eq!(to_value(&ModeU8::Low).unwrap(), Value::Byte(1));
    assert_eq!(to_value(&ModeI8::Low).unwrap(), Value::Byte(1));
    assert_eq!(to_value(&ModeU16::Low).unwrap(), Value::Short(1));
    assert_eq!(to_value(&ModeI16::Low).unwrap(), Value::Short(1));
    assert_eq!(to_value(&ModeU32::Low).unwrap(), Value::Int(1));
    assert_eq!(to_value(&ModeI32::Low).unwrap(), Value::Int(1));
    assert_eq!(to_value(&ModeU64::Low).unwrap(), Value::Long(1));
    assert_eq!(to_value(&ModeI64::Low).unwrap(), Value::Long(1));
}

#[test]
fn an_unsigned_discriminant_keeps_its_bit_pattern() {
    assert_eq!(to_value(&ModeU8::High).unwrap(), Value::Byte(-56));
    assert_eq!(
        from_value::<ModeU8>(Value::Byte(-56)).unwrap(),
        ModeU8::High
    );

    assert_eq!(to_value(&ModeU16::High).unwrap(), Value::Short(-25_536));
    assert_eq!(
        from_value::<ModeU16>(Value::Short(-25_536)).unwrap(),
        ModeU16::High
    );

    assert_eq!(
        to_value(&ModeU32::High).unwrap(),
        Value::Int(-1_294_967_296)
    );
    assert_eq!(
        from_value::<ModeU32>(Value::Int(-1_294_967_296)).unwrap(),
        ModeU32::High
    );

    assert_eq!(to_value(&ModeI8::High).unwrap(), Value::Byte(-100));
    assert_eq!(to_value(&ModeI16::High).unwrap(), Value::Short(-30_000));
    assert_eq!(
        to_value(&ModeI32::High).unwrap(),
        Value::Int(-2_000_000_000)
    );
    assert_eq!(
        to_value(&ModeI64::High).unwrap(),
        Value::Long(-9_000_000_000_000)
    );
}

#[test]
fn a_custom_rust_discriminant_is_the_number_on_the_wire() {
    assert_eq!(to_value(&ModeU8::Low).unwrap(), Value::Byte(1));
    assert_eq!(
        to_value(&ModeU64::High).unwrap(),
        Value::Long(9_000_000_000_000)
    );
    assert_eq!(
        from_value::<ModeU64>(Value::Long(9_000_000_000_000)).unwrap(),
        ModeU64::High
    );
    assert!(
        from_value::<ModeU64>(Value::Long(2)).is_err(),
        "no variant has discriminant 2"
    );
}

#[test]
fn str_mode_honours_a_variant_rename() {
    assert_eq!(
        to_value(&ModeStr::Creative).unwrap(),
        Value::String("creative".into()),
        "the rename, not the Rust identifier, goes on the wire"
    );
    assert_eq!(
        from_value::<ModeStr>(Value::String("creative".into())).unwrap(),
        ModeStr::Creative
    );
    assert!(
        from_value::<ModeStr>(Value::String("Creative".into())).is_err(),
        "the renamed-away Rust identifier is not accepted"
    );
    assert_eq!(
        to_value(&ModeStr::Survival).unwrap(),
        Value::String("Survival".into())
    );
}

#[test]
fn wire_width_is_independent_of_the_rust_repr() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(nbt::variant_as(i64))]
    #[repr(u8)]
    enum Narrow {
        Only = 7,
    }
    assert_eq!(to_value(&Narrow::Only).unwrap(), Value::Long(7));
    assert_eq!(from_value::<Narrow>(Value::Long(7)).unwrap(), Narrow::Only);
}

#[test]
fn a_target_dependent_width_is_refused() {
    #[derive(Facet, Debug)]
    #[facet(nbt::variant_as(usize))]
    #[repr(u8)]
    enum PlatformSized {
        Only = 1,
    }
    let err = to_value(&PlatformSized::Only).expect_err("usize is refused");
    match err.kind() {
        ErrorKind::InvalidAttribute { attribute, .. } => {
            assert!(attribute.contains("variant_as"), "{err:?}")
        }
        other => panic!("expected InvalidAttribute, got {other:?}"),
    }
}

#[test]
fn a_mode_only_accepts_its_own_tag() {
    let err = from_value::<ModeI32>(Value::Byte(1)).expect_err("a Byte is not an Int");
    match err.kind() {
        ErrorKind::UnexpectedType {
            expected, found, ..
        } => {
            assert_eq!(*expected, nbt::Tag::Int);
            assert_eq!(*found, nbt::Tag::Byte);
        }
        other => panic!("expected UnexpectedType, got {other:?}"),
    }
    let err = from_value::<ModeStr>(Value::Byte(1)).expect_err("a Byte is not a String");
    match err.kind() {
        ErrorKind::UnexpectedType { expected, .. } => assert_eq!(*expected, nbt::Tag::String),
        other => panic!("expected UnexpectedType, got {other:?}"),
    }
}

#[test]
fn a_discriminant_that_does_not_fit_is_refused() {
    #[derive(Facet, Debug)]
    #[facet(nbt::variant_as(u8))]
    #[repr(u16)]
    enum TooWide {
        Big = 500,
    }
    let err = to_value(&TooWide::Big).expect_err("500 does not fit a u8");
    match err.kind() {
        ErrorKind::DiscriminantOutOfRange {
            container,
            variant,
            discriminant,
            mode,
            ..
        } => {
            assert_eq!(*container, "TooWide");
            assert_eq!(*variant, "Big");
            assert_eq!(*discriminant, 500);
            assert_eq!(*mode, "u8");
        }
        other => panic!("expected DiscriminantOutOfRange, got {other:?}"),
    }

    #[derive(Facet, Debug)]
    #[facet(nbt::variant_as(u16))]
    #[repr(i16)]
    enum Negative {
        Below = -1,
    }
    assert!(matches!(
        to_value(&Negative::Below).unwrap_err().kind(),
        ErrorKind::DiscriminantOutOfRange { .. }
    ));
}

#[test]
fn only_the_active_variant_is_range_checked() {
    #[derive(Facet, Debug, PartialEq)]
    #[facet(nbt::variant_as(u8))]
    #[repr(u16)]
    enum Mixed {
        Fits = 3,
        DoesNot = 400,
    }
    assert_eq!(to_value(&Mixed::Fits).unwrap(), Value::Byte(3));
    assert!(matches!(
        to_value(&Mixed::DoesNot).unwrap_err().kind(),
        ErrorKind::DiscriminantOutOfRange { .. }
    ));
}

#[test]
fn an_enum_without_the_attribute_is_refused_by_the_conversion() {
    let err = to_value(&Undeclared::Survival).expect_err("undeclared");
    match err.kind() {
        ErrorKind::MissingVariantAs { container, .. } => assert_eq!(*container, "Undeclared"),
        other => panic!("expected MissingVariantAs, got {other:?}"),
    }
    assert!(matches!(
        from_value::<Undeclared>(Value::String("Survival".into()))
            .unwrap_err()
            .kind(),
        ErrorKind::MissingVariantAs { .. }
    ));
    assert!(matches!(
        to_value(&WithUndeclared {
            mode: Undeclared::Survival
        })
        .unwrap_err()
        .kind(),
        ErrorKind::MissingVariantAs { .. }
    ));
}

#[derive(Facet, Debug, PartialEq)]
#[repr(u8)]
enum Undeclared {
    Survival,
}

#[derive(Facet, Debug, PartialEq)]
struct WithUndeclared {
    mode: Undeclared,
}

mod binary {
    use super::*;
    use nbt::from_reader;

    const ENCODINGS: [Encoding; 3] = [
        Encoding::BigEndian,
        Encoding::LittleEndian,
        Encoding::NetworkLittleEndian,
    ];

    #[test]
    fn every_mode_roundtrips_in_every_endianness() {
        for encoding in ENCODINGS {
            macro_rules! check {
                ($ty:ty, $value:expr) => {{
                    let original: $ty = $value;
                    let bytes =
                        nbt::facet::to_vec(&original, encoding).expect("a declared enum encodes");
                    let back: $ty = nbt::facet::from_reader(&mut bytes.as_slice(), encoding)
                        .expect("and decodes");
                    assert_eq!(
                        back,
                        original,
                        "{} lost its variant through {encoding:?}",
                        stringify!($ty)
                    );
                }};
            }
            for_each_mode!(check);
        }
    }

    #[test]
    fn an_enum_field_of_a_struct_roundtrips() {
        for encoding in ENCODINGS {
            let original = settings();
            let bytes = nbt::facet::to_vec(&original, encoding).unwrap();
            let back: Settings = nbt::facet::from_reader(&mut bytes.as_slice(), encoding).unwrap();
            assert_eq!(back, original);
        }
    }

    #[test]
    fn the_bytes_match_the_equivalent_scalar() {
        #[derive(Facet, Debug)]
        struct AsEnum {
            v: ModeU8,
        }
        #[derive(Facet, Debug)]
        struct AsScalar {
            v: i8,
        }
        assert_eq!(
            nbt::facet::to_vec(&AsEnum { v: ModeU8::High }, Encoding::BigEndian).unwrap(),
            nbt::facet::to_vec(&AsScalar { v: -56 }, Encoding::BigEndian).unwrap(),
            "`variant_as(u8)` writes a plain Byte tag"
        );

        #[derive(Facet, Debug)]
        struct AsName {
            v: ModeStr,
        }
        #[derive(Facet, Debug)]
        struct AsString {
            v: String,
        }
        assert_eq!(
            nbt::facet::to_vec(
                &AsName {
                    v: ModeStr::Creative
                },
                Encoding::BigEndian
            )
            .unwrap(),
            nbt::facet::to_vec(
                &AsString {
                    v: "creative".to_owned()
                },
                Encoding::BigEndian
            )
            .unwrap(),
            "`variant_as(str)` writes a plain String tag holding the effective name"
        );
    }

    #[test]
    fn the_binary_codec_and_to_value_agree() {
        macro_rules! check {
            ($ty:ty, $value:expr) => {{
                let original: $ty = $value;
                let bytes = nbt::facet::to_vec(&original, Encoding::BigEndian).unwrap();
                let decoded: Value =
                    from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
                assert_eq!(
                    decoded,
                    to_value(&original).unwrap(),
                    "{} disagrees between the two paths",
                    stringify!($ty)
                );
            }};
        }
        for_each_mode!(check);
    }

    #[test]
    fn an_enum_without_the_attribute_is_refused() {
        let err = nbt::facet::to_vec(&Undeclared::Survival, Encoding::BigEndian).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MissingVariantAs { .. }),
            "{err:?}"
        );

        let doc = nbt::facet::to_vec(&"Survival".to_owned(), Encoding::BigEndian).unwrap();
        let err = nbt::facet::from_reader::<Undeclared>(&mut doc.as_slice(), Encoding::BigEndian)
            .unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MissingVariantAs { .. }),
            "{err:?}"
        );
    }

    #[test]
    fn an_out_of_range_discriminant_is_refused() {
        #[derive(Facet, Debug)]
        #[facet(nbt::variant_as(i8))]
        #[repr(i16)]
        enum TooWide {
            Big = 1000,
        }
        let err = nbt::facet::to_vec(&TooWide::Big, Encoding::BigEndian).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::DiscriminantOutOfRange { .. }),
            "{err:?}"
        );
    }

    #[test]
    fn an_unknown_discriminant_is_rejected() {
        let doc = nbt::facet::to_vec(&7_i8, Encoding::BigEndian).unwrap();
        assert!(
            nbt::facet::from_reader::<ModeU8>(&mut doc.as_slice(), Encoding::BigEndian).is_err()
        );
    }

    #[test]
    fn a_tag_other_than_the_modes_own_is_rejected() {
        let doc = nbt::facet::to_vec(&1_i8, Encoding::BigEndian).unwrap();
        let err = nbt::facet::from_reader::<ModeI32>(&mut doc.as_slice(), Encoding::BigEndian)
            .unwrap_err();
        match err.kind() {
            ErrorKind::UnexpectedType {
                expected, found, ..
            } => {
                assert_eq!(*expected, nbt::Tag::Int);
                assert_eq!(*found, nbt::Tag::Byte);
            }
            other => panic!("expected UnexpectedType, got {other:?}"),
        }
    }

    #[test]
    fn a_list_of_enums_roundtrips_including_when_empty() {
        #[derive(Facet, Debug, PartialEq)]
        struct Modes {
            all: Vec<ModeU8>,
        }
        let full = Modes {
            all: vec![ModeU8::Low, ModeU8::High],
        };
        let bytes = nbt::facet::to_vec(&full, Encoding::BigEndian).unwrap();
        assert_eq!(
            nbt::facet::from_reader::<Modes>(&mut bytes.as_slice(), Encoding::BigEndian).unwrap(),
            full
        );

        let empty = Modes { all: Vec::new() };
        let bytes = nbt::facet::to_vec(&empty, Encoding::BigEndian).unwrap();
        let decoded: Value = from_reader(&mut bytes.as_slice(), Encoding::BigEndian).unwrap();
        let list = decoded.as_compound().unwrap()["all"].clone();
        assert_eq!(list, Value::List(nbt::List::Byte(Vec::new())));
        assert_eq!(
            nbt::facet::from_reader::<Modes>(&mut bytes.as_slice(), Encoding::BigEndian).unwrap(),
            empty
        );
    }
}

#[cfg(feature = "snbt")]
mod text {
    use super::*;
    use nbt::snbt;

    #[test]
    fn every_mode_roundtrips_through_snbt() {
        macro_rules! check {
            ($ty:ty, $value:expr) => {{
                let original: $ty = $value;
                let text = nbt::facet::snbt::to_string(&original).expect("a declared enum renders");
                let back: $ty = nbt::facet::snbt::from_str(&text).expect("and parses back");
                assert_eq!(
                    back,
                    original,
                    "{} lost its variant through `{}`",
                    stringify!($ty),
                    text
                );
            }};
        }
        for_each_mode!(check);
    }

    #[test]
    fn each_mode_renders_the_literal_of_its_tag() {
        assert_eq!(
            nbt::facet::snbt::to_string(&ModeStr::Survival).unwrap(),
            "Survival"
        );
        assert_eq!(
            nbt::facet::snbt::to_string(&ModeStr::Creative).unwrap(),
            "creative"
        );
        assert_eq!(nbt::facet::snbt::to_string(&ModeU8::Low).unwrap(), "1b");
        assert_eq!(nbt::facet::snbt::to_string(&ModeI8::Low).unwrap(), "1b");
        assert_eq!(nbt::facet::snbt::to_string(&ModeU16::Low).unwrap(), "1s");
        assert_eq!(nbt::facet::snbt::to_string(&ModeI16::Low).unwrap(), "1s");
        assert_eq!(nbt::facet::snbt::to_string(&ModeU32::Low).unwrap(), "1");
        assert_eq!(nbt::facet::snbt::to_string(&ModeI32::Low).unwrap(), "1");
        assert_eq!(nbt::facet::snbt::to_string(&ModeU64::Low).unwrap(), "1L");
        assert_eq!(nbt::facet::snbt::to_string(&ModeI64::Low).unwrap(), "1L");

        assert_eq!(nbt::facet::snbt::to_string(&ModeU8::High).unwrap(), "-56b");
        assert_eq!(
            nbt::facet::snbt::to_string(&ModeU16::High).unwrap(),
            "-25536s"
        );
        assert_eq!(
            nbt::facet::snbt::to_string(&ModeU32::High).unwrap(),
            "-1294967296"
        );
        assert_eq!(
            nbt::facet::snbt::to_string(&ModeI64::High).unwrap(),
            "-9000000000000L"
        );
    }

    #[test]
    fn a_hand_written_literal_parses() {
        assert_eq!(
            nbt::facet::snbt::from_str::<ModeU8>("-56b").unwrap(),
            ModeU8::High
        );
        assert!(
            nbt::facet::snbt::from_str::<ModeU8>("-56").is_err(),
            "an Int is not a Byte"
        );
        assert_eq!(
            nbt::facet::snbt::from_str::<ModeStr>("\"creative\"").unwrap(),
            ModeStr::Creative
        );
        assert_eq!(
            nbt::facet::snbt::from_str::<ModeStr>("creative").unwrap(),
            ModeStr::Creative
        );
        assert!(
            nbt::facet::snbt::from_str::<ModeU8>("7b").is_err(),
            "no variant has discriminant 7"
        );
    }

    #[test]
    fn an_enum_field_of_a_struct_roundtrips() {
        let original = settings();
        let text = nbt::facet::snbt::to_string(&original).unwrap();
        assert_eq!(
            text, "{mode:creative,difficulty:-56b,seed:-9000000000000L}",
            "each field renders as the literal of its declared mode"
        );
        assert_eq!(
            nbt::facet::snbt::from_str::<Settings>(&text).unwrap(),
            original
        );
    }

    #[test]
    fn an_enum_without_the_attribute_is_refused() {
        let err = nbt::facet::snbt::to_string(&Undeclared::Survival).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MissingVariantAs { .. }),
            "{err:?}"
        );
        let err = nbt::facet::snbt::from_str::<Undeclared>("\"Survival\"").unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::MissingVariantAs { .. }),
            "{err:?}"
        );
    }

    #[test]
    fn an_out_of_range_discriminant_is_refused() {
        #[derive(Facet, Debug)]
        #[facet(nbt::variant_as(u8))]
        #[repr(u16)]
        enum TooWide {
            Big = 300,
        }
        let err = nbt::facet::snbt::to_string(&TooWide::Big).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::DiscriminantOutOfRange { .. }),
            "{err:?}"
        );
    }

    #[test]
    fn the_textual_and_binary_codecs_agree() {
        macro_rules! check {
            ($ty:ty, $value:expr) => {{
                let original: $ty = $value;
                let from_text: Value =
                    snbt::from_str(&nbt::facet::snbt::to_string(&original).unwrap()).unwrap();
                assert_eq!(
                    from_text,
                    to_value(&original).unwrap(),
                    "{} disagrees between the two paths",
                    stringify!($ty)
                );
            }};
        }
        for_each_mode!(check);
    }
}
