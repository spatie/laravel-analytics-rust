---
title: Installation
weight: 3
---

Requires Rust 1.99 or newer, Tokio, HTTPS access to Google's OAuth and Analytics Data API endpoints, and the real `laravel-rust =0.1.0` framework. No replacement framework is bundled. The default framework features are disabled; the application enables any additional features it needs.

Use a path dependency from a local checkout, or a Git dependency pinned to a reviewed revision. This crate is not published to crates.io.

```toml
[dependencies]
spatie-laravel-analytics = { path = "../laravel-analytics-rust" }
laravel-rust = { version = "=0.1.0", default-features = false }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## Google access

Enable the Google Analytics Data API in the service account's Google Cloud project. Create a service-account JSON key and grant its `client_email` at least Viewer access to the GA4 property. Use the numeric property ID, not a `G-...` measurement ID or a Universal Analytics view ID.

Keep the JSON file in a secret mount outside the repository. Pass its path to `Analytics::from_service_account_file`, or pass secret JSON to `from_service_account_json`. Both validate credentials before returning. They make no network request until the first report. Neither searches environment variables, gcloud credentials, nor the metadata service.

The account requests `https://www.googleapis.com/auth/analytics.readonly`. Keep the machine clock synchronized for signed assertions. Treat the JSON's `token_uri` as trusted configuration; it determines where the signed assertion is sent. HTTPS is required except for loopback HTTP fixture servers. Do not enable credential/body tracing in application HTTP middleware.

## HTTP and authentication

`Config::new(property_id)` uses Google's GA4 v1beta endpoint, a 30-second timeout, and 10,000 rows per page. `page_size` accepts 1 through 250,000. `timeout` sets a positive timeout per report or OAuth HTTP request; waiting for another task's token exchange is not included. `endpoint` accepts a trusted HTTPS origin or loopback HTTP origin for fixtures; it does not accept credentials, paths, query strings, or fragments. Neither HTTP transport follows redirects.

Cloned clients share the HTTP pool and the service-account token cache. A new client has its own token cache. `jsonwebtoken` signs RS256 assertions; the token cache renews within 20 seconds of expiry and serializes concurrent token exchanges. Authentication failures and timeouts propagate to the caller. Token and report requests are not automatically retried; callers can back off on quota or transient failures without hiding configuration and permission failures.

The transport supports `runReport` and `runRealtimeReport`. It uses `jsonwebtoken` for RS256 signing and reqwest for OAuth and reports. No cryptographic signing implementation is maintained here.

## Typed configuration and storage

`Config` derives the framework's native `laravel::config::Section`. Its environment settings are:

- `ANALYTICS_PROPERTY_ID`: numeric property ID. Required when constructing a client.
- `ANALYTICS_CREDENTIALS_DISK`: a configured private storage disk. Defaults to `local`.
- `ANALYTICS_CREDENTIALS_PATH`: disk-relative path. Defaults to `analytics/service-account-credentials.json`.
- `ANALYTICS_CACHE_STORE`: optional named cache store. Unset means no report cache.
- `ANALYTICS_CACHE_LIFETIME_IN_MINUTES`: successful report lifetime, default 1440 minutes. Zero disables caching.

Load the package's config section in `with_config` using `Config::from_env`, or supply your own typed `Config` with `config.set(...)`. Neither operation loads credentials or makes network requests. Calling `Analytics::from_config` explicitly reads the selected storage disk and attaches the selected cache store. Do this inside an application scope, service factory, request, or command.

```rust,no_run
# async fn example() -> Result<(), Box<dyn std::error::Error>> {
use spatie_analytics::{Analytics, Config};

let app = laravel::Application::configure()
    .with_config(|config, env| { config.set(Config::from_env(env)); })
    .create();
app.boot().await.unwrap();
app.scope(async || {
    let config = app.config().section::<Config>().clone();
    Analytics::from_config(config).await
}).await?;
# Ok(())
# }
```

Keep the selected disk private. Do not place service-account JSON on a public disk. Direct file and JSON constructors remain available for secret mounts and caller-supplied credentials. They do not read storage or attach a cache from config; use `with_cache` explicitly with those constructors.

There is no automatic service provider, credential discovery, or package install command. The application chooses the client lifetime, disk and cache. Register a configured client with the native container when sharing it between handlers.

## Framework cache

Pass a real `laravel::cache::Repository` and a `std::time::Duration` to `with_cache`. Zero TTL disables caching. Caching is otherwise opt-in. Use repositories only within an application context, such as a request, command, or `Application::scope`; the framework panics when repositories are used outside that context.

Report keys include service-account identity, token and report origins, property, report dimensions/metrics, dates, result limit, and offset. Successful empty reports are cached. Errors and partially fetched reports are not. Cache read/write errors propagate. There is no stale-on-error or single-flight policy in this package. Applications can retain a separate last-known-good popular-post list and coordinate refresh jobs if needed.
