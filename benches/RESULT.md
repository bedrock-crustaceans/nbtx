# Latest Result

Measured with [the `compare` benchmark](compare.README.md) on `complex_player.dat`:
- **Machine**: Intel Pentium G3260 @ 3.30 GHz
- **Toolchain**: Rust nightly 1.103.0-nightly
- 100 samples, 5-second measurement per benchmark.

## Decode

| Library | Throughput |
| --- | --- |
| na_nbt::borrow | 2.568 GiB/s |
| simdnbt::borrow | 1.663 GiB/s |
| na_nbt::owned | 596.66 MiB/s |
| simdnbt::owned | 171.10 MiB/s |
| **nbtx** | **59.91 MiB/s** |
| fastnbt | 56.89 MiB/s |
| quartz_nbt | 49.99 MiB/s |

## Encode

| Library | Throughput |
| --- | --- |
| na_nbt::borrow | 30.817 GiB/s |
| na_nbt::owned | 2.017 GiB/s |
| simdnbt::owned | 1.244 GiB/s |
| simdnbt::borrow | 956.06 MiB/s |
| **nbtx** | **883.23 MiB/s** |
| quartz_nbt | 436.45 MiB/s |
| fastnbt | 156.69 MiB/s |
