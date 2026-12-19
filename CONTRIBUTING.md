# Contributing to `nbtx`

Thank you for your interest in contributing to `nbtx`! This guide explains how to set up your environment, make changes, run checks, and submit pull requests.

## Before You Start

1. Fork [`bedrock-crustaceans/nbtx`](https://github.com/bedrock-crustaceans/nbtx) and create a branch from `main`.
2. Keep each branch focused on a single change: a bug fix, a feature, or a refactor.
3. Discuss larger changes first in a [GitHub issue](https://github.com/bedrock-crustaceans/nbtx/issues) or on [Discord](https://discord.com/invite/VCVcrvt3JC).

## Setup

1. **Rust**: Install the latest stable Rust toolchain via [rustup](https://rustup.rs/). Required components are configured via `rust-toolchain.toml`.
2. **Clone the repository**:
   ```bash
   git clone https://github.com/bedrock-crustaceans/nbtx.git
   cd nbtx
   ```
   If you cloned your fork directly, add upstream so you can stay synced with `main`:
   ```bash
   git remote add upstream https://github.com/bedrock-crustaceans/nbtx.git
   ```
3. **Check the build**:
   ```bash
   cargo check --all-targets --all-features
   ```

## Before Opening a Pull Request

1. **Format**: Apply consistent code formatting with `rustfmt`.
   ```bash
   cargo fmt --all
   ```
2. **Lint**: Run `clippy` and treat warnings as errors.
   ```bash
   cargo clippy --all-targets --all-features -- -D warnings
   ```
3. **Test**: Run the full test suite, including unit, integration, example, and doc tests.
   ```bash
   cargo test --all-features
   ```
4. **Feature Flags**: `nbtx` gates functionality behind `nbt`, `snbt`, `preserve_order`, and `error-context`. When touching feature-gated code, validate the feature combinations as well:
   ```bash
   cargo test --no-default-features
   cargo test --no-default-features --features nbt
   cargo test --no-default-features --features snbt
   cargo test --no-default-features --features preserve_order
   ```

## Benchmarks

For codec performance changes, run the relevant cases before and after your
change with `cargo bench --bench codecs`. Use
`cargo bench --bench codecs -- --test` for a quick correctness smoke test.
See [the benchmark guide](benches/README.md) for baseline commands, comparison
libraries, workloads, and reporting requirements. Include your environment and
measurements in the pull request rather than relying on shared CI runner timings.

## Commits

Keep each commit focused on a single change with a clear subject describing what it does. Follow [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/), matching recent history:

* `feat(nbt): decode under DecodeOptions byte, value and depth budgets`
* `fix(nbt): read and write big-endian strings as Java modified UTF-8`
* `refactor: name limit errors <What>Exceeded instead of TooLarge, TooLong or TooMany`

Additional guidelines:

* Put formatting-only changes in their own commit.
* The message names the author's intent and nothing else: no tool or assistant attribution lines.

## Reporting Bugs and Proposing Features

Open an issue on [GitHub](https://github.com/bedrock-crustaceans/nbtx/issues) and include:

* Reproduction steps
* Expected versus actual behavior
* Your operating system and Rust version
* Enabled Cargo features and wire variant (`BigEndian`, `LittleEndian`, `VarintEndian`, or `snbt`), if applicable

## Community

Join the discussion on [Discord](https://discord.com/invite/VCVcrvt3JC).
