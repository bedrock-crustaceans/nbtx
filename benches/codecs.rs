use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use nbtx::{EndiannessImpl, Value, VarintEndian};
use quartz_nbt::io::{Flavor, read_nbt, write_nbt};

mod support;

fn nbtx_variant<E: EndiannessImpl>(
    criterion: &mut Criterion,
    variant: &str,
    fixture: &support::Fixture,
) {
    let bytes = nbtx::to_bytes::<E>(&fixture.value).unwrap();
    let mut reader = bytes.as_slice();
    let decoded: Value = nbtx::from_bytes::<E, Value>(&mut reader).unwrap();
    assert_eq!(decoded, fixture.value);
    assert!(reader.is_empty());

    let mut decode = criterion.benchmark_group(format!("decode/{variant}/{}", fixture.name));
    decode.throughput(Throughput::Bytes(bytes.len() as u64));
    decode.bench_function("nbtx", |bench| {
        bench.iter(|| nbtx::from_bytes::<E, Value>(&mut black_box(bytes.as_slice())).unwrap());
    });
    decode.finish();

    let mut encode = criterion.benchmark_group(format!("encode/{variant}/{}", fixture.name));
    encode.throughput(Throughput::Bytes(bytes.len() as u64));
    encode.bench_function("nbtx", |bench| {
        bench.iter(|| nbtx::to_bytes::<E>(black_box(&fixture.value)).unwrap());
    });
    encode.finish();
}

fn big_endian(criterion: &mut Criterion, fixture: &support::Fixture) {
    let bytes = nbtx::to_be_bytes(&fixture.value).unwrap();
    let fast: fastnbt::Value = fastnbt::from_bytes(&bytes).unwrap();
    let na = na_nbt::read_owned_be(&bytes).unwrap();
    let (quartz, root_name) = read_nbt(&mut bytes.as_slice(), Flavor::Uncompressed).unwrap();
    assert!(root_name.is_empty());

    // Validate all competitors before timing. Compare decoded trees, not bytes:
    // their compound maps need not iterate in the same order as nbtx's map.
    let fast_bytes = fastnbt::to_bytes(&fast).unwrap();
    let na_bytes = na.write_to_vec_be();
    let mut quartz_bytes = Vec::new();
    write_nbt(&mut quartz_bytes, None, &quartz, Flavor::Uncompressed).unwrap();
    for encoded in [&fast_bytes, &na_bytes, &quartz_bytes] {
        let mut reader = encoded.as_slice();
        let decoded: Value = nbtx::from_be_bytes(&mut reader).unwrap();
        assert_eq!(decoded, fixture.value);
        assert!(reader.is_empty());
        assert_eq!(encoded.len(), bytes.len());
    }

    let decoded: Value = nbtx::from_be_bytes(&mut bytes.as_slice()).unwrap();
    assert_eq!(decoded, fixture.value);

    let mut decode = criterion.benchmark_group(format!("decode/be/{}", fixture.name));
    decode.throughput(Throughput::Bytes(bytes.len() as u64));
    decode.bench_function("nbtx", |bench| {
        bench.iter(|| nbtx::from_be_bytes::<Value>(&mut black_box(bytes.as_slice())).unwrap());
    });
    decode.bench_function("fastnbt", |bench| {
        bench.iter(|| fastnbt::from_bytes::<fastnbt::Value>(black_box(&bytes)).unwrap());
    });
    decode.bench_function("na_nbt", |bench| {
        bench.iter(|| na_nbt::read_owned_be(black_box(&bytes)).unwrap());
    });
    decode.bench_function("quartz_nbt", |bench| {
        bench.iter(|| read_nbt(&mut black_box(bytes.as_slice()), Flavor::Uncompressed).unwrap());
    });
    decode.finish();

    let mut encode = criterion.benchmark_group(format!("encode/be/{}", fixture.name));
    encode.throughput(Throughput::Bytes(bytes.len() as u64));
    encode.bench_function("nbtx", |bench| {
        bench.iter(|| nbtx::to_be_bytes(black_box(&fixture.value)).unwrap());
    });
    encode.bench_function("fastnbt", |bench| {
        bench.iter(|| fastnbt::to_bytes(black_box(&fast)).unwrap());
    });
    encode.bench_function("na_nbt", |bench| {
        bench.iter(|| black_box(&na).write_to_vec_be());
    });
    encode.bench_function("quartz_nbt", |bench| {
        bench.iter(|| {
            let mut output = Vec::new();
            write_nbt(&mut output, None, black_box(&quartz), Flavor::Uncompressed).unwrap();
            output
        });
    });
    encode.finish();
}

fn little_endian(criterion: &mut Criterion, fixture: &support::Fixture) {
    let bytes = nbtx::to_le_bytes(&fixture.value).unwrap();
    let na = na_nbt::read_owned_le(&bytes).unwrap();
    let na_bytes = na.write_to_vec_le();
    let mut reader = na_bytes.as_slice();
    let decoded: Value = nbtx::from_le_bytes(&mut reader).unwrap();
    assert_eq!(decoded, fixture.value);
    assert!(reader.is_empty());
    assert_eq!(na_bytes.len(), bytes.len());

    let decoded: Value = nbtx::from_le_bytes(&mut bytes.as_slice()).unwrap();
    assert_eq!(decoded, fixture.value);

    let mut decode = criterion.benchmark_group(format!("decode/le/{}", fixture.name));
    decode.throughput(Throughput::Bytes(bytes.len() as u64));
    decode.bench_function("nbtx", |bench| {
        bench.iter(|| nbtx::from_le_bytes::<Value>(&mut black_box(bytes.as_slice())).unwrap());
    });
    decode.bench_function("na_nbt", |bench| {
        bench.iter(|| na_nbt::read_owned_le(black_box(&bytes)).unwrap());
    });
    decode.finish();

    let mut encode = criterion.benchmark_group(format!("encode/le/{}", fixture.name));
    encode.throughput(Throughput::Bytes(bytes.len() as u64));
    encode.bench_function("nbtx", |bench| {
        bench.iter(|| nbtx::to_le_bytes(black_box(&fixture.value)).unwrap());
    });
    encode.bench_function("na_nbt", |bench| {
        bench.iter(|| black_box(&na).write_to_vec_le());
    });
    encode.finish();
}

fn codecs(criterion: &mut Criterion) {
    for fixture in support::fixtures() {
        big_endian(criterion, &fixture);
        little_endian(criterion, &fixture);
        nbtx_variant::<VarintEndian>(criterion, "varint", &fixture);
    }
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .sample_size(30)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(3));
    targets = codecs
}
criterion_main!(benches);
