use facet::Facet;
use nbt::facet::{from_value, to_value};
use nbt::{Encoding, Error, ErrorKind, Value, compound};

fn failures<T: for<'a> Facet<'a> + std::fmt::Debug>(value: &T, doc: Value) -> [Error; 4] {
    let encoding = Encoding::LittleEndian;
    let bytes = nbt::to_vec(&doc, encoding).unwrap();
    [
        to_value(value).unwrap_err(),
        nbt::facet::to_vec(value, encoding).unwrap_err(),
        from_value::<T>(doc).unwrap_err(),
        nbt::facet::from_slice::<T>(&bytes, encoding).unwrap_err(),
    ]
}

#[derive(Debug, Facet)]
#[facet(proxy = String)]
struct Hex(u32);

impl TryFrom<String> for Hex {
    type Error = std::num::ParseIntError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        u32::from_str_radix(&text, 16).map(Hex)
    }
}

impl From<&Hex> for String {
    fn from(hex: &Hex) -> String {
        format!("{:x}", hex.0)
    }
}

#[test]
fn proxies_are_unsupported() {
    #[derive(Facet, Debug)]
    struct Container {
        color: Hex,
    }
    #[derive(Debug, Facet)]
    struct Plain(u32);
    impl TryFrom<String> for Plain {
        type Error = std::num::ParseIntError;

        fn try_from(text: String) -> Result<Self, Self::Error> {
            text.parse().map(Plain)
        }
    }
    impl From<&Plain> for String {
        fn from(plain: &Plain) -> String {
            plain.0.to_string()
        }
    }
    #[derive(Facet, Debug)]
    struct Field {
        #[facet(proxy = String)]
        color: Plain,
    }
    let doc = || Value::from(compound! { "color" => "ff" });
    let errors = failures(&Container { color: Hex(255) }, doc())
        .into_iter()
        .chain(failures(&Field { color: Plain(255) }, doc()));
    for err in errors {
        assert!(
            matches!(err.kind(), ErrorKind::Unsupported { reason, .. } if reason.contains("proxy")),
            "{err}"
        );
    }
}

#[test]
fn a_proxy_inside_a_newtype_is_unsupported() {
    #[derive(Debug, Facet)]
    struct Plain(u32);
    impl From<String> for Plain {
        fn from(text: String) -> Self {
            Plain(u32::try_from(text.len()).unwrap())
        }
    }
    impl From<&Plain> for String {
        fn from(plain: &Plain) -> String {
            plain.0.to_string()
        }
    }
    #[derive(Debug, Facet)]
    #[facet(transparent)]
    struct Newtype(#[facet(proxy = String)] Plain);
    for err in failures(&Newtype(Plain(1)), Value::from("a")) {
        assert!(
            matches!(err.kind(), ErrorKind::Unsupported { reason, .. } if reason.contains("proxy")),
            "{err}"
        );
    }
}

#[test]
fn enum_attributes_outside_an_enum_are_invalid() {
    #[derive(Facet, Debug)]
    #[facet(nbt::variant_as(i8))]
    struct VariantAs {
        a: i32,
    }
    #[derive(Facet, Debug)]
    #[facet(nbt::lenient_width(i8))]
    struct LenientWidth {
        a: i32,
    }
    #[derive(Facet, Debug)]
    struct OnField {
        #[facet(nbt::variant_as(i8))]
        a: i32,
    }
    let doc = || Value::from(compound! { "a" => 1 });
    let cases = [
        ("variant_as", failures(&VariantAs { a: 1 }, doc())),
        ("lenient_width", failures(&LenientWidth { a: 1 }, doc())),
        ("variant_as", failures(&OnField { a: 1 }, doc())),
    ];
    for (name, errors) in cases {
        for err in errors {
            assert!(
                matches!(err.kind(), ErrorKind::InvalidAttribute { attribute, .. } if *attribute == name),
                "{err}"
            );
        }
    }
}
