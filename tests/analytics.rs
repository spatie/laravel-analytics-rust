//! Synthetic OAuth and GA4 HTTP fixtures; never accesses a real Google account.

use std::{collections::HashMap, time::Duration};

use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use laravel::http::client::{self, reqwest};
use serde_json::{Value, json};
use spatie_analytics::{Analytics, Config, ConfigurationError, Date, Error, Period, ReportError};
use wiremock::{
    Mock, MockServer, Request, ResponseTemplate,
    matchers::{body_partial_json, header, method, path},
};

const TEST_KEY: &str = include_str!("fixtures/service-account-test.pem");
const TEST_PUBLIC_KEY: &[u8] = include_bytes!("fixtures/service-account-test.pub.pem");
const REPORT_PATH: &str = "/v1beta/properties/123456:runReport";

fn application() -> laravel::Application {
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .create()
}

fn credentials(server: &MockServer) -> String {
    json!({
        "type": "service_account", "client_email": "analytics-fixture@example.invalid",
        "private_key": TEST_KEY, "private_key_id": "synthetic-test-key",
        "token_uri": format!("{}/token", server.uri()), "project_id": "synthetic-project"
    })
    .to_string()
}

fn period() -> Period {
    Period::days(2, Date::new(2026, 11, 30).unwrap()).unwrap()
}

fn config(server: &MockServer) -> Config {
    Config::new("123456")
        .unwrap()
        .endpoint(&server.uri())
        .unwrap()
}

async fn token_server(server: &MockServer, expires_in: u64, expected: u64) {
    let audience = format!("{}/token", server.uri());
    Mock::given(method("POST")).and(path("/token"))
        .and(header("content-type", "application/x-www-form-urlencoded"))
        .respond_with(move |request: &Request| {
            let form = reqwest::Url::parse(&format!("http://localhost/?{}", String::from_utf8_lossy(&request.body))).unwrap();
            let params: HashMap<_, _> = form.query_pairs().into_owned().collect();
            assert_eq!(params["grant_type"], "urn:ietf:params:oauth:grant-type:jwt-bearer");
            assert!(params["assertion"].split('.').all(|segment| !segment.contains('=')));
            let mut validation = Validation::new(Algorithm::RS256);
            validation.set_audience(&[&audience]);
            validation.set_issuer(&["analytics-fixture@example.invalid"]);
            let claims = decode::<Value>(&params["assertion"], &DecodingKey::from_rsa_pem(TEST_PUBLIC_KEY).unwrap(), &validation).unwrap().claims;
            assert_eq!(claims["scope"], "https://www.googleapis.com/auth/analytics.readonly");
            assert_eq!(claims["exp"].as_i64().unwrap() - claims["iat"].as_i64().unwrap(), 3600);
            ResponseTemplate::new(200).set_body_json(json!({"access_token": "synthetic-bearer", "token_type": "Bearer", "expires_in": expires_in}))
        }).expect(expected).mount(server).await;
}

fn response(
    dimensions: &[&str],
    metrics: &[&str],
    rows: &[(&[&str], &[&str])],
    count: u64,
) -> Value {
    json!({
        "dimensionHeaders": dimensions.iter().map(|name| json!({"name": name})).collect::<Vec<_>>(),
        "metricHeaders": metrics.iter().map(|name| json!({"name": name, "type": "TYPE_INTEGER"})).collect::<Vec<_>>(),
        "rows": rows.iter().map(|(ds, ms)| json!({
            "dimensionValues": ds.iter().map(|value| json!({"value": value})).collect::<Vec<_>>(),
            "metricValues": ms.iter().map(|value| json!({"value": value})).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "rowCount": count
    })
}

#[laravel::test(app = application)]
async fn native_http_fakes_oauth_and_reports_with_frozen_claims_and_cache(
    app: laravel::Application,
) {
    use laravel::time::ToSpan;

    app.travel_to(
        "2000-01-01T00:00:00Z"
            .parse::<laravel::time::Timestamp>()
            .unwrap(),
    );
    app.freeze_time();
    let server = MockServer::start().await;
    let audience = format!("{}/token", server.uri());
    let http = client::fake()
        .with(&audience.clone(), move |request: &client::Request| {
            assert_eq!(
                request.data()["grant_type"],
                "urn:ietf:params:oauth:grant-type:jwt-bearer"
            );
            let mut validation = Validation::new(Algorithm::RS256);
            validation.validate_exp = false;
            validation.set_audience(&[&audience]);
            validation.set_issuer(&["analytics-fixture@example.invalid"]);
            let claims = decode::<Value>(
                request.data()["assertion"].as_str().unwrap(),
                &DecodingKey::from_rsa_pem(TEST_PUBLIC_KEY).unwrap(),
                &validation,
            )
            .unwrap()
            .claims;
            assert_eq!(claims["iat"], 946_684_800_u64);
            assert_eq!(claims["exp"], 946_688_400_u64);
            assert_eq!(
                claims["scope"],
                "https://www.googleapis.com/auth/analytics.readonly"
            );
            json!({"access_token":"native-token","token_type":"Bearer","expires_in":3600})
        })
        .with(
            &format!("{}{REPORT_PATH}", server.uri()),
            response(
                &[],
                &["activeUsers", "screenPageViews"],
                &[(&[], &["17", "93"])],
                1,
            ),
        )
        .prevent_stray_requests();
    let analytics = Analytics::from_service_account_json(config(&server), &credentials(&server))
        .unwrap()
        .with_cache(
            laravel::cache::store("memory").unwrap(),
            Duration::from_secs(60),
        );
    for _ in 0..2 {
        let totals = analytics.fetch_period_totals(period()).await.unwrap();
        assert_eq!((totals.active_users, totals.screen_page_views), (17, 93));
    }
    http.assert_sent_count(2);
    app.travel(1.day());
    assert_eq!(
        analytics
            .fetch_period_totals(period())
            .await
            .unwrap()
            .screen_page_views,
        93
    );
    http.assert_sent_count(3);
    http.assert_sent(|request| {
        request.url().ends_with(REPORT_PATH)
            && request.has_header("authorization", "Bearer native-token")
    });
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[laravel::test(app = application)]
async fn native_http_preserves_oauth_failures_and_report_errors_without_retries() {
    let server = MockServer::start().await;
    for status in [302, 400, 429, 503] {
        let http = client::fake()
            .with(
                "*/token",
                client::response()
                    .status(status)
                    .header("location", "https://spatie.be/must-not-follow")
                    .json(json!({"error":"invalid_grant","error_description":"denied"})),
            )
            .prevent_stray_requests();
        let analytics =
            Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
        assert!(matches!(analytics.fetch_period_totals(period()).await,
            Err(Error::Authentication {status: actual, code, message})
            if actual == status && code == "invalid_grant" && message == "denied"));
        http.assert_sent_count(1);
    }
    for status in [307, 401, 403, 429, 503] {
        let http = client::fake()
            .with(
                "*/token",
                json!({"access_token":"native-token","token_type":"Bearer","expires_in":3600}),
            )
            .with(
                "*:runReport",
                client::response()
                    .status(status)
                    .header("retry-after", "17")
                    .header("location", "https://spatie.be/must-not-follow")
                    .json(json!({"error":{"status":"DENIED","message":"report denied"}})),
            )
            .prevent_stray_requests();
        let analytics =
            Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
        assert!(matches!(analytics.fetch_period_totals(period()).await,
            Err(Error::Api {status: actual, code, message, retry_after})
            if actual == status && code == "DENIED" && message == "report denied"
                && retry_after == Some(Duration::from_secs(17))));
        http.assert_sent_count(2);
    }
    let http = client::fake()
        .with("*/token", client::failed_connection())
        .prevent_stray_requests();
    let analytics =
        Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
    assert!(matches!(
        analytics.fetch_period_totals(period()).await,
        Err(Error::AuthenticationTransport(_))
    ));
    http.assert_sent_count(1);
}

#[laravel::test(app = application)]
async fn neither_live_oauth_nor_report_redirects_are_followed() {
    let server = MockServer::start().await;
    let target = MockServer::start().await;
    let oauth = Mock::given(path("/token"))
        .respond_with(ResponseTemplate::new(307).insert_header("location", target.uri()))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    let analytics =
        Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
    assert!(matches!(
        analytics.fetch_period_totals(period()).await,
        Err(Error::Authentication { status: 307, .. })
    ));
    drop(oauth);
    token_server(&server, 3600, 1).await;
    Mock::given(path(REPORT_PATH))
        .respond_with(ResponseTemplate::new(302).insert_header("location", target.uri()))
        .expect(1)
        .mount(&server)
        .await;
    assert!(matches!(
        analytics.fetch_period_totals(period()).await,
        Err(Error::Api { status: 302, .. })
    ));
    assert!(target.received_requests().await.unwrap().is_empty());
}

#[laravel::test(app = application)]
async fn signs_service_account_assertion_decodes_reports_and_reuses_token() {
    let server = MockServer::start().await;
    token_server(&server, 3600, 1).await;
    let analytics =
        Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
    let daily = response(
        &["date"],
        &["activeUsers", "screenPageViews"],
        &[
            (&["20261128"], &["7", "91"]),
            (&["20261130"], &["11", "203"]),
        ],
        2,
    );
    Mock::given(method("POST")).and(path(REPORT_PATH)).and(header("authorization", "Bearer synthetic-bearer"))
        .and(body_partial_json(json!({
            "dimensions": [{"name":"date"}], "metrics": [{"name":"activeUsers"},{"name":"screenPageViews"}],
            "dateRanges": [{"startDate":"2026-11-28","endDate":"2026-11-30"}],
            "orderBys":[{"dimension":{"dimensionName":"date"},"desc":false}], "limit":"31", "offset":"0"
        }))).respond_with(ResponseTemplate::new(200).set_body_json(daily)).expect(1).mount(&server).await;
    let rows = analytics
        .fetch_total_visitors_and_page_views(period(), 31, 0)
        .await
        .unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| (r.date.to_string(), r.active_users, r.screen_page_views))
            .collect::<Vec<_>>(),
        [("2026-11-28".into(), 7, 91), ("2026-11-30".into(), 11, 203)]
    );

    Mock::given(path(REPORT_PATH))
        .and(body_partial_json(json!({"dimensions":[],"limit":"1"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(response(
            &[],
            &["activeUsers", "screenPageViews"],
            &[(&[], &["13", "294"])],
            1,
        )))
        .expect(1)
        .mount(&server)
        .await;
    let totals = analytics
        .clone()
        .fetch_period_totals(period())
        .await
        .unwrap();
    assert_eq!((totals.active_users, totals.screen_page_views), (13, 294));
    assert!(!format!("{analytics:?}").contains("PRIVATE KEY"));
    assert!(!format!("{analytics:?}").contains("synthetic-bearer"));
}

#[laravel::test(app = application)]
async fn follows_short_pages_using_returned_count_and_honors_offset_and_maximum() {
    let server = MockServer::start().await;
    token_server(&server, 3600, 1).await;
    let analytics = Analytics::from_service_account_json(
        config(&server).page_size(2).unwrap(),
        &credentials(&server),
    )
    .unwrap();
    for (offset, limit, rows) in [
        (
            4,
            2,
            vec![(vec!["First", "example.invalid/42-old?ref=x"], vec!["90"])],
        ),
        (
            5,
            2,
            vec![
                (vec!["New", "example.invalid/42-new"], vec!["70"]),
                (vec!["Other", "example.invalid/7-post"], vec!["9"]),
            ],
        ),
    ] {
        let borrowed: Vec<(&[&str], &[&str])> = rows
            .iter()
            .map(|(d, m)| (d.as_slice(), m.as_slice()))
            .collect();
        Mock::given(path(REPORT_PATH))
            .and(body_partial_json(json!({
                "offset":offset.to_string(),"limit":limit.to_string(),
                "dimensions":[{"name":"pageTitle"},{"name":"fullPageUrl"}],
                "metrics":[{"name":"screenPageViews"}],
                "orderBys":[{"metric":{"metricName":"screenPageViews"},"desc":true},
                    {"dimension":{"dimensionName":"pageTitle"},"desc":false},
                    {"dimension":{"dimensionName":"fullPageUrl"},"desc":false}]
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(response(
                &["pageTitle", "fullPageUrl"],
                &["screenPageViews"],
                &borrowed,
                99,
            )))
            .expect(1)
            .mount(&server)
            .await;
    }
    let pages = analytics
        .fetch_most_visited_pages(period(), 3, 4)
        .await
        .unwrap();
    assert_eq!(
        pages
            .iter()
            .map(|p| (p.full_page_url.as_str(), p.screen_page_views))
            .collect::<Vec<_>>(),
        [
            ("example.invalid/42-old?ref=x", 90),
            ("example.invalid/42-new", 70),
            ("example.invalid/7-post", 9)
        ]
    );
}

#[laravel::test(app = application)]
async fn decodes_referrers_and_countries_and_empty_reports() {
    let server = MockServer::start().await;
    token_server(&server, 3600, 1).await;
    let analytics =
        Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
    for (dimension, values) in [
        (
            "pageReferrer",
            vec![("", "100"), ("https://example.invalid/", "8")],
        ),
        ("country", vec![("Belgium", "83"), ("(not set)", "19")]),
    ] {
        let rows: Vec<_> = values.iter().map(|(d, m)| (vec![*d], vec![*m])).collect();
        let borrowed: Vec<(&[&str], &[&str])> = rows
            .iter()
            .map(|(d, m)| (d.as_slice(), m.as_slice()))
            .collect();
        Mock::given(path(REPORT_PATH))
            .and(body_partial_json(
                json!({"dimensions":[{"name":dimension}],"limit":"2"}),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(response(
                &[dimension],
                &["screenPageViews"],
                &borrowed,
                2,
            )))
            .expect(1)
            .mount(&server)
            .await;
    }
    let referrers = analytics.fetch_top_referrers(period(), 2, 0).await.unwrap();
    assert_eq!(
        (
            referrers[0].page_referrer.as_str(),
            referrers[1].screen_page_views
        ),
        ("", 8)
    );
    let countries = analytics.fetch_top_countries(period(), 2, 0).await.unwrap();
    assert_eq!(
        (
            countries[0].country.as_str(),
            countries[0].screen_page_views
        ),
        ("Belgium", 83)
    );
    Mock::given(path(REPORT_PATH))
        .and(body_partial_json(
            json!({"dimensions":[{"name":"country"}],"limit":"1"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(response(
            &["country"],
            &["screenPageViews"],
            &[],
            0,
        )))
        .expect(1)
        .mount(&server)
        .await;
    assert!(
        analytics
            .fetch_top_countries(period(), 1, 0)
            .await
            .unwrap()
            .is_empty()
    );
}

#[laravel::test(app = application)]
async fn refreshes_expiring_tokens() {
    let server = MockServer::start().await;
    token_server(&server, 1, 2).await;
    Mock::given(path(REPORT_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(response(
            &[],
            &["activeUsers", "screenPageViews"],
            &[],
            0,
        )))
        .expect(2)
        .mount(&server)
        .await;
    let analytics =
        Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
    for _ in 0..2 {
        assert_eq!(
            analytics
                .fetch_period_totals(period())
                .await
                .unwrap()
                .screen_page_views,
            0
        );
    }
}

#[laravel::test(app = application)]
async fn propagates_authentication_failure_without_report_request() {
    let server = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(
            json!({"error":"invalid_grant","error_description":"synthetic revoked key"}),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path(REPORT_PATH))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    let analytics =
        Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
    match analytics.fetch_period_totals(period()).await.unwrap_err() {
        Error::Authentication {
            status,
            code,
            message,
        } => assert_eq!(
            (status, code.as_str(), message.as_str()),
            (400, "invalid_grant", "synthetic revoked key")
        ),
        error => panic!("unexpected error {error:?}"),
    }
}

#[laravel::test(app = application)]
async fn preserves_google_status_and_retry_after_without_automatic_retries() {
    let server = MockServer::start().await;
    token_server(&server, 3600, 1).await;
    let analytics =
        Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
    for (status, code) in [
        (401, "UNAUTHENTICATED"),
        (403, "PERMISSION_DENIED"),
        (429, "RESOURCE_EXHAUSTED"),
        (503, "UNAVAILABLE"),
    ] {
        let mock = Mock::given(path(REPORT_PATH)).respond_with(ResponseTemplate::new(status)
            .insert_header("retry-after","17").set_body_json(json!({"error":{"code":status,"status":code,"message":"synthetic failure"}})))
            .expect(1).mount_as_scoped(&server).await;
        let error = analytics.fetch_period_totals(period()).await.unwrap_err();
        match error {
            Error::Api {
                status: s,
                code: c,
                message,
                retry_after,
            } => assert_eq!(
                (s, c, message, retry_after),
                (
                    status,
                    code.into(),
                    "synthetic failure".into(),
                    Some(Duration::from_secs(17))
                )
            ),
            other => panic!("unexpected error {other:?}"),
        }
        drop(mock);
    }
}

#[laravel::test(app = application)]
async fn rejects_malformed_json_columns_values_and_pagination() {
    let server = MockServer::start().await;
    token_server(&server, 3600, 1).await;
    let analytics =
        Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
    for (limit, offset) in [(0, 0), (1, u64::MAX), (2, i64::MAX as u64)] {
        assert!(matches!(
            analytics.fetch_top_countries(period(), limit, offset).await,
            Err(Error::Configuration(_))
        ));
    }
    let mut wrong_shape = response(
        &["country"],
        &["screenPageViews"],
        &[(&["Belgium"], &["5"])],
        1,
    );
    wrong_shape["rows"][0]["metricValues"] = json!([]);
    for body in [
        response(&["wrong"], &["screenPageViews"], &[], 0),
        wrong_shape,
        response(
            &["country"],
            &["screenPageViews"],
            &[(&["Belgium"], &["not-an-integer"])],
            1,
        ),
        response(
            &["country"],
            &["screenPageViews"],
            &[(&["Belgium"], &["-1"])],
            1,
        ),
        response(&["country"], &["screenPageViews"], &[], 2),
        response(
            &["country"],
            &["screenPageViews"],
            &[(&["Belgium"], &["5"])],
            0,
        ),
    ] {
        let mock = Mock::given(path(REPORT_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        assert!(matches!(
            analytics.fetch_top_countries(period(), 1, 0).await,
            Err(Error::InvalidReport(_))
        ));
        drop(mock);
    }
    let mock = Mock::given(path(REPORT_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(response(
            &["date"],
            &["activeUsers", "screenPageViews"],
            &[(&["20260230"], &["7", "9"])],
            1,
        )))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    assert!(matches!(
        analytics
            .fetch_total_visitors_and_page_views(period(), 1, 0)
            .await,
        Err(Error::InvalidReport(ReportError::Date))
    ));
    drop(mock);
    let _mock = Mock::given(path(REPORT_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_string("not JSON"))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    assert!(matches!(
        analytics.fetch_top_countries(period(), 1, 0).await,
        Err(Error::Json(_))
    ));
}

#[laravel::test(app = application)]
async fn enforces_authentication_and_report_timeouts() {
    let server = MockServer::start().await;
    let timeout = Duration::from_millis(200);
    let analytics = Analytics::from_service_account_json(
        config(&server).timeout(timeout).unwrap(),
        &credentials(&server),
    )
    .unwrap();
    let mock = Mock::given(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(1)))
        .expect(1)
        .mount_as_scoped(&server)
        .await;
    assert!(matches!(
        analytics.fetch_period_totals(period()).await,
        Err(Error::AuthenticationTimeout)
    ));
    drop(mock);
    token_server(&server, 3600, 1).await;
    Mock::given(path(REPORT_PATH))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(1)))
        .expect(1)
        .mount(&server)
        .await;
    assert!(matches!(
        analytics.fetch_period_totals(period()).await,
        Err(Error::Transport(_))
    ));
}

#[tokio::test]
async fn real_framework_container_cache_expiry_and_key_isolation() {
    let server = MockServer::start().await;
    token_server(&server, 3600, 1).await;
    let analytics =
        Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let app = laravel::Application::configure()
        .for_testing(directory.path())
        .with_services(move |services| {
            services.instance(analytics);
        })
        .create();
    app.boot().await.unwrap();
    app.freeze_time();
    app.scope(async || {
        let service = laravel::container::resolve::<Analytics>().await.unwrap();
        let cache = laravel::cache::store("memory").unwrap();
        let service = (*service)
            .clone()
            .with_cache(cache, Duration::from_secs(60));
        let mock = Mock::given(path(REPORT_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(response(
                &["country"],
                &["screenPageViews"],
                &[(&["Belgium"], &["73"])],
                1,
            )))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        assert_eq!(
            service.fetch_top_countries(period(), 1, 0).await.unwrap()[0].screen_page_views,
            73
        );
        assert_eq!(
            service
                .clone()
                .fetch_top_countries(period(), 1, 0)
                .await
                .unwrap()[0]
                .screen_page_views,
            73
        );
        drop(mock);
        use laravel::time::ToSpan;
        app.travel(61.seconds());
        let mock = Mock::given(path(REPORT_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(response(
                &["country"],
                &["screenPageViews"],
                &[(&["Belgium"], &["99"])],
                1,
            )))
            .expect(2)
            .mount_as_scoped(&server)
            .await;
        assert_eq!(
            service.fetch_top_countries(period(), 1, 0).await.unwrap()[0].screen_page_views,
            99
        );
        // A changed result limit must miss even though the other request is cached.
        assert_eq!(
            service.fetch_top_countries(period(), 2, 0).await.unwrap()[0].screen_page_views,
            99
        );
        drop(mock);
    })
    .await;
}

#[tokio::test]
async fn framework_cache_does_not_store_report_errors() {
    let server = MockServer::start().await;
    token_server(&server, 3600, 1).await;
    let directory = tempfile::tempdir().unwrap();
    let app = laravel::Application::configure()
        .for_testing(directory.path())
        .create();
    app.boot().await.unwrap();
    app.scope(async || {
        let service = Analytics::from_service_account_json(config(&server), &credentials(&server))
            .unwrap()
            .with_cache(
                laravel::cache::store("memory").unwrap(),
                Duration::from_secs(60),
            );
        let mock = Mock::given(path(REPORT_PATH))
            .respond_with(ResponseTemplate::new(503))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        assert!(matches!(
            service.fetch_period_totals(period()).await,
            Err(Error::Api { status: 503, .. })
        ));
        drop(mock);
        let _mock = Mock::given(path(REPORT_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(response(
                &[],
                &["activeUsers", "screenPageViews"],
                &[(&[], &["4", "17"])],
                1,
            )))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        assert_eq!(
            service
                .fetch_period_totals(period())
                .await
                .unwrap()
                .screen_page_views,
            17
        );
        assert_eq!(
            service
                .fetch_period_totals(period())
                .await
                .unwrap()
                .screen_page_views,
            17
        );
    })
    .await;
}

#[laravel::test(app = application)]
async fn concurrent_reports_share_a_single_token_exchange() {
    let server = MockServer::start().await;
    token_server(&server, 3600, 1).await;
    Mock::given(path(REPORT_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(response(
            &[],
            &["activeUsers", "screenPageViews"],
            &[(&[], &["7", "31"])],
            1,
        )))
        .expect(3)
        .mount(&server)
        .await;
    let mut file = tempfile::NamedTempFile::new().unwrap();
    use std::io::Write;
    file.write_all(credentials(&server).as_bytes()).unwrap();
    let analytics = Analytics::from_service_account_file(config(&server), file.path()).unwrap();
    let (first, second, third) = tokio::join!(
        analytics.fetch_period_totals(period()),
        analytics.fetch_period_totals(period()),
        analytics.fetch_period_totals(period()),
    );
    assert_eq!(
        [
            first.unwrap().screen_page_views,
            second.unwrap().screen_page_views,
            third.unwrap().screen_page_views
        ],
        [31, 31, 31]
    );
}

#[laravel::test(app = application)]
async fn rejects_unusable_token_responses_without_issuing_reports() {
    let server = MockServer::start().await;
    let analytics =
        Analytics::from_service_account_json(config(&server), &credentials(&server)).unwrap();
    Mock::given(path(REPORT_PATH))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    for body in [
        json!({}),
        json!({"access_token":"", "token_type":"Bearer", "expires_in":3600}),
        json!({"access_token":"synthetic", "token_type":"Bearer", "expires_in":0}),
        json!({"access_token":"synthetic", "token_type":"unexpected", "expires_in":3600}),
    ] {
        let _mock = Mock::given(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        assert!(matches!(
            analytics.fetch_period_totals(period()).await,
            Err(Error::InvalidTokenResponse)
        ));
    }
}

#[tokio::test]
async fn framework_cache_separates_properties_dates_offsets_and_origins() {
    let server = MockServer::start().await;
    token_server(&server, 3600, 2).await;
    let directory = tempfile::tempdir().unwrap();
    let app = laravel::Application::configure()
        .for_testing(directory.path())
        .create();
    app.boot().await.unwrap();
    app.scope(async || {
        let cache = laravel::cache::store("memory").unwrap();
        let service = Analytics::from_service_account_json(config(&server), &credentials(&server))
            .unwrap()
            .with_cache(cache.clone(), Duration::from_secs(60));
        let report = response(
            &["country"],
            &["screenPageViews"],
            &[(&["Belgium"], &["73"])],
            2,
        );
        Mock::given(path(REPORT_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(report.clone()))
            .expect(3)
            .mount(&server)
            .await;
        assert_eq!(
            service.fetch_top_countries(period(), 1, 0).await.unwrap()[0].screen_page_views,
            73
        );
        assert_eq!(
            service
                .fetch_top_countries(Period::days(1, period().end_date()).unwrap(), 1, 0)
                .await
                .unwrap()[0]
                .screen_page_views,
            73
        );
        assert_eq!(
            service.fetch_top_countries(period(), 1, 1).await.unwrap()[0].screen_page_views,
            73
        );

        Mock::given(path("/v1beta/properties/999:runReport"))
            .respond_with(ResponseTemplate::new(200).set_body_json(response(
                &["country"],
                &["screenPageViews"],
                &[(&["Japan"], &["19"])],
                1,
            )))
            .expect(1)
            .mount(&server)
            .await;
        let other_property = Analytics::from_service_account_json(
            Config::new("999").unwrap().endpoint(&server.uri()).unwrap(),
            &credentials(&server),
        )
        .unwrap()
        .with_cache(cache.clone(), Duration::from_secs(60));
        assert_eq!(
            other_property
                .fetch_top_countries(period(), 1, 0)
                .await
                .unwrap()[0]
                .country,
            "Japan"
        );

        let other = MockServer::start().await;
        token_server(&other, 3600, 1).await;
        Mock::given(path(REPORT_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(response(
                &["country"],
                &["screenPageViews"],
                &[(&["Canada"], &["4"])],
                1,
            )))
            .expect(1)
            .mount(&other)
            .await;
        let other_origin =
            Analytics::from_service_account_json(config(&other), &credentials(&other))
                .unwrap()
                .with_cache(cache, Duration::from_secs(60));
        assert_eq!(
            other_origin
                .fetch_top_countries(period(), 1, 0)
                .await
                .unwrap()[0]
                .country,
            "Canada"
        );
        // The original entry still returns its original value without another request.
        assert_eq!(
            service.fetch_top_countries(period(), 1, 0).await.unwrap()[0].country,
            "Belgium"
        );
    })
    .await;
}

#[test]
fn rejects_invalid_configuration_credentials_and_file_paths() {
    for id in ["", "G-123", "../123", "12 34"] {
        assert!(matches!(
            Config::new(id),
            Err(Error::Configuration(ConfigurationError::PropertyId))
        ));
    }
    for url in [
        "http://example.com",
        "https://user:pass@example.com",
        "https://example.com/path",
        "https://example.com/?secret=x",
    ] {
        assert!(Config::new("123").unwrap().endpoint(url).is_err());
    }
    for size in [0, 250_001] {
        assert!(matches!(
            Config::new("123").unwrap().page_size(size),
            Err(Error::Configuration(ConfigurationError::PageSize))
        ));
    }
    assert!(Config::new("123").unwrap().timeout(Duration::ZERO).is_err());
    assert!(matches!(
        Analytics::from_service_account_file(
            Config::new("123").unwrap(),
            "nonexistent-service-account-fixture.json"
        ),
        Err(Error::CredentialsIo(_))
    ));
    assert!(Analytics::from_service_account_json(Config::new("123").unwrap(), "{}").is_err());
    let bad_key = json!({"type":"service_account","client_email":"fixture@example.invalid","token_uri":"https://oauth2.googleapis.com/token","private_key":"invalid"});
    assert!(matches!(
        Analytics::from_service_account_json(Config::new("123").unwrap(), &bad_key.to_string()),
        Err(Error::Credentials(_))
    ));
}
