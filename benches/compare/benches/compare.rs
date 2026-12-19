//! Nightly-only comparison with simdnbt's borrowed and owned readers.
//!
//! Run with a nightly toolchain:
//! `rustup run nightly cargo bench --manifest-path benches/compare/Cargo.toml`

use std::{hint::black_box, io::Cursor};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use nbtx::Value;
use quartz_nbt::io::{Flavor, read_nbt, write_nbt};

const GZIPPED: &[u8] = include_bytes!("../../../tests/fixtures/complex_player.dat");

struct Inputs<'a> {
    bytes: &'a [u8],
    nbtx: Value,
    fastnbt: fastnbt::Value,
    na_owned: na_nbt::Value<na_nbt::BigEndian>,
    na_borrow: na_nbt::BorrowedDocument<'a, na_nbt::BigEndian>,
    quartz: quartz_nbt::NbtCompound,
    simd_owned: simdnbt::owned::Nbt,
    simd_borrow: simdnbt::borrow::Nbt<'a>,
}

fn inputs(bytes: &[u8]) -> Inputs<'_> {
    let nbtx = nbtx::from_be_bytes(&mut Cursor::new(bytes)).unwrap();
    let fastnbt = fastnbt::from_bytes(bytes).unwrap();
    let na_owned = na_nbt::read_owned_be(bytes).unwrap();
    let na_borrow = na_nbt::read_borrowed_be(bytes).unwrap();
    let (quartz, root_name) = read_nbt(&mut Cursor::new(bytes), Flavor::Uncompressed).unwrap();
    assert!(root_name.is_empty());
    let simd_owned = simdnbt::owned::read(&mut Cursor::new(bytes)).unwrap();
    let simd_borrow = simdnbt::borrow::read(&mut Cursor::new(bytes)).unwrap();
    Inputs {
        bytes,
        nbtx,
        fastnbt,
        na_owned,
        na_borrow,
        quartz,
        simd_owned,
        simd_borrow,
    }
}

fn decode(c: &mut Criterion, input: &Inputs<'_>) {
    let mut group = c.benchmark_group("compare/complex_player.dat/decode");
    group.throughput(Throughput::Bytes(input.bytes.len() as u64));
    group.bench_function("nbtx", |b| {
        b.iter(|| nbtx::from_be_bytes::<Value>(&mut Cursor::new(black_box(input.bytes))).unwrap())
    });
    group.bench_function("fastnbt", |b| {
        b.iter(|| fastnbt::from_bytes::<fastnbt::Value>(black_box(input.bytes)).unwrap())
    });
    group.bench_function("na_nbt::owned", |b| {
        b.iter(|| na_nbt::read_owned_be(black_box(input.bytes)).unwrap())
    });
    group.bench_function("na_nbt::borrow", |b| {
        b.iter(|| na_nbt::read_borrowed_be(black_box(input.bytes)).unwrap())
    });
    group.bench_function("quartz_nbt", |b| {
        b.iter(|| {
            read_nbt(
                &mut Cursor::new(black_box(input.bytes)),
                Flavor::Uncompressed,
            )
            .unwrap()
        })
    });
    group.bench_function("simdnbt::owned", |b| {
        b.iter(|| simdnbt::owned::read(&mut Cursor::new(black_box(input.bytes))).unwrap())
    });
    group.bench_function("simdnbt::borrow", |b| {
        b.iter(|| simdnbt::borrow::read(&mut Cursor::new(black_box(input.bytes))).unwrap())
    });
    group.finish();
}

fn encode(c: &mut Criterion, input: &Inputs<'_>) {
    let mut group = c.benchmark_group("compare/complex_player.dat/encode");
    group.throughput(Throughput::Bytes(input.bytes.len() as u64));
    group.bench_function("nbtx", |b| {
        b.iter(|| nbtx::to_be_bytes(black_box(&input.nbtx)).unwrap())
    });
    group.bench_function("fastnbt", |b| {
        b.iter(|| fastnbt::to_bytes(black_box(&input.fastnbt)).unwrap())
    });
    group.bench_function("na_nbt::owned", |b| {
        b.iter(|| black_box(&input.na_owned).write_to_vec_be())
    });
    group.bench_function("na_nbt::borrow", |b| {
        b.iter(|| black_box(&input.na_borrow).root().write_to_vec_be())
    });
    group.bench_function("quartz_nbt", |b| {
        b.iter(|| {
            let mut out = Vec::new();
            write_nbt(
                &mut out,
                None,
                black_box(&input.quartz),
                Flavor::Uncompressed,
            )
            .unwrap();
            out
        })
    });
    group.bench_function("simdnbt::owned", |b| {
        b.iter(|| {
            let mut out = Vec::new();
            black_box(&input.simd_owned).write(&mut out);
            out
        })
    });
    group.bench_function("simdnbt::borrow", |b| {
        b.iter(|| {
            let mut out = Vec::new();
            black_box(&input.simd_borrow).write(&mut out);
            out
        })
    });
    group.finish();
}

fn compare(c: &mut Criterion) {
    let mut decoder = flate2::read::GzDecoder::new(GZIPPED);
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut decoder, &mut bytes).unwrap();
    let input = inputs(&bytes);
    decode(c, &input);
    encode(c, &input);
}

criterion_group!(benches, compare);
criterion_main!(benches);
