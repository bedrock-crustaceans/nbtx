# Latest Result

Measured with [the `compare` benchmark](compare.README.md) on `complex_player.dat` (`10563f6`):
- **Machine**: Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- **Toolchain**: rustc 1.103.0-nightly (f80689d74 2026-12-18)
- 100 samples, 5-second measurement per benchmark.

## Decode

| Library | Throughput |
| --- | --- |
| na_nbt::borrow | 3.031 GiB/s |
| simdnbt::borrow | 2.229 GiB/s |
| na_nbt::owned | 772.31 MiB/s |
| simdnbt::owned | 241.16 MiB/s |
| quartz_nbt | 82.84 MiB/s |
| **nbtx** | **81.15 MiB/s** |
| fastnbt | 78.14 MiB/s |

## Encode

| Library | Throughput |
| --- | --- |
| na_nbt::borrow | 41.887 GiB/s |
| na_nbt::owned | 2.826 GiB/s |
| simdnbt::owned | 1.772 GiB/s |
| **nbtx** | **1.423 GiB/s** |
| simdnbt::borrow | 1.391 GiB/s |
| quartz_nbt | 630.82 MiB/s |
| fastnbt | 213.52 MiB/s |
