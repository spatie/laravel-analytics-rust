---
title: Installation
weight: 3
---

## Install the crate

- Requires Rust 1.99 or newer, Tokio, `laravel-rust >=0.3.0, <1.0`, and `spatie-laravel-package-tools >=0.1.10, <1.0`.
- Install version 0.1.6 from crates.io.
- Framework default features are disabled. Enable any additional framework features in your application.

```toml
[dependencies]
spatie-laravel-analytics = "0.1.6"
laravel-rust = { version = ">=0.3.0, <1.0", default-features = false }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## Upgrade from 0.1.0

Version 0.1.1 includes API changes despite its patch version:

- Run all report requests inside a Laravel request, command or `app.scope(...)`, including clients constructed directly from credentials.
- `Error::AuthenticationTransport` and `Error::Transport` now contain `laravel::http::client::Error`, not `reqwest::Error`. `Error::Clock` now contains `std::num::TryFromIntError`, not `SystemTimeError`. Update code that inspects these sources.
- OAuth assertions use the application clock. Freeze or travel time only when the token endpoint is faked. Token renewal still uses monotonic elapsed time.

## Give the service account access

1. Enable the Google Analytics Data API in the service account's Google Cloud project.
2. Create a service-account JSON key. Grant its `client_email` at least Viewer access to the GA4 property.
3. Use the numeric property ID, not a `G-...` measurement ID.
4. Store the key on a private storage disk or secret mount, outside your repository and public assets.

## Register the package

- Add `service_provider()` to load environment-backed configuration and register a lazy `Analytics` singleton using package-tools.
- Registration and boot do not read credentials or contact Google. The first resolution reads the configured storage disk; the first report exchanges a token.
- Application configuration and service bindings override the provider's defaults.

Registration belongs in the consuming application's `src/app.rs`. Adding the Cargo dependency alone does not register the provider. Package config runs before application config; service factories use the final settings. Change individual fields without replacing the rest of the section:

```rust
use spatie_analytics::{Config, service_provider};

let app = laravel::Application::configure()
    .with_config(|config, _| {
        config.section_mut::<Config>().cache_lifetime_in_minutes = 60;
    })
    .with_providers(|providers| { providers.add(service_provider()); })
    .create();
# assert_eq!(app.config().section::<Config>().cache_lifetime_in_minutes, 60);
# assert_eq!(app.config().section::<Config>().credentials_disk, "local");
```

Application callbacks run after providers regardless of their position in the builder chain. To replace the client entirely, register your own `Analytics` instance or singleton in `with_services`. The provider's credential-loading factory will not run for a replacement binding. The package does not register models, queue jobs, routes or middleware.

```rust
# #[tokio::main]
# async fn main() -> laravel::Result<()> {
use spatie_analytics::{Config, service_provider};

let app = laravel::Application::configure()
    .with_providers(|providers| { providers.add(service_provider()); })
    .create();
app.boot().await?;
# assert_eq!(app.config().section::<Config>().credentials_disk, "local");
# Ok(())
# }
```

- `ANALYTICS_PROPERTY_ID`: numeric property ID, required when constructing or resolving a client.
- `ANALYTICS_CREDENTIALS_DISK`: private storage disk, default `local`.
- `ANALYTICS_CREDENTIALS_PATH`: disk-relative path, default `analytics/service-account-credentials.json`.
- `ANALYTICS_CACHE_STORE`: optional named cache store. Unset disables report caching.
- `ANALYTICS_CACHE_LIFETIME_IN_MINUTES`: default 1440. Zero disables caching without resolving the cache store.

Resolve inside an application scope, request, or command. This example compiles but needs a configured property and service-account file to execute:

```rust,no_run
# async fn example(app: &laravel::Application) -> laravel::Result<()> {
use spatie_analytics::Analytics;

app.scope(async || {
    let analytics = laravel::container::resolve::<Analytics>().await?;
    assert!(!analytics.property_id().is_empty());
    Ok::<_, laravel::Error>(())
}).await?;
# Ok(())
# }
```

## Construct a client directly

- `Analytics::from_service_account_file(config, path)` reads a secret mount.
- `Analytics::from_service_account_json(config, json)` accepts caller-supplied secret JSON.
- `Analytics::from_config(config).await` reads framework storage and attaches the configured cache. It needs an application scope.
- Direct file and JSON constructors validate credentials without network access. They do not attach a cache from config; use `with_cache` explicitly.
- No constructor searches gcloud credentials or the metadata service.

All report requests require an active Laravel application scope, including clients constructed from a file or JSON. Use a request or command's existing scope, or wrap the operation in `app.scope(async || { ... }).await`. Construction alone does not require a scope.

## HTTP and authentication

- Defaults are Google's GA4 v1beta endpoint, a 30-second request timeout, and 10,000 rows per page.
- `Config::page_size` accepts 1 through 250,000. `Config::timeout` requires a positive duration. Waiting for another task's token exchange is outside that timeout.
- `Config::endpoint` accepts a trusted HTTPS origin or loopback HTTP origin for fixtures, without credentials, paths, queries, or fragments.
- Treat the credential JSON's `token_uri` as trusted configuration: it receives the signed assertion. HTTPS is required except for loopback fixtures. Neither HTTP transport follows redirects.
- OAuth and report requests share a dedicated native HTTP client with Laravel's redacted logging, tracing and `client::fake()` support. Application-wide HTTP client hooks do not change this dedicated client's policies.
- Authentication requests only `https://www.googleapis.com/auth/analytics.readonly`. Signed assertions use `laravel::now()`; tests can freeze or travel the application clock. Keep the system clock synchronized in production and never freeze it while contacting the real token endpoint.
- OAuth request and response bodies contain credentials. Do not log those bodies in application middleware.
- Clones share the HTTP pool and token cache. Concurrent reports serialize token exchanges; tokens renew within 20 seconds of expiry. Separately constructed clients have separate token caches.
- Authentication and report failures propagate. No request retries automatically; the application chooses its backoff policy.

## Framework cache

- Pass a `laravel::cache::Repository` and `Duration` to `with_cache`. Zero disables caching.
- Use cache repositories inside an application scope, request, or command. The framework panics outside its application context.
- Keys separate service accounts, token and report origins, properties, result types, query options, dates, limits, and offsets.
- Successful empty reports are cached. Errors and partially fetched reports are not. Cache errors propagate.
- The memory store is process-local. Configure a shared store for multi-process deployments. Cache expiry uses the framework clock; token reuse/renewal uses monotonic elapsed time and is unaffected by time travel.
- Applications own stale-on-error and refresh coordination policies.
