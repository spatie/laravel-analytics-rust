---
title: Usage
weight: 4
---

## Date periods

- `Period` includes both endpoints in the property's timezone. Supply today's date explicitly to avoid server-timezone and midnight races.
- `days(n, today)` includes today and the preceding n days. `months` and `years` clamp to the last valid day of shorter months.
- Reversed dates and arithmetic overflow return typed configuration errors.

```rust
# fn main() -> Result<(), spatie_analytics::Error> {
use spatie_analytics::{Date, Period};

let today = Date::new(2024, 3, 31).unwrap();
let month = Period::months(1, today)?;
assert_eq!(month.start_date(), Date::new(2024, 2, 29).unwrap());
assert_eq!(Period::days(30, today)?.start_date(), Date::new(2024, 3, 1).unwrap());
# Ok(())
# }
```

## Named reports

- Pass a positive row limit and a zero-based offset to paginated reports.
- Counts are `u64`. Negative or malformed counts return errors; missing dates stay missing.
- Daily active users are not additive. Use `fetch_period_totals` for distinct active users across a whole period. A successful empty totals response yields zero counts.
- Ranked reports sort by pageviews descending, with dimension tie-breakers. Dates sort oldest first.
- Page-title and URL variants remain separate rows. GA4's `full_page_url` can omit the scheme and include a query string.
- Labels such as `(not set)` and empty referrers are preserved.

These calls compile but require a configured client and property access to execute:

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

- `max_results` limits the total across pages. `offset` must leave room for that limit in Google's signed int64 range.
- Standard reports follow pages until the limit or `rowCount`, including short intermediate pages. Requests are not a snapshot transaction; changing data can shift rows.
- `set_property_id` validates a new property without rebuilding authentication and preserves the original property on error. Cache entries remain separated by property.

## Custom queries

- Build queries fluently or edit their public options directly. Defaults are ten results, zero offset, no filters or sorting, and no empty rows.
- Each `order_by` call appends a column in precedence order. Filter setters replace the corresponding Google `FilterExpression`.
- Query validation runs on execution, before cache access or network requests.

```rust
use serde_json::json;
use spatie_analytics::{OrderBy, Query};

let query = Query::new(["activeUsers", "screenPageViews"], ["country", "city"])
    .max_results(100)
    .offset(20)
    .order_by(OrderBy::metric("activeUsers", true))
    .order_by(OrderBy::dimension("city", false))
    .dimension_filter(json!({
        "filter": {"fieldName": "country", "stringFilter": {"matchType": "EXACT", "value": "Belgium"}}
    }))
    .keep_empty_rows(true);
# assert_eq!(query.max_results, 100);
# assert_eq!(query.order_by.len(), 2);
```

Execute against a configured client:

```rust,no_run
# use spatie_analytics::{Analytics, Error, Period, Query};
# async fn example(analytics: &Analytics, period: Period, query: &Query) -> Result<(), Error> {
let rows = analytics.get(period, query).await?;
# let _ = rows;
# Ok(())
# }
```

- Results are `ReportRow` maps keyed by column name. `ReportValue` distinguishes dates, nonnegative counts, and strings.
- Known user/pageview metrics become counts; `date` becomes a calendar date. Unknown columns, including decimal metrics, keep their original string representation.
- `dimension_filter` and `metric_filter` accept nested AND/OR/NOT expressions in Google's JSON format.
- Standard custom queries share named reports' pagination and cache behavior.

## Realtime reports

- `MinuteRange` selects minutes 0 through 29, inclusive, for standard GA4 properties. The start is the older minute and must be at least the end.
- Realtime supports filters, sorting, and a result limit, but not offsets or empty rows. Unsupported options return `ConfigurationError::RealtimeOptions`.
- Realtime issues one request. `page_size` affects only standard reports. Use a short cache lifetime or no cache when freshness matters.

```rust,no_run
# use spatie_analytics::{Analytics, Error};
# async fn example(analytics: &Analytics) -> Result<(), Error> {
use spatie_analytics::{MinuteRange, Query};

let query = Query::new(["activeUsers"], ["country"]).max_results(100);
let rows = analytics.get_realtime(MinuteRange::create(29, 0)?, &query).await?;
# let _ = rows;
# Ok(())
# }
```

## Errors

- Report methods return `Result<_, Error>`. No failure becomes an empty report.
- Match `Error::Configuration(ConfigurationError::...)` for invalid settings and `Error::InvalidReport(ReportError::...)` for malformed report data.
- API errors retain HTTP status, Google's status/message, and numeric Retry-After seconds. Authentication, transport, JSON, clock, credential, storage, and cache failures have separate variants.
- `Error::Transport` and `Error::AuthenticationTransport` retain native HTTP errors. `Error::AuthenticationTimeout` identifies a token-exchange timeout, and `Error::Clock` rejects assertion timestamps before the Unix epoch.
- Missing files and invalid keys fail construction or first provider resolution. Missing Google permissions fail the report request.
- Applications choose whether to retry, serve stale data, or log a failure.

```rust
use spatie_analytics::{Config, ConfigurationError, Error};

assert!(matches!(
    Config::new("G-not-a-property-id"),
    Err(Error::Configuration(ConfigurationError::PropertyId))
));
```
