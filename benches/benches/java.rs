#[allow(dead_code)]
mod common;

#[cfg(feature = "nightly")]
use common::codecs::{Azalea, SimdNbtOwned};
use common::codecs::{Codec, Crab, FastNbt, Graphite, Hematite, Nbt, Quartz, Valence};
use common::{Input, agrees, attempt, inputs};
use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, Throughput, criterion_group, criterion_main};
use std::hint::black_box;

fn decode_entry<C: Codec>(group: &mut BenchmarkGroup<WallTime>, input: &Input) {
    let sanity = attempt(|| C::decode(&input.bytes).and_then(|value| C::verify(&value, input)));
    if !agrees("decode", C::NAME, input.name, (), sanity) {
        return;
    }
    group.bench_function(C::NAME, |b| {
        b.iter(|| black_box(C::decode(black_box(&input.bytes)).unwrap()))
    });
}

fn encode_entry<C: Codec>(group: &mut BenchmarkGroup<WallTime>, input: &Input) {
    let Ok(value) = attempt(|| C::decode(&input.bytes)) else {
        return;
    };
    let sanity = attempt(|| {
        let out = C::encode(&value)?;
        let reread: nbt::Named<nbt::Compound> =
            nbt::from_slice(out.as_ref(), nbt::Encoding::BigEndian).map_err(common::text)?;
        Ok(reread.value.len())
    });
    if !agrees("encode", C::NAME, input.name, input.root_keys, sanity) {
        return;
    }
    group.bench_function(C::NAME, |b| {
        b.iter(|| black_box(C::encode(black_box(&value)).unwrap()))
    });
}

#[cfg(feature = "nightly")]
fn simdnbt_borrow_decode(group: &mut BenchmarkGroup<WallTime>, input: &Input) {
    let read = || simdnbt::borrow::read(&mut std::io::Cursor::new(&input.bytes[..]));
    let sanity = attempt(|| match read().map_err(common::text)? {
        simdnbt::borrow::Nbt::Some(base) => Ok(base.as_compound().len()),
        simdnbt::borrow::Nbt::None => Err("empty document".to_owned()),
    });
    if !agrees(
        "decode",
        "simdnbt_borrow",
        input.name,
        input.root_keys,
        sanity,
    ) {
        return;
    }
    group.bench_function("simdnbt_borrow", |b| b.iter(|| black_box(read().unwrap())));
}

#[cfg(feature = "nightly")]
fn simdnbt_borrow_encode(group: &mut BenchmarkGroup<WallTime>, input: &Input) {
    let Ok(value) = simdnbt::borrow::read(&mut std::io::Cursor::new(&input.bytes[..])) else {
        return;
    };
    let encode = || {
        let mut out = Vec::new();
        value.write(&mut out);
        out
    };
    let sanity = attempt(|| {
        let reread: nbt::Named<nbt::Compound> =
            nbt::from_slice(&encode(), nbt::Encoding::BigEndian).map_err(common::text)?;
        Ok(reread.value.len())
    });
    if !agrees(
        "encode",
        "simdnbt_borrow",
        input.name,
        input.root_keys,
        sanity,
    ) {
        return;
    }
    group.bench_function("simdnbt_borrow", |b| b.iter(|| black_box(encode())));
}

fn decode(c: &mut Criterion) {
    for input in inputs() {
        let mut group = c.benchmark_group(format!("java_decode/{}", input.name));
        group.throughput(Throughput::Bytes(input.bytes.len() as u64));
        decode_entry::<Nbt>(&mut group, &input);
        decode_entry::<FastNbt>(&mut group, &input);
        decode_entry::<Valence>(&mut group, &input);
        decode_entry::<Hematite>(&mut group, &input);
        decode_entry::<Quartz>(&mut group, &input);
        decode_entry::<Crab>(&mut group, &input);
        decode_entry::<Graphite>(&mut group, &input);
        #[cfg(feature = "nightly")]
        {
            decode_entry::<SimdNbtOwned>(&mut group, &input);
            decode_entry::<Azalea>(&mut group, &input);
            simdnbt_borrow_decode(&mut group, &input);
        }
        group.finish();
    }
}

fn encode(c: &mut Criterion) {
    for input in inputs() {
        let mut group = c.benchmark_group(format!("java_encode/{}", input.name));
        group.throughput(Throughput::Bytes(input.bytes.len() as u64));
        encode_entry::<Nbt>(&mut group, &input);
        encode_entry::<FastNbt>(&mut group, &input);
        encode_entry::<Valence>(&mut group, &input);
        encode_entry::<Hematite>(&mut group, &input);
        encode_entry::<Quartz>(&mut group, &input);
        encode_entry::<Crab>(&mut group, &input);
        encode_entry::<Graphite>(&mut group, &input);
        #[cfg(feature = "nightly")]
        {
            encode_entry::<SimdNbtOwned>(&mut group, &input);
            encode_entry::<Azalea>(&mut group, &input);
            simdnbt_borrow_encode(&mut group, &input);
        }
        group.finish();
    }
}

criterion_group!(benches, decode, encode);
criterion_main!(benches);
