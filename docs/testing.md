---
title: Testing
weight: 5
---

Run these checks from the package directory:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo test --locked --doc --all-features
cargo doc --locked --no-deps --all-features
cargo package --locked --allow-dirty
```

Set `RUSTDOCFLAGS` to `-D warnings` when running the documentation commands. In POSIX shells, prefix each command with `RUSTDOCFLAGS='-D warnings'`. In PowerShell, first run `$env:RUSTDOCFLAGS = '-D warnings'`.

README.md and all Markdown pages in docs/ participate in rustdoc tests. Setup lines prefixed with `# ` compile and execute but are hidden in rendered rustdoc. Assertions check the examples' results.

Check the minimum supported Rust version:

```sh
rustup toolchain install 1.99.0 --profile minimal
cargo +1.99.0 test --locked --all-targets --all-features
cargo +1.99.0 test --locked --doc --all-features
```

Check security advisories:

```sh
cargo install cargo-audit --locked
cargo audit
```

CI runs stable checks on Linux, macOS and Windows, and the MSRV and audit checks on Linux. An audit requires access to the RustSec advisory database.

## Local HTTP coverage

`tests/analytics.rs` runs synthetic OAuth and GA4 endpoints on loopback. It verifies the RSA signature and JWT issuer, audience, scope and lifetime, bearer headers, token reuse/renewal, report bodies, typed results, pagination, malformed responses, API errors and timeouts. Framework tests boot the real `laravel-rust =0.1.0` application and exercise container resolution, memory-cache hits, expiry and error recovery. They do not emulate or replace the framework.

`tests/core_reports.rs` covers the named report scenarios, custom query casting and ordering, filters, realtime request fields, and property switching. Its `#[laravel::test]` cases use native typed config, `storage::fake`, the memory cache and the framework clock. They check cache serialization, expiry, disabled caching and missing credentials.

The PEM files in `tests/fixtures` are generated test keys, not Google credentials. They have never been registered with Google. All regular tests are credential-free and make no requests to Google. Documentation marked `no_run` compiles but does not execute credential-dependent operations.

## Credentialed validation

No live GA4 account has been tested. Local fixtures establish request/response and authentication protocol behavior, not whether a particular account has a valid key, an enabled Data API, property access, sufficient quota, or expected historical data. Credentialed validation requires separate authorization and an approved non-production property. Do not point these tests at a production analytics account.
