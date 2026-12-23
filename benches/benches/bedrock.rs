#[allow(dead_code)]
mod common;

use common::{Input, agrees, attempt, inputs, text};
use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, Throughput, criterion_group, criterion_main};
use nbt::{Compound, Encoding, Named};
use std::hint::black_box;

const ENCODINGS: [(&str, Encoding); 2] = [
    ("little_endian", Encoding::LittleEndian),
    ("network_little_endian", Encoding::NetworkLittleEndian),
];

fn java_value(input: &Input) -> Named<Compound> {
    nbt::from_slice(&input.bytes, Encoding::BigEndian).unwrap()
}

fn entry(
    group: &mut BenchmarkGroup<WallTime>,
    kind: &str,
    input: &Input,
    name: &str,
    check: impl Fn() -> Result<usize, String>,
    run: impl Fn(),
) {
    if !agrees(kind, name, input.name, input.root_keys, attempt(check)) {
        return;
    }
    group.bench_function(name, |b| b.iter(&run));
}

fn decode(c: &mut Criterion) {
    for input in inputs() {
        let value = java_value(&input);
        let mut group = c.benchmark_group(format!("bedrock_decode/{}", input.name));
        for (label, encoding) in ENCODINGS {
            let bytes = nbt::to_vec(&value, encoding).unwrap();
            group.throughput(Throughput::Bytes(bytes.len() as u64));
            let decode = || nbt::from_slice::<Named<Compound>>(black_box(&bytes), encoding);
            entry(
                &mut group,
                "decode",
                &input,
                label,
                || decode().map(|v| v.value.len()).map_err(text),
                || {
                    black_box(decode().unwrap());
                },
            );
        }
        group.finish();
    }
}

fn encode(c: &mut Criterion) {
    for input in inputs() {
        let value = java_value(&input);
        let mut group = c.benchmark_group(format!("bedrock_encode/{}", input.name));
        for (label, encoding) in ENCODINGS {
            let size = nbt::to_vec(&value, encoding).unwrap().len();
            group.throughput(Throughput::Bytes(size as u64));
            let encode = || nbt::to_vec(black_box(&value), encoding);
            entry(
                &mut group,
                "encode",
                &input,
                label,
                || {
                    let out = encode().map_err(text)?;
                    nbt::from_slice::<Named<Compound>>(&out, encoding)
                        .map(|v| v.value.len())
                        .map_err(text)
                },
                || {
                    black_box(encode().unwrap());
                },
            );
        }
        group.finish();
    }
}

criterion_group!(benches, decode, encode);
criterion_main!(benches);
