# Retrieve Google Analytics data in Rust

[![Tests](https://img.shields.io/github/actions/workflow/status/spatie/laravel-analytics-rust/ci.yml?branch=main&style=flat-square)](https://github.com/spatie/laravel-analytics-rust/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square)](https://github.com/spatie/laravel-analytics-rust/blob/main/LICENSE.md)

Fetch GA4 visitors and pageviews by page or date, period totals, most visited pages, referrers, browsers, countries, operating systems, and user types. Custom queries support filters and sorting. Realtime reports use explicit minute ranges. Service-account authentication requests only read access and reuses tokens until renewal.

Use native typed configuration, storage disks for credentials, and optional cache repositories. Credentials and service registration stay application-owned.

This crate is not published to crates.io. Install it from a checkout or a pinned Git revision.

## Support us

[<img src="https://spatie.be/github-ad-image/laravel-analytics-rust.jpg" alt="Support Spatie's open source work" width="419px" />](https://spatie.be/github-ad-click/laravel-analytics-rust)

We invest a lot of resources into creating [best in class open source packages](https://spatie.be/open-source). You can support us by [buying one of our paid products](https://spatie.be/open-source/support-us).

We highly appreciate you sending us a postcard from your hometown, mentioning which of our package(s) you are using. You'll find our address on [our contact page](https://spatie.be/about-us). We publish all received postcards on [our virtual postcard wall](https://spatie.be/open-source/postcards).

## Installation

Requires Rust 1.99 or newer and `laravel-rust =0.1.0`. Use a local checkout:

```toml
[dependencies]
spatie-laravel-analytics = { path = "../laravel-analytics-rust" }
```

## Usage

The following example compiles but needs a service-account file and property access to run. Supply `today` in your GA4 property's timezone.

```rust,no_run
# async fn example(today: spatie_analytics::Date) -> Result<(), spatie_analytics::Error> {
use spatie_analytics::{Analytics, Config, Period};

let analytics = Analytics::from_service_account_file(
    Config::new("123456789")?,
    "/run/secrets/analytics-service-account.json",
)?;
let pages = analytics
    .fetch_most_visited_pages(Period::days(30, today)?, 200, 0)
    .await?;
# let _ = pages;
# Ok(())
# }
```

`Period::days(30, today)` includes 31 calendar dates. Daily users are not additive across dates; use `fetch_period_totals` for distinct active users over a whole period. Errors remain errors, not empty reports.

See [setup](docs/installation-and-setup.md) for Google access requirements and [usage](docs/usage.md) for caching and report types.

## Testing

```sh
cargo test --locked --all-targets --all-features
cargo test --locked --doc --all-features
```

See [all quality checks](https://github.com/spatie/laravel-analytics-rust/blob/main/docs/testing.md). The README and Markdown guides are tested by rustdoc, including setup on hidden `# ` lines.

## Changelog

See [CHANGELOG.md](https://github.com/spatie/laravel-analytics-rust/blob/main/CHANGELOG.md).

## Contributing

See [CONTRIBUTING.md](https://github.com/spatie/laravel-analytics-rust/blob/main/CONTRIBUTING.md) and the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/).

Using an AI coding agent? Load Apollo's [rust-best-practices skill](https://github.com/apollographql/skills/tree/main/skills/rust-best-practices) when writing or reviewing code in this package.

## Security Vulnerabilities

Report vulnerabilities privately using the instructions in [SECURITY.md](https://github.com/spatie/laravel-analytics-rust/blob/main/SECURITY.md).

## Credits

- [Freek Van der Herten](https://github.com/freekmurze)
- [All contributors](https://github.com/spatie/laravel-analytics-rust/graphs/contributors)

## License

The MIT License (MIT). See [LICENSE.md](https://github.com/spatie/laravel-analytics-rust/blob/main/LICENSE.md).
