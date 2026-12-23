#[allow(dead_code)]
mod common;

use common::{Input, agrees, attempt, load, text};
use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, Throughput, criterion_group, criterion_main};
use facet::Facet;
use nbt::Encoding;
use serde::Deserialize;
use std::hint::black_box;

#[derive(Deserialize, Facet)]
#[allow(non_snake_case)]
struct Item {
    id: String,
    Count: i8,
    Slot: i8,
    Damage: i16,
}

#[derive(Deserialize, Facet)]
#[allow(non_snake_case)]
struct Player {
    XpLevel: i32,
    Health: i16,
    UUIDLeast: i64,
    foodExhaustionLevel: f32,
    Motion: Vec<f64>,
    Inventory: Vec<Item>,
}

#[derive(Deserialize, Facet)]
#[allow(non_snake_case)]
struct LevelData {
    LevelName: String,
    DayTime: i64,
    Player: Player,
}

#[derive(Deserialize, Facet)]
#[allow(non_snake_case)]
struct Level {
    Data: LevelData,
}

#[derive(Deserialize)]
#[allow(non_snake_case)]
struct ItemRef<'a> {
    id: &'a str,
    Count: i8,
    Slot: i8,
    Damage: i16,
}

#[derive(Deserialize)]
#[allow(non_snake_case)]
struct PlayerRef<'a> {
    XpLevel: i32,
    Health: i16,
    UUIDLeast: i64,
    foodExhaustionLevel: f32,
    Motion: Vec<f64>,
    #[serde(borrow)]
    Inventory: Vec<ItemRef<'a>>,
}

#[derive(Deserialize)]
#[allow(non_snake_case)]
struct LevelDataRef<'a> {
    LevelName: &'a str,
    DayTime: i64,
    #[serde(borrow)]
    Player: PlayerRef<'a>,
}

#[derive(Deserialize)]
#[allow(non_snake_case)]
struct LevelRef<'a> {
    #[serde(borrow)]
    Data: LevelDataRef<'a>,
}

trait Summary {
    fn summary(&self) -> usize;
}

fn player_summary(
    xp: i32,
    health: i16,
    uuid: i64,
    exhaustion: f32,
    motion: &[f64],
    inventory: usize,
    first_item: Option<(&str, i8, i8, i16)>,
) -> usize {
    let mut hash = xp as usize;
    hash = hash.wrapping_mul(31).wrapping_add(health as usize);
    hash = hash.wrapping_mul(31).wrapping_add(uuid as usize);
    hash = hash
        .wrapping_mul(31)
        .wrapping_add(exhaustion.to_bits() as usize);
    hash = hash.wrapping_mul(31).wrapping_add(motion.len());
    hash = hash.wrapping_mul(31).wrapping_add(inventory);
    if let Some((id, count, slot, damage)) = first_item {
        hash = hash.wrapping_mul(31).wrapping_add(id.len());
        hash = hash.wrapping_mul(31).wrapping_add(count as usize);
        hash = hash.wrapping_mul(31).wrapping_add(slot as usize);
        hash = hash.wrapping_mul(31).wrapping_add(damage as usize);
    }
    hash
}

impl Summary for Player {
    fn summary(&self) -> usize {
        player_summary(
            self.XpLevel,
            self.Health,
            self.UUIDLeast,
            self.foodExhaustionLevel,
            &self.Motion,
            self.Inventory.len(),
            self.Inventory
                .first()
                .map(|i| (i.id.as_str(), i.Count, i.Slot, i.Damage)),
        )
    }
}

impl Summary for PlayerRef<'_> {
    fn summary(&self) -> usize {
        player_summary(
            self.XpLevel,
            self.Health,
            self.UUIDLeast,
            self.foodExhaustionLevel,
            &self.Motion,
            self.Inventory.len(),
            self.Inventory
                .first()
                .map(|i| (i.id, i.Count, i.Slot, i.Damage)),
        )
    }
}

impl Summary for Level {
    fn summary(&self) -> usize {
        self.Data.Player.summary() ^ self.Data.LevelName.len() ^ self.Data.DayTime as usize
    }
}

impl Summary for LevelRef<'_> {
    fn summary(&self) -> usize {
        self.Data.Player.summary() ^ self.Data.LevelName.len() ^ self.Data.DayTime as usize
    }
}

fn entry(
    group: &mut BenchmarkGroup<WallTime>,
    input: &Input,
    name: &str,
    expected: usize,
    run: impl Fn(&[u8]) -> Result<usize, String>,
) {
    let sanity = attempt(|| run(&input.bytes));
    if !agrees("typed", name, input.name, expected, sanity) {
        return;
    }
    group.bench_function(name, |b| {
        b.iter(|| black_box(run(black_box(&input.bytes)).unwrap()))
    });
}

fn player_group(c: &mut Criterion) {
    let input = load("complex_player.dat");
    let expected = nbt::facet::from_slice::<Player>(&input.bytes, Encoding::BigEndian)
        .unwrap()
        .summary();
    let mut group = c.benchmark_group("typed_decode/complex_player.dat");
    group.throughput(Throughput::Bytes(input.bytes.len() as u64));
    entry(&mut group, &input, "nbt_serde", expected, |b| {
        nbt::serde::from_slice::<Player>(b, Encoding::BigEndian)
            .map(|p| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "nbt_serde_borrowed", expected, |b| {
        nbt::serde::from_slice::<PlayerRef>(b, Encoding::BigEndian)
            .map(|p| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "nbt_facet", expected, |b| {
        nbt::facet::from_slice::<Player>(b, Encoding::BigEndian)
            .map(|p| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "fastnbt", expected, |b| {
        fastnbt::from_bytes::<Player>(b)
            .map(|p| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "hematite_nbt", expected, |b| {
        hematite::de::from_reader::<_, Player>(b)
            .map(|p| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "quartz_nbt", expected, |b| {
        quartz_nbt::serde::deserialize::<Player>(b, quartz_nbt::io::Flavor::Uncompressed)
            .map(|(p, _)| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "quartz_nbt_borrowed", expected, |b| {
        quartz_nbt::serde::deserialize_from_buffer::<PlayerRef>(b)
            .map(|(p, _)| p.summary())
            .map_err(text)
    });
    group.finish();
}

fn level_group(c: &mut Criterion) {
    let input = load("level.dat");
    let expected = nbt::facet::from_slice::<Level>(&input.bytes, Encoding::BigEndian)
        .unwrap()
        .summary();
    let mut group = c.benchmark_group("typed_decode/level.dat");
    group.throughput(Throughput::Bytes(input.bytes.len() as u64));
    entry(&mut group, &input, "nbt_serde", expected, |b| {
        nbt::serde::from_slice::<Level>(b, Encoding::BigEndian)
            .map(|p| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "nbt_serde_borrowed", expected, |b| {
        nbt::serde::from_slice::<LevelRef>(b, Encoding::BigEndian)
            .map(|p| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "nbt_facet", expected, |b| {
        nbt::facet::from_slice::<Level>(b, Encoding::BigEndian)
            .map(|p| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "fastnbt", expected, |b| {
        fastnbt::from_bytes::<Level>(b)
            .map(|p| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "hematite_nbt", expected, |b| {
        hematite::de::from_reader::<_, Level>(b)
            .map(|p| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "quartz_nbt", expected, |b| {
        quartz_nbt::serde::deserialize::<Level>(b, quartz_nbt::io::Flavor::Uncompressed)
            .map(|(p, _)| p.summary())
            .map_err(text)
    });
    entry(&mut group, &input, "quartz_nbt_borrowed", expected, |b| {
        quartz_nbt::serde::deserialize_from_buffer::<LevelRef>(b)
            .map(|(p, _)| p.summary())
            .map_err(text)
    });
    group.finish();
}

criterion_group!(benches, player_group, level_group);
criterion_main!(benches);
