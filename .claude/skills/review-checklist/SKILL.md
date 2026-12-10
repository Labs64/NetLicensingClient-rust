---
name: review-checklist
description: Use when reviewing a change to the NetLicensing Rust client (NetLicensingClient-rust) - lists its risk areas, compatibility promises and recurring defects to check in every review.
---

# Review checklist: NetLicensing Rust client

The source of truth for the API is the OpenAPI spec:
https://netlicensing.io/NetLicensing-API/v2.x/netlicensing.yaml. Check names, paths, enum values, roles and error
ids against it, not against memory or another client.

## Security model

- Credentials: `api_key` (Basic user `apiKey`) wins over `username`/`password`. Both are masked in `Debug`, as are
  `Token::private_key` and token numbers in error paths (`token/***`).
- Signatures (`src/signature.rs`, feature `signature`): NetLicensing signs only XML validation responses, and only
  for an API key with a `privateKey`. With `Config::public_key` set, `validate` asks for XML and fails closed when
  the response is unsigned or does not verify; `public_key` without `api_key` is refused at build time.
  `validate_offline` always needs the key.
- The check accepts exactly: one `ds:Signature`, child of the root; C14N 1.0 (with or without comments) for
  SignedInfo; RSA-SHA1/256/384/512 with 2048 to 8192 bit keys; one `Reference` with `URI=""` and the enveloped
  transform (optionally followed by C14N); the configured key only, never `ds:KeyInfo`. Keep all of them.
- The result is parsed from the canonical bytes that were digested, never from the input: comments and anything
  outside the signed data cannot reach the caller. Keep that.
- Every XML parse disallows DTDs and limits the node count. Namespace prefixes bound to the same URI are refused
  (roxmltree keeps no element prefixes).
- TLS certificates are always verified; there is deliberately no opt-out (code scanning alert
  rust/disabled-certificate-check). Tests use plain HTTP mock servers instead.
- Never commit private keys or real API keys. The demo generates its key pair at run time.

## Compatibility promises

- Rust 1.85 (`rust-version`); CI builds on it. 0.x: breaking changes go in a minor version and in the release notes
  under "Behaviour change".
- `src/entity.rs` decides which operations exist per entity, following the spec (for example no delete for
  transactions, no cascade for bundles and notifications, no update for tokens). A new operation must exist in
  the spec.
- Entities send only the fields that are set (all `Option`); read-only fields carry `skip_serializing`. Unknown
  properties land in `extra`; only scalars from `extra` are sent back.
- Every failure is an `Error` variant; nothing panics on server data. `Error` is `#[non_exhaustive]`.

## API contracts that are easy to get wrong

- A missing entity is HTTP 400 with `NotFoundException`, not 404. Some errors are HTML (pricing table): no error id.
- Every unknown form field becomes a custom property: a typo in a field name is stored silently, which is why the
  models use `rename_all = "camelCase"` and explicit renames (`successURL`, `datecreated`).
- `sendorderconfirmation` sends a real e-mail: never call it in tests or the demo; it is never retried.
- Only idempotent requests are retried on 408/429/5xx; writes only when the connection was never made.

## Release

- The version is in `Cargo.toml` (sent in the User-Agent). Bump it on master, then run
  `netlicensing-rust-release.yml` by hand: CI, crates.io publish with the `CARGO_REGISTRY_TOKEN` secret of the `crates` environment, tag and GitHub release with
  generated notes. Edit the notes into "New", "Fixed", "Behaviour change". No CHANGELOG.md.
