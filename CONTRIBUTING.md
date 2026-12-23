# Contributing

Open an issue before starting large changes. Keep each pull request focused on one change.

## Checks

The toolchain is stable Rust, minimum supported version 1.92.

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo test --no-default-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
```

The `snbt` feature is on by default; test both configurations when touching feature-gated code.

## Fuzzing

Fuzz targets live in `fuzz/` and need nightly Rust and `cargo install cargo-fuzz`.

```bash
cargo +nightly fuzz run binary
cargo +nightly fuzz run snbt
cargo +nightly fuzz run serde
```

`binary` decodes arbitrary bytes in every encoding and checks that re-encoding round-trips. `snbt` does the same for text, and `serde` compares typed decoding with `Value`. A crash artifact should be turned into a regression test under `tests/`.

## Commits

Use [Conventional Commits](https://www.conventionalcommits.org/) as a short single line, for example `fix(snbt): reject trailing comma` or `feat: add Compound::get_path`.

## License

Contributions are licensed under Apache-2.0.
