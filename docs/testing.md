---
title: Testing
weight: 5
---

- Run these checks from the package directory:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo test --locked --doc --all-features
cargo doc --locked --no-deps --all-features
cargo package --locked --allow-dirty --list
```

- CI sets both `RUSTFLAGS` and `RUSTDOCFLAGS` to `-D warnings`. Use the same values locally for warning-free compilation and rustdoc.
- In POSIX shells, prefix commands with `RUSTDOCFLAGS='-D warnings'`. In PowerShell, first run `$env:RUSTDOCFLAGS = '-D warnings'`.
- Clippy includes all default checks and selected pedantic checks for unnecessary clones, closure/method syntax, unused receivers, and ignored consuming builders.
- `cargo package --list` checks the source file selection. CI copies those files to a clean directory and runs integration tests and doctests again. `cargo package --locked` verifies a registry archive without publishing it.
- README.md and all Markdown guides participate in rustdoc tests. Hidden `# ` setup lines compile; runnable examples assert their results. Credential-dependent `no_run` examples compile without execution.

- Check the minimum supported Rust version:

```sh
rustup toolchain install 1.99.0 --profile minimal
cargo +1.99.0 test --locked --all-targets --all-features
cargo +1.99.0 test --locked --doc --all-features
```

- Check security advisories:

```sh
cargo install cargo-audit --locked
cargo audit
```

- CI runs stable checks on Linux, macOS and Windows, and MSRV and audit checks on Linux. Auditing requires access to the RustSec advisory database.

## Native HTTP fake and clock

Both the OAuth exchange and reports use Laravel's HTTP client. Keep a fake handle alive inside the application's scope. The following example uses a synthetic service account and report for `spatie.be`; it never contacts Google:

```rust
# #[tokio::main]
# async fn main() -> Result<(), Box<dyn std::error::Error>> {
use laravel::http::client;
use serde_json::json;
use spatie_analytics::{Analytics, Config, Date, Period};

let app = laravel::Application::configure()
    .for_testing(env!("CARGO_MANIFEST_DIR"))
    .create();
app.boot().await.unwrap();
app.scope(async || {
    let http = client::fake()
        .with("https://oauth2.googleapis.com/token", json!({
            "access_token":"test-token", "token_type":"Bearer", "expires_in":3600
        }))
        .with("*:runReport", json!({
            "dimensionHeaders":[{"name":"pageTitle"},{"name":"fullPageUrl"}],
            "metricHeaders":[{"name":"screenPageViews"}],
            "rows":[{"dimensionValues":[{"value":"Spatie"},{"value":"spatie.be"}],
                "metricValues":[{"value":"37"}]}], "rowCount":1
        }))
        .prevent_stray_requests();
    app.travel_to("2000-01-01T00:00:00Z".parse::<laravel::time::Timestamp>()?);
    app.freeze_time();
# let credentials = json!({"type":concat!("service", "_account"), "client_email":"fixture@spatie.be", "private_key":include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/service-account-test.pem")), "token_uri":"https://oauth2.googleapis.com/token"}).to_string();
    let analytics = Analytics::from_service_account_json(Config::new("123456789")?, &credentials)?;
    let pages = analytics.fetch_most_visited_pages(
        Period::days(7, Date::new(2000, 1, 1)?)?, 10, 0,
    ).await?;

    assert_eq!(pages[0].full_page_url, "spatie.be");
    assert_eq!(pages[0].screen_page_views, 37);
    http.assert_sent_count(2);
    Ok::<_, Box<dyn std::error::Error>>(())
}).await?;
# Ok(())
# }
```

Freeze time only with a fake token endpoint. OAuth assertions use the application clock, while token reuse uses monotonic elapsed time. Moving the application clock expires report-cache entries without expiring an otherwise reusable token.

## Local HTTP coverage

- `tests/analytics.rs` uses loopback OAuth and GA4 endpoints. It verifies signed JWT claims, bearer headers, token reuse/renewal, pagination, typed results, malformed responses, API errors, and timeouts.
- Native fake tests verify exact signed claims at a frozen date, report-cache expiry, OAuth/report error classification and single-attempt requests. Loopback redirects verify that neither endpoint forwards credentials.
- Framework tests boot `laravel-rust >=0.1.0, <1.0` and exercise container resolution, memory-cache hits, expiry, and error recovery.
- `tests/core_reports.rs` covers named reports, fluent custom queries, filters and ordering, realtime fields, and property switching. Native `storage::fake`, cache, and clock helpers replace external resources.
- Provider tests cover lazy credential loading, shared client resolution, environment settings, and application overrides. Disabled-cache tests verify that zero lifetime never resolves a store.
- Build each test application with `Application::configure().for_testing(env!("CARGO_MANIFEST_DIR"))` before registering the provider. Do not share a booted application between tests. `for_testing` supplies the testing environment, a fresh encryption key and in-memory defaults for unset services.
- Add fixture settings with `with_env` or `with_envs`. Calling `replace_env` after `for_testing` discards the testing environment and its generated defaults.
- A host API route injects an application-bound `Analytics` while package configuration is deliberately invalid. This checks that `with_services` overrides the package factory even when the callback appears before `with_providers`, without reading credentials or making HTTP requests.
- The generated PEM fixtures have never been registered with Google. All tests run without Google credentials or requests to Google.

## Credentialed validation

- No live GA4 account has been tested. Fixtures establish protocol behavior, not account permissions, quota, or historical data.
- Credentialed validation requires separate authorization and an approved non-production property. Do not point these tests at production.
