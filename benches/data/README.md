# Benchmark data

Test files copied from [simdnbt](https://github.com/azalea-rs/simdnbt) 0.11.0 (`tests/`), which uses them in its own comparison benchmarks.

| File | Format | Notes |
| --- | --- | --- |
| `hello_world.nbt` | raw | Smallest document |
| `simple_player.dat` | gzip | Small player file |
| `bigtest.nbt` | gzip | The classic `bigtest` document |
| `inttest1023.nbt` | raw | Long int arrays |
| `complex_player.dat` | gzip | Player with inventory and attributes |
| `level.dat` | gzip | World data with an embedded player |
| `hypixel.nbt` | raw | Largest document, many nested compounds |

The benches decompress the gzip files once at setup, so only NBT work is measured.

`LICENSE-simdnbt` is the MIT license of simdnbt, which covers these files.
