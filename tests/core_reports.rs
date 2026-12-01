//! Report scenarios ported from PHP AnalyticsTest, OrderByTest and TypeCasterTest.

use serde_json::{Value, json};
use spatie_analytics::{
    Analytics, Config, ConfigurationError, Date, Error, MinuteRange, OrderBy, Period, Query,
    ReportValue,
};
use wiremock::{
    Mock, MockServer, Request, ResponseTemplate,
    matchers::{body_partial_json, method, path},
};

fn period() -> Period {
    Period::days(7, Date::new(2026, 11, 30).unwrap()).unwrap()
}

fn credentials(server: &MockServer) -> String {
    json!({
        "type": concat!("service", "_account"), "client_email": "fixture@example.invalid",
        "private_key": include_str!("fixtures/service-account-test.pem"),
        "token_uri": format!("{}/token", server.uri()),
    })
    .to_string()
}

async fn fixture() -> (MockServer, Analytics) {
    let server = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "synthetic", "token_type": "Bearer", "expires_in": 3600
        })))
        .mount(&server)
        .await;
    let config = Config::new("1234567")
        .unwrap()
        .endpoint(&server.uri())
        .unwrap();
    let analytics = Analytics::from_service_account_json(config, &credentials(&server)).unwrap();
    (server, analytics)
}

async fn report(
    server: &MockServer,
    dimensions: &[&str],
    metrics: &[&str],
    values: &[&str],
    counts: &[&str],
    order: Value,
) {
    let expected_dimensions = json!(
        dimensions
            .iter()
            .map(|name| json!({"name":name}))
            .collect::<Vec<_>>()
    );
    let expected_metrics = json!(
        metrics
            .iter()
            .map(|name| json!({"name":name}))
            .collect::<Vec<_>>()
    );
    Mock::given(method("POST"))
        .and(path("/v1beta/properties/1234567:runReport"))
        .and(move |request: &Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            body["dimensions"] == expected_dimensions && body["metrics"] == expected_metrics && body["orderBys"] == order
        })
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "dimensionHeaders": dimensions.iter().map(|name| json!({"name": name})).collect::<Vec<_>>(),
            "metricHeaders": metrics.iter().map(|name| json!({"name": name})).collect::<Vec<_>>(),
            "rows": [{"dimensionValues": values.iter().map(|value| json!({"value": value})).collect::<Vec<_>>(),
                "metricValues": counts.iter().map(|value| json!({"value": value})).collect::<Vec<_>>() }],
            "rowCount": 1,
        }))).expect(1).up_to_n_times(1).mount(server).await;
}

#[laravel::test(app = application)]
async fn fetches_visitors_and_page_views_by_title() {
    let (server, analytics) = fixture().await;
    report(
        &server,
        &["pageTitle"],
        &["activeUsers", "screenPageViews"],
        &["Page title"],
        &["1", "2"],
        json!([]),
    )
    .await;
    let rows = analytics
        .fetch_visitors_and_page_views(period(), 10, 0)
        .await
        .unwrap();
    assert_eq!(
        (
            &*rows[0].page_title,
            rows[0].active_users,
            rows[0].screen_page_views
        ),
        ("Page title", 1, 2)
    );
}

#[laravel::test(app = application)]
async fn fetches_visitors_and_page_views_by_title_and_date() {
    let (server, analytics) = fixture().await;
    report(
        &server,
        &["pageTitle", "date"],
        &["activeUsers", "screenPageViews"],
        &["Other page", "20230101"],
        &["7", "13"],
        json!([{"dimension":{"dimensionName":"date"},"desc":false}]),
    )
    .await;
    let rows = analytics
        .fetch_visitors_and_page_views_by_date(period(), 10, 0)
        .await
        .unwrap();
    assert_eq!(
        (
            &*rows[0].page_title,
            rows[0].date,
            rows[0].active_users,
            rows[0].screen_page_views
        ),
        ("Other page", Date::new(2023, 1, 1).unwrap(), 7, 13)
    );
}

#[laravel::test(app = application)]
async fn fetches_top_browsers() {
    let (server, analytics) = fixture().await;
    report(&server, &["browser"], &["screenPageViews"], &["Browser 1"], &["100"],
        json!([{"metric":{"metricName":"screenPageViews"},"desc":true},{"dimension":{"dimensionName":"browser"},"desc":false}])).await;
    let browsers = analytics.fetch_top_browsers(period(), 3, 0).await.unwrap();
    assert_eq!(
        (&*browsers[0].browser, browsers[0].screen_page_views),
        ("Browser 1", 100)
    );
}

#[laravel::test(app = application)]
async fn fetches_top_operating_systems() {
    let (server, analytics) = fixture().await;
    report(&server, &["operatingSystem"], &["screenPageViews"], &["Linux"], &["90"],
        json!([{"metric":{"metricName":"screenPageViews"},"desc":true},{"dimension":{"dimensionName":"operatingSystem"},"desc":false}])).await;
    let systems = analytics
        .fetch_top_operating_systems(period(), 3, 0)
        .await
        .unwrap();
    assert_eq!(
        (&*systems[0].operating_system, systems[0].screen_page_views),
        ("Linux", 90)
    );
}

#[laravel::test(app = application)]
async fn fetches_user_types() {
    let (server, analytics) = fixture().await;
    report(
        &server,
        &["newVsReturning"],
        &["activeUsers"],
        &["returning"],
        &["15"],
        json!([]),
    )
    .await;
    let types = analytics.fetch_user_types(period()).await.unwrap();
    assert_eq!(
        (&*types[0].new_vs_returning, types[0].active_users),
        ("returning", 15)
    );
}

#[laravel::test(app = application)]
async fn custom_queries_forward_filters_sorting_and_cast_known_columns() {
    let (server, analytics) = fixture().await;
    let query = Query::new(
        [
            "activeUsers",
            "newUsers",
            "active1DayUsers",
            "active7DayUsers",
            "active28DayUsers",
            "engagementRate",
        ],
        ["date", "pageTitle"],
    )
    .max_results(1)
    .offset(4)
    .keep_empty_rows(true)
    .order_by(OrderBy::dimension("date", true))
    .order_by(OrderBy::metric("activeUsers", false))
    .dimension_filter(
        json!({"filter":{"fieldName":"pageTitle","stringFilter":{"matchType":"EXACT","value":"2026-11-30"}}}),
    )
    .metric_filter(
        json!({"filter":{"fieldName":"activeUsers","numericFilter":{"operation":"GREATER_THAN","value":{"int64Value":"3"}}}}),
    );
    Mock::given(path("/v1beta/properties/1234567:runReport"))
        .and(body_partial_json(json!({
            "dateRanges":[{"startDate":"2026-11-23","endDate":"2026-11-30"}],
            "offset":"4","limit":"1","keepEmptyRows":true,
            "dimensionFilter":query.dimension_filter,"metricFilter":query.metric_filter,
            "orderBys":[{"dimension":{"dimensionName":"date"},"desc":true},{"metric":{"metricName":"activeUsers"},"desc":false}],
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "dimensionHeaders":[{"name":"date"},{"name":"pageTitle"}],
            "metricHeaders":query.metrics.iter().map(|name| json!({"name":name})).collect::<Vec<_>>(),
            "rows":[{"dimensionValues":[{"value":"20210101"},{"value":"2026-11-30"}],
                "metricValues":[{"value":"15"},{"value":"16"},{"value":"42"},{"value":"51"},{"value":"83"},{"value":"0.75"}]}],"rowCount":5
        }))).expect(1).mount(&server).await;
    let rows = analytics.get(period(), &query).await.unwrap();
    assert_eq!(
        rows[0]["date"],
        ReportValue::Date(Date::new(2021, 1, 1).unwrap())
    );
    assert_eq!(
        rows[0]["pageTitle"],
        ReportValue::String("2026-11-30".into())
    );
    for (name, expected) in [
        ("activeUsers", 15),
        ("newUsers", 16),
        ("active1DayUsers", 42),
        ("active7DayUsers", 51),
        ("active28DayUsers", 83),
    ] {
        assert_eq!(rows[0][name], ReportValue::Count(expected));
    }
    assert_eq!(
        rows[0]["engagementRate"],
        ReportValue::String("0.75".into())
    );
}

#[laravel::test(app = application)]
async fn realtime_sends_minute_ranges_and_never_paginates() {
    let (server, analytics) = fixture().await;
    let mut query = Query::new(["activeUsers"], ["country"]);
    query.max_results = 20_000;
    Mock::given(path("/v1beta/properties/1234567:runRealtimeReport"))
        .respond_with(|request: &Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            assert_eq!(body["minuteRanges"], json!([{"startMinutesAgo":29,"endMinutesAgo":3}]));
            assert_eq!(body["limit"], "20000");
            for field in ["dateRanges","offset","keepEmptyRows"] { assert!(body.get(field).is_none()); }
            ResponseTemplate::new(200).set_body_json(json!({
                "dimensionHeaders":[{"name":"country"}],"metricHeaders":[{"name":"activeUsers"}],
                "rows":[{"dimensionValues":[{"value":"Belgium"}],"metricValues":[{"value":"23"}]}],"rowCount":50_000
            }))
        }).expect(1).mount(&server).await;
    let range = MinuteRange::create(29, 3).unwrap();
    let rows = analytics.get_realtime(range, &query).await.unwrap();
    assert_eq!(rows[0]["activeUsers"], ReportValue::Count(23));
    query.offset = 1;
    assert!(matches!(
        analytics.get_realtime(range, &query).await,
        Err(Error::Configuration(_))
    ));
    query.offset = 0;
    query.keep_empty_rows = true;
    assert!(analytics.get_realtime(range, &query).await.is_err());
    assert!(MinuteRange::create(30, 0).is_err());
    assert!(MinuteRange::create(3, 4).is_err());
}

fn application() -> laravel::Application {
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(spatie_analytics::service_provider());
        })
        .with_envs([
            ("ANALYTICS_PROPERTY_ID", "1234567"),
            ("ANALYTICS_CREDENTIALS_DISK", "analytics-secrets"),
            ("ANALYTICS_CREDENTIALS_PATH", "private/key.json"),
            ("ANALYTICS_CACHE_STORE", "memory"),
            ("ANALYTICS_CACHE_LIFETIME_IN_MINUTES", "1"),
        ])
        .with_config(|config, _| {
            config.filesystems.add_disk(
                "analytics-secrets",
                laravel::config::filesystems::LocalDisk::new("storage/analytics-secrets"),
            );
        })
        .create()
}

#[laravel::test(app = application)]
async fn native_config_storage_fake_cache_clock_and_disabled_cache(app: laravel::Application) {
    let (server, _) = fixture().await;
    let disk = laravel::storage::fake("analytics-secrets").unwrap();
    disk.put("private/key.json", credentials(&server))
        .await
        .unwrap();
    let config = app
        .config()
        .section::<Config>()
        .clone()
        .endpoint(&server.uri())
        .unwrap();
    assert_eq!(config.cache_lifetime_in_minutes, 1);
    let analytics = Analytics::from_config(config).await.unwrap();
    app.freeze_time();
    report(&server, &["browser"], &["screenPageViews"], &["2026-11-30"], &["100"],
        json!([{"metric":{"metricName":"screenPageViews"},"desc":true},{"dimension":{"dimensionName":"browser"},"desc":false}])).await;
    let first = analytics.fetch_top_browsers(period(), 10, 0).await.unwrap();
    assert_eq!(
        analytics.fetch_top_browsers(period(), 10, 0).await.unwrap(),
        first
    );
    let mut query = Query::new(["screenPageViews"], ["browser"]);
    query.order_by = vec![
        OrderBy::metric("screenPageViews", true),
        OrderBy::dimension("browser", false),
    ];
    // Same API request, different public result shape: both must deserialize correctly.
    report(&server, &["browser"], &["screenPageViews"], &["2026-11-30"], &["100"],
        json!([{"metric":{"metricName":"screenPageViews"},"desc":true},{"dimension":{"dimensionName":"browser"},"desc":false}])).await;
    let custom = analytics.get(period(), &query).await.unwrap();
    assert_eq!(
        custom[0]["browser"],
        ReportValue::String("2026-11-30".into())
    );
    assert_eq!(analytics.get(period(), &query).await.unwrap(), custom);
    // Replace fixtures before advancing the framework clock.
    server.verify().await;
    server.reset().await;
    Mock::given(path("/v1beta/properties/1234567:runReport"))
        .respond_with(ResponseTemplate::new(503))
        .expect(3)
        .mount(&server)
        .await;
    use laravel::time::ToSpan;
    app.travel(61.seconds());
    assert!(analytics.fetch_top_browsers(period(), 10, 0).await.is_err());
    let uncached = analytics.with_cache(
        laravel::cache::store("memory").unwrap(),
        std::time::Duration::ZERO,
    );
    assert!(uncached.get(period(), &query).await.is_err());
    assert!(uncached.get(period(), &query).await.is_err());
}

#[laravel::test(app = application)]
async fn missing_storage_credentials_fail_without_network(_app: laravel::Application) {
    laravel::storage::fake("local").unwrap();
    assert!(matches!(
        Analytics::from_config(Config::new("123").unwrap()).await,
        Err(Error::Storage(_))
    ));
}

#[laravel::test(app = application)]
async fn realtime_cache_roundtrips_rows_and_isolates_minute_ranges(_app: laravel::Application) {
    let (server, analytics) = fixture().await;
    let analytics = analytics.with_cache(
        laravel::cache::store("memory").unwrap(),
        std::time::Duration::from_secs(60),
    );
    let query = Query::new(["activeUsers", "screenPageViews"], ["country", "city"]);
    Mock::given(path("/v1beta/properties/1234567:runRealtimeReport"))
        .and(body_partial_json(json!({"minuteRanges":[{"startMinutesAgo":5,"endMinutesAgo":0}]})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "dimensionHeaders":[{"name":"country"},{"name":"city"}],
            "metricHeaders":[{"name":"activeUsers"},{"name":"screenPageViews"}],
            "rows":[{"dimensionValues":[{"value":"Belgium"},{"value":"Ghent"}],"metricValues":[{"value":"42"},{"value":"73"}]}],
            "rowCount":1
        }))).expect(1).mount(&server).await;
    let range = MinuteRange::create(5, 0).unwrap();
    let first = analytics.get_realtime(range, &query).await.unwrap();
    assert_eq!(first[0]["city"], ReportValue::String("Ghent".into()));
    assert_eq!(first[0]["activeUsers"], ReportValue::Count(42));
    assert_eq!(first[0]["screenPageViews"], ReportValue::Count(73));
    assert_eq!(analytics.get_realtime(range, &query).await.unwrap(), first);
    Mock::given(path("/v1beta/properties/1234567:runRealtimeReport"))
        .and(body_partial_json(
            json!({"minuteRanges":[{"startMinutesAgo":10,"endMinutesAgo":0}]}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "dimensionHeaders":[{"name":"country"},{"name":"city"}],
            "metricHeaders":[{"name":"activeUsers"},{"name":"screenPageViews"}],"rowCount":0
        })))
        .expect(1)
        .mount(&server)
        .await;
    assert!(
        analytics
            .get_realtime(MinuteRange::create(10, 0).unwrap(), &query)
            .await
            .unwrap()
            .is_empty()
    );
}

#[test]
fn native_env_defaults_and_validation() {
    let env = laravel::config::Env::default();
    let config = Config::from_env(&env);
    assert_eq!(config.credentials_disk, "local");
    assert_eq!(
        config.credentials_path,
        "analytics/service-account-credentials.json"
    );
    assert_eq!(config.cache_store, None);
    assert_eq!(config.cache_lifetime_in_minutes, 1440);
    let env =
        laravel::config::Env::from_iter([("ANALYTICS_CACHE_LIFETIME_IN_MINUTES", "not-a-number")]);
    let _ = Config::from_env(&env);
    assert!(env.validate().is_err());
}

#[laravel::test(app = application)]
async fn property_override_changes_report_destination_and_preserves_original_on_error() {
    let (server, mut analytics) = fixture().await;
    analytics.set_property_id("7654321").unwrap();
    assert!(analytics.set_property_id("G-invalid").is_err());
    assert_eq!(analytics.property_id(), "7654321");
    Mock::given(path("/v1beta/properties/7654321:runReport"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "metricHeaders":[{"name":"activeUsers"},{"name":"screenPageViews"}],"rowCount":0
        })))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        analytics
            .fetch_period_totals(period())
            .await
            .unwrap()
            .active_users,
        0
    );
}

#[tokio::test]
async fn provider_defers_credentials_and_shares_a_client_with_application_overrides() {
    let (server, _) = fixture().await;
    let config = Config::new("1234567")
        .unwrap()
        .endpoint(&server.uri())
        .unwrap();
    let app = laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("ANALYTICS_PROPERTY_ID", "999")])
        .with_providers(|providers| {
            providers.add(spatie_analytics::service_provider());
        })
        .with_config(move |settings, _| {
            settings.set(config);
        })
        .create();
    // No credential file exists during boot, and boot must not contact Google.
    app.boot().await.unwrap();
    app.scope(async || {
        let disk = laravel::storage::fake("local").unwrap();
        disk.put(
            "analytics/service-account-credentials.json",
            credentials(&server),
        )
        .await
        .unwrap();
        let analytics = laravel::container::resolve::<Analytics>().await.unwrap();
        let same = laravel::container::resolve::<Analytics>().await.unwrap();
        assert!(std::ptr::eq(&*analytics, &*same));
        assert_eq!(analytics.property_id(), "1234567");
        report(
            &server,
            &[],
            &["activeUsers", "screenPageViews"],
            &[],
            &["7", "19"],
            json!([]),
        )
        .await;
        let totals = analytics.fetch_period_totals(period()).await.unwrap();
        assert_eq!((totals.active_users, totals.screen_page_views), (7, 19));
    })
    .await;
}

#[laravel::test]
async fn host_route_injects_the_application_binding_instead_of_loading_package_credentials() {
    use laravel::{container::Inject, testing::prelude::*};

    let (server, analytics) = fixture().await;
    let app = laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_services(move |services| {
            services.instance(analytics);
        })
        .with_providers(|providers| {
            providers.add(spatie_analytics::service_provider());
        })
        .with_config(|config, _| {
            config.section_mut::<Config>().property_id = "invalid-package-default".into();
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get(
                    "/analytics-property",
                    async |analytics: Inject<Analytics>| analytics.property_id().to_owned(),
                );
            });
        })
        .create();

    app.get("/api/analytics-property")
        .await
        .assert_ok()
        .assert_see("1234567");
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[laravel::test(app = application)]
async fn zero_cache_lifetime_does_not_resolve_a_cache_store(_app: laravel::Application) {
    let (server, _) = fixture().await;
    let disk = laravel::storage::fake("local").unwrap();
    disk.put(
        "analytics/service-account-credentials.json",
        credentials(&server),
    )
    .await
    .unwrap();
    let mut config = Config::new("1234567")
        .unwrap()
        .endpoint(&server.uri())
        .unwrap();
    config.cache_store = Some("not-configured".into());
    config.cache_lifetime_in_minutes = 0;
    let analytics = Analytics::from_config(config).await.unwrap();
    for _ in 0..2 {
        report(
            &server,
            &[],
            &["activeUsers", "screenPageViews"],
            &[],
            &["2", "3"],
            json!([]),
        )
        .await;
        assert_eq!(
            analytics
                .fetch_period_totals(period())
                .await
                .unwrap()
                .screen_page_views,
            3
        );
    }
}

#[laravel::test(app = application)]
async fn invalid_queries_return_typed_errors_before_contacting_google() {
    let (server, analytics) = fixture().await;
    for (query, expected) in [
        (Query::new([""], ["country"]), ConfigurationError::Columns),
        (
            Query::new(["activeUsers"], ["country"]).max_results(0),
            ConfigurationError::Pagination,
        ),
        (
            Query::new(["activeUsers"], ["country"]).offset(i64::MAX as u64),
            ConfigurationError::Pagination,
        ),
    ] {
        assert!(
            matches!(analytics.get(period(), &query).await, Err(Error::Configuration(error)) if error == expected)
        );
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}
