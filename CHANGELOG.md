# Changelog

All notable changes to `spatie-laravel-analytics` will be documented in this file.

## 0.1.6 - Unreleased

- Require Package Tools >=0.1.10, <1.0 and Laravel Rust >=0.3.0, <1.0. Laravel Rust 0.1 and 0.2 are no longer supported.
- Use `Package<Config>` internally so nested package providers have distinct identities. The public `impl ServiceProvider` return type is unchanged.
- Test Laravel Rust 0.3, 0.4 and latest without older Package Tools pins.

## 0.1.5 - 2026-12-14

- Update sha2 to 0.11.3 while preserving existing lowercase SHA-256 report cache keys.
- Update jsonwebtoken to 12.0.0 and enable its RustCrypto provider for service-account RSA signing.

## 0.1.4 - 2026-12-07

- Require serde_json 1.0.157 or later to address RUSTSEC-2026-0649 and RUSTSEC-2026-0650.

## 0.1.3 - Unreleased

- Allow Laravel Rust and package-tools releases below 1.0 while retaining the existing minimum versions.
- Add lowest/latest Laravel Rust compatibility checks and refresh the yanked pin-project-lite lockfile dependency.

## 0.1.2 - 2026-12-01

- Preserve native testing defaults when setting fixture environment variables, and verify host-route injection of an application replacement without loading package credentials.
- Document explicit provider registration, individual config overrides and application binding precedence in the README and v1 guides. Production APIs and behavior are unchanged.

## 0.1.1 - 2026-12-01

- Use a dedicated Laravel HTTP client for OAuth and reports, supporting native fakes, redacted logging and tracing without redirects or retries.
- Sign OAuth assertions using the application clock while retaining monotonic token renewal and existing report/cache behavior.
- Report requests now require an application scope. Transport errors wrap `laravel::http::client::Error`; `Error::Clock` wraps `TryFromIntError` for dates before the Unix epoch.
- Add frozen-clock, native HTTP fake, redirect and failure regression coverage.

## 0.1.0

- Add an opt-in package-tools provider with environment-backed config and lazy client resolution.
- Add fluent query options while retaining direct field access.
- Replace string configuration/report failures with `ConfigurationError` and `ReportError`; add a separate clock error.
- Avoid copying decoded dimension strings and cloning configuration during client construction.
- Make zero cache lifetime skip cache-store resolution.
- Rewrite setup and usage guides as task lists with executable examples; enable selected pedantic Clippy checks.
- Rename the Cargo package to `spatie-laravel-analytics`, retaining `spatie_analytics` imports.
- Add visitors by page title and date, browsers, operating systems, and user types.
- Add custom and realtime queries, filters, sorting, and typed custom report values.
- Add native environment-backed config sections and credential storage disks.
- Add property switching without rebuilding authentication.
- Add typed GA4 daily, period-total, page, referrer, and country reports.
- Add service-account OAuth authentication and explicit error handling.
- Add pagination and optional real framework report caching.
