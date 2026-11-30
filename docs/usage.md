---
title: Usage
weight: 4
---

## Date periods

Periods use `Date` (re-exported from `jiff::civil`, also used by the framework) and include both endpoints in the property's timezone. Supply today's date explicitly so server timezone and midnight races cannot change a report's dates.

```rust
# fn main() -> Result<(), spatie_analytics::Error> {
use spatie_analytics::{Date, Period};

let today: Date = "2024-03-31".parse().unwrap();
assert_eq!(Period::days(0, today)?.start_date(), today);
assert_eq!(Period::months(1, today)?.start_date().to_string(), "2024-02-29");
assert!(Period::create(today, "2024-03-30".parse().unwrap()).is_err());
# Ok(())
# }
```

`days(n, today)` includes today and the preceding n days. `months` and `years` use calendar arithmetic, clamping to the last valid day of a shorter month. Invalid order and date overflow return `Error::Configuration`.

## Reports

The following example compiles but requires configured credentials and a GA4 property to execute:

```rust,no_run
# use spatie_analytics::{Analytics, Error, Period};
# async fn reports(analytics: &Analytics, period: Period) -> Result<(), Error> {
let daily = analytics.fetch_total_visitors_and_page_views(period, 31, 0).await?;
let totals = analytics.fetch_period_totals(period).await?;
let pages = analytics.fetch_most_visited_pages(period, 200, 0).await?;
let referrers = analytics.fetch_top_referrers(period, 20, 0).await?;
let countries = analytics.fetch_top_countries(period, 15, 0).await?;
let visitors = analytics.fetch_visitors_and_page_views(period, 10, 0).await?;
let by_date = analytics.fetch_visitors_and_page_views_by_date(period, 10, 0).await?;
let browsers = analytics.fetch_top_browsers(period, 10, 0).await?;
let systems = analytics.fetch_top_operating_systems(period, 10, 0).await?;
let user_types = analytics.fetch_user_types(period).await?;
# let _ = (daily, totals, pages, referrers, countries, visitors, by_date, browsers, systems, user_types);
# Ok(())
# }
```

- `DailyVisitorsAndPageViews` has `date`, `active_users`, and `screen_page_views`. Rows are oldest first. Missing dates stay missing. Summing daily active users counts returning users on each day, not once for the period.
- `VisitorsAndPageViews` has period-wide `active_users` and `screen_page_views`. GA4 deduplicates period users. A successful empty response yields zero counts.
- `MostVisitedPage` has `page_title`, `full_page_url`, and `screen_page_views`. GA4 URLs may omit the scheme and contain query strings. Title changes and URL variants remain separate rows.
- `Referrer` has `page_referrer` and `screen_page_views`. An empty referring URL is valid.
- `Country` has `country` and `screen_page_views`. Labels such as `(not set)` are preserved.
- `PageVisitorsAndPageViews` has `page_title`, `active_users`, and `screen_page_views`.
- `DailyPageVisitorsAndPageViews` adds `date`, with rows oldest first.
- `Browser` and `OperatingSystem` have their respective labels and `screen_page_views`.
- `UserType` has `new_vs_returning` and `active_users`.

Ranked reports order by pageviews descending with dimension tie-breakers. Counts are `u64`, and malformed or negative counts return errors. `max_results` is a positive `u32`; `offset` is a zero-based `u64` constrained to Google's signed int64 range. The client follows pages until that maximum or `rowCount` is reached, including when Google returns a short intermediate page. Each page is a separate request, not a snapshot transaction; changing GA4 data can shift rows between requests.

For popular posts, request a wider page window, extract post IDs from URL paths, combine URL variants by post ID, then sort the summed pageviews. Look up only published posts. That mapping belongs to the application. Keep its last-known-good IDs in a separate cache so an unavailable report does not clear the public list.

## Registering a shared service

This example compiles but needs a service-account file to execute. Store the configured client in the application's real service container. Attach a named cache repository inside application scope:

```rust,no_run
# async fn example() -> Result<(), Box<dyn std::error::Error>> {
use std::time::Duration;
use spatie_analytics::{Analytics, Config};

let analytics = Analytics::from_service_account_file(
    Config::new("123456789")?,
    "/run/secrets/analytics-service-account.json",
)?;
let app = laravel::Application::configure()
    .with_services(move |services| { services.instance(analytics.clone()); })
    .create();
app.boot().await.unwrap();

app.scope(async || {
    let analytics = laravel::container::resolve::<Analytics>().await.unwrap();
    let analytics = (*analytics).clone().with_cache(
        laravel::cache::store("memory").unwrap(),
        Duration::from_secs(3600),
    );
    assert_eq!(analytics.property_id(), "123456789");
}).await;
# Ok(())
# }
```

`memory` caches only within one process; select an application-configured persistent/shared store for multi-process deployments. Cache lifetime is measured by the framework clock. OAuth expiry uses real time, not the framework's test clock.

## Errors

All report methods return `Result<_, spatie_analytics::Error>`. API failures retain HTTP status, Google status/message, and numeric Retry-After seconds. Authentication, transport, JSON, invalid report, configuration, credential-file, and cache errors have separate variants. A missing credential file or invalid key fails construction; missing property permissions fail the report request. No error becomes an empty report. Applications choose whether to retry, serve stale data, or log a failure.

## Custom queries

Use `Query` when a named report does not cover the requested columns. The result is a list of maps keyed by column name. `ReportValue` distinguishes dates, counts, and strings. Known user/pageview metrics become nonnegative counts; `date` becomes a calendar date. Unknown columns, including decimal metrics, retain their GA4 string representation.

```rust,no_run
# use spatie_analytics::{Analytics, Error, Period};
# async fn example(analytics: &Analytics, period: Period) -> Result<(), Error> {
use serde_json::json;
use spatie_analytics::{OrderBy, Query};

let mut query = Query::new(["activeUsers", "screenPageViews"], ["country", "city"]);
query.max_results = 100;
query.offset = 20;
query.order_by = vec![OrderBy::metric("activeUsers", true)];
query.dimension_filter = Some(json!({
    "filter": {"fieldName": "country", "stringFilter": {"matchType": "EXACT", "value": "Belgium"}}
}));
query.keep_empty_rows = true;
let rows = analytics.get(period, &query).await?;
# let _ = rows;
# Ok(())
# }
```

- `dimension_filter` and `metric_filter` accept Google's JSON `FilterExpression` structure, including nested AND/OR/NOT expressions.
- `OrderBy::dimension(name, descending)` and `OrderBy::metric(name, descending)` preserve sort precedence.
- Standard queries share the named reports' pagination, validation and cache behavior.
- `set_property_id` validates a new numeric property ID without replacing authentication. Cache entries remain separated by property.

## Realtime reports

Realtime uses a `MinuteRange`, not a date period. Standard GA4 properties support minutes 0 through 29, inclusive. The start is the older minute and must be at least the end.

```rust,no_run
# use spatie_analytics::{Analytics, Error};
# async fn example(analytics: &Analytics) -> Result<(), Error> {
use spatie_analytics::{MinuteRange, Query};

let query = Query::new(["activeUsers"], ["country"]);
let rows = analytics.get_realtime(MinuteRange::create(29, 0)?, &query).await?;
# let _ = rows;
# Ok(())
# }
```

Realtime supports filters, sorting and a maximum result count, but no offset or `keep_empty_rows`. Those options return configuration errors instead of being silently ignored. One request returns up to the limit; the client does not repeat a request to simulate unsupported offset pagination. `page_size` applies only to standard reports. Use a short cache lifetime or no cache when freshness matters. Realtime and standard cache entries are isolated.
