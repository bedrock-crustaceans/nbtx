//! Deterministic, synthetic documents shared by the benchmarks and their tests.

use nbtx::{Compound, Value, ValueList};

pub struct Fixture {
    pub name: &'static str,
    pub value: Value,
}

pub fn fixtures() -> Vec<Fixture> {
    [("small", 1), ("medium", 64), ("large", 1024)]
        .into_iter()
        .map(|(name, count)| Fixture {
            name,
            value: document(count),
        })
        .collect()
}

fn compound<const N: usize>(entries: [(&str, Value); N]) -> Compound {
    entries
        .into_iter()
        .map(|(key, value)| (key.into(), value))
        .collect()
}

fn document(count: i32) -> Value {
    let records = (0..count)
        .map(|index| {
            compound([
                ("id", Value::Int(index)),
                (
                    "name",
                    Value::String(format!("minecraft:record_{index}").into()),
                ),
                ("enabled", Value::Byte(1)),
                ("health", Value::Short(20)),
                ("ticks", Value::Long(i64::from(index) * 12_345)),
                ("speed", Value::Float(0.25)),
                (
                    "position",
                    Value::List(ValueList::Double(vec![1.5, -64.0, 256.0])),
                ),
                (
                    "metadata",
                    Value::Compound(compound([
                        ("dimension", Value::String("minecraft:overworld".into())),
                        ("scale", Value::Double(1.0)),
                    ])),
                ),
            ])
        })
        .collect();

    Value::Compound(compound([
        ("version", Value::Int(1)),
        (
            "description",
            Value::String("nbtx synthetic benchmark".into()),
        ),
        ("records", Value::List(ValueList::Compound(records))),
        (
            "bytes",
            Value::ByteArray((0..count * 256).map(|i| i.to_le_bytes()[0]).collect()),
        ),
        (
            "ints",
            Value::IntArray((0..count * 32).map(|i| i * 17 - 8192).collect()),
        ),
        (
            "longs",
            Value::LongArray(
                (0..count * 16)
                    .map(|i| i64::from(i) * 1_000_003 - 4096)
                    .collect(),
            ),
        ),
    ]))
}
