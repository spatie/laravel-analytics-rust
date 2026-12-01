# Retrieve Google Analytics data in Rust

[![Tests](https://img.shields.io/github/actions/workflow/status/spatie/laravel-analytics-rust/ci.yml?branch=main&style=flat-square)](https://github.com/spatie/laravel-analytics-rust/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square)](LICENSE.md)

Fetch GA4 visitors, pageviews, most visited pages and other reports. Build custom queries with filters and sorting, or request realtime reports.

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

Supply `today` in your GA4 property's timezone. The example needs a service account with access to that property and runs inside a Laravel request, command or `app.scope(...)`. OAuth and reports use a dedicated native HTTP client, so Laravel's HTTP fakes intercept both.

## Support us

[<img src="https://spatie.be/github-ad-image/laravel-analytics-rust.jpg" width="419px" />](https://spatie.be/github-ad-click/laravel-analytics-rust)

We invest a lot of resources into creating [best in class open source packages](https://spatie.be/open-source). You can support us by [buying one of our paid products](https://spatie.be/open-source/support-us).

We highly appreciate you sending us a postcard from your hometown, mentioning which of our package(s) you are using. You'll find our address on [our contact page](https://spatie.be/about-us). We publish all received postcards on [our virtual postcard wall](https://spatie.be/open-source/postcards).

## Documentation

All documentation is available [on our documentation site](https://spatie.be/docs/laravel-analytics-rust/v1/introduction).

You can install the package with Cargo:

```sh
cargo add spatie-laravel-analytics
```

Register the provider in your application's `src/app.rs`; adding the crate alone does not register its services:

```rust
use spatie_analytics::{Config, service_provider};

let app = laravel::Application::configure()
    .with_providers(|providers| { providers.add(service_provider()); })
    .with_config(|config, _| {
        config.section_mut::<Config>().cache_lifetime_in_minutes = 60;
    })
    .create();
# assert_eq!(app.config().section::<Config>().cache_lifetime_in_minutes, 60);
```

Set `ANALYTICS_PROPERTY_ID` and store your service-account JSON on the configured private disk. The provider loads credentials only when resolving `Analytics`, not during boot. Application config and `with_services` bindings take precedence over package defaults. See the installation guide for storage and credential settings.

## Testing

```sh
cargo test --locked --all-targets --all-features
cargo test --locked --doc --all-features
```

## Changelog

Please see [CHANGELOG](CHANGELOG.md) for more information on what has changed recently.

## Contributing

Please see [CONTRIBUTING](CONTRIBUTING.md) for details.

## Security vulnerabilities

Please review [our security policy](SECURITY.md) on how to report security vulnerabilities.

## Credits

- [Freek Van der Herten](https://github.com/freekmurze)
- [All Contributors](https://github.com/spatie/laravel-analytics-rust/graphs/contributors)

## License

The MIT License (MIT). Please see [License File](LICENSE.md) for more information.
