use facet::Facet;
use nbt::{DecodeOptions, Encoding, Error, ErrorKind, Value};

#[derive(Facet, Debug)]
struct Message {
    text: String,
}

#[derive(Facet, Debug)]
#[repr(u8)]
enum Undeclared {
    Survival,
}

fn report(what: &str, result: nbt::Result<impl std::fmt::Debug>) {
    let err: Error = result.expect_err(what);
    println!("{what}: {err}");
}

fn nested_lists(depth: usize) -> Vec<u8> {
    let mut bytes = vec![9, 0, 0];
    for _ in 1..depth {
        bytes.extend([9, 0, 0, 0, 1]);
    }
    bytes.extend([0, 0, 0, 0, 0]);
    bytes
}

fn main() -> nbt::Result<()> {
    let good = nbt::facet::to_vec(&Message { text: "hi".into() }, Encoding::BigEndian)?;

    report(
        "invalid tag",
        nbt::from_slice::<Value>(&[0x63, 0, 0], Encoding::BigEndian),
    );
    report(
        "truncated",
        nbt::from_slice::<Value>(&good[..good.len() / 2], Encoding::BigEndian),
    );
    report(
        "trailing data",
        nbt::from_slice::<Value>(&[good.as_slice(), &[0]].concat(), Encoding::BigEndian),
    );
    report(
        "wrong type",
        nbt::facet::from_value::<Message>(nbt::compound! { "text" => 1 }.into()),
    );
    report(
        "missing field",
        nbt::facet::from_value::<Message>(nbt::compound! {}.into()),
    );
    report(
        "too deep",
        nbt::from_slice::<Value>(&nested_lists(1000), Encoding::BigEndian),
    );
    report(
        "endless varint",
        nbt::from_slice::<Value>(
            &[3, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
            Encoding::NetworkLittleEndian,
        ),
    );
    report(
        "enum without variant_as",
        nbt::facet::to_vec(&Undeclared::Survival, Encoding::BigEndian),
    );

    let strict = DecodeOptions::new().with_max_bytes(8);
    let err = nbt::from_slice_with::<Value>(&good, Encoding::BigEndian, &strict).unwrap_err();
    if let ErrorKind::MaxBytesExceeded { max, .. } = err.kind() {
        println!("input limit of {max} bytes: {err}");
    }
    Ok(())
}
