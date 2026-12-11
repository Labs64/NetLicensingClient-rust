---
name: build-and-test
description: Use when building or testing the NetLicensing Rust client (NetLicensingClient-rust) - toolchain, commands, features and what needs permission.
---

# Build and test: NetLicensing Rust client

## Toolchain

- Rust 1.85 or newer (`rust-version` in `Cargo.toml`); CI also builds on 1.85 itself.
- The `signature` feature (default) adds `roxmltree`, `base64` and `aws-lc-rs`. `aws-lc-rs` is built anyway by rustls
  for reqwest, so the feature adds no new crypto library.

## Commands

Run from the repository root, as CI does (`.github/workflows/netlicensing-rust-ci.yml`):

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo clippy --all-targets --no-default-features -- -D warnings
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
    cargo test                                   # unit, integration, doc and README tests
    cargo test --no-default-features
    cargo llvm-cov --fail-under-lines 90         # coverage gate (CI installs cargo-llvm-cov)
    cargo test --doc                             # llvm-cov skips the doctests

- `missing_docs` is on: every public item needs a doc comment, test crates a `//!` line.
- The README examples compile as doctests (`ReadmeDoctests` in `src/lib.rs`).
- The tests need no network: `httpmock` serves the responses. `tests/signature.rs` checks two responses signed by
  NetLicensing (`tests/fixtures/validation-2020.xml` from the Java/Kotlin tests, `validation-2026.xml` from the live
  API). Only their public keys are in the repository.
- A local Homebrew Rust has no `llvm-tools`, so coverage runs in CI.

## Ask first

- `cargo run --example demo` creates and deletes products, licensees and tokens on the shared public demo account;
  CI runs it too. Say so before running it; see the data-checks skill.
- The release workflow (`netlicensing-rust-release.yml`) publishes to crates.io, which cannot be undone (only
  yanked), and creates a public tag and release.
