use std::{fmt, path::Path, sync::Arc, time::Duration};

use laravel::cache::Repository;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::auth::ServiceAccount;
use crate::report::{Response, Row};
use crate::{
    Country, DailyVisitorsAndPageViews, Error, MostVisitedPage, Period, Referrer,
    VisitorsAndPageViews,
};

/// Property and transport settings. Secrets are supplied separately to [`Analytics`].
#[derive(Clone, Debug)]
pub struct Config {
    property_id: String,
    endpoint: reqwest::Url,
    timeout: Duration,
    page_size: u32,
}

impl Config {
    /// Use a numeric GA4 property ID (not a measurement ID), a 30-second timeout,
    /// and at most 10,000 rows per HTTP request.
    pub fn new(property_id: impl Into<String>) -> Result<Self, Error> {
        let property_id = property_id.into();
        if property_id.is_empty() || !property_id.bytes().all(|c| c.is_ascii_digit()) {
            return Err(Error::Configuration(
                "property ID must contain only digits".into(),
            ));
        }
        Ok(Self {
            property_id,
            endpoint: endpoint("https://analyticsdata.googleapis.com/")?,
            timeout: Duration::from_secs(30),
            page_size: 10_000,
        })
    }

    /// Override the report server for a trusted proxy or local fixture server.
    /// Only HTTPS and loopback HTTP are accepted. Never send credentials to an untrusted server.
    #[must_use = "configuration builders return the updated value"]
    pub fn endpoint(mut self, url: &str) -> Result<Self, Error> {
        self.endpoint = endpoint(url)?;
        Ok(self)
    }

    /// Set the timeout per report or OAuth HTTP request. Must be positive.
    #[must_use = "configuration builders return the updated value"]
    pub fn timeout(mut self, timeout: Duration) -> Result<Self, Error> {
        if timeout.is_zero() {
            return Err(Error::Configuration("timeout must be positive".into()));
        }
        self.timeout = timeout;
        Ok(self)
    }

    /// Maximum rows per HTTP request, from 1 through Google's 250,000-row limit.
    /// Short responses are followed until rowCount or the caller's maximum is reached.
    #[must_use = "configuration builders return the updated value"]
    pub fn page_size(mut self, size: u32) -> Result<Self, Error> {
        if !(1..=250_000).contains(&size) {
            return Err(Error::Configuration("page size must be 1..=250000".into()));
        }
        self.page_size = size;
        Ok(self)
    }
}

pub(crate) fn endpoint(value: &str) -> Result<reqwest::Url, Error> {
    let url = reqwest::Url::parse(value)
        .map_err(|_| Error::Configuration("invalid endpoint URL".into()))?;
    let loopback = url.host_str().is_some_and(|host| {
        host == "localhost"
            || host
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
    });
    if (url.scheme() != "https" && !(url.scheme() == "http" && loopback))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err(Error::Configuration(
            "endpoint must be an HTTPS origin or loopback HTTP origin".into(),
        ));
    }
    Ok(url)
}

/// Shared GA4 client with service-account token reuse and optional real framework caching.
///
/// Clones share authentication and HTTP pools. Cache use requires an active Laravel application
/// scope. Without `with_cache`, no application context is required.
#[derive(Clone)]
pub struct Analytics {
    config: Config,
    auth: Arc<ServiceAccount>,
    http: reqwest::Client,
    identity: String,
    cache: Option<(Repository, Duration)>,
}

impl fmt::Debug for Analytics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Analytics")
            .field("config", &self.config)
            .field("cache", &self.cache)
            .finish_non_exhaustive()
    }
}

impl Analytics {
    /// Read and validate a service-account JSON file. No network request is made until a report.
    pub fn from_service_account_file(
        config: Config,
        path: impl AsRef<Path>,
    ) -> Result<Self, Error> {
        let json = std::fs::read_to_string(path).map_err(Error::CredentialsIo)?;
        Self::from_service_account_json(config, &json)
    }

    /// Parse service-account JSON and its RSA private key. No default credentials, metadata
    /// server, user account, or gcloud fallback is used. The token_uri must be trusted.
    pub fn from_service_account_json(config: Config, credentials: &str) -> Result<Self, Error> {
        let auth = ServiceAccount::from_json(credentials)?;
        let identity = auth.cache_identity();
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(Error::Transport)?;
        Ok(Self {
            config,
            auth: Arc::new(auth),
            http,
            identity,
            cache: None,
        })
    }

    /// Cache successful, fully decoded reports for `ttl`. Zero disables caching.
    /// Keys separate service-account identity, report origin, property, dates, and pagination.
    /// Failures are never cached. Cache failures propagate instead of silently bypassing the store.
    #[must_use]
    pub fn with_cache(mut self, repository: Repository, ttl: Duration) -> Self {
        self.cache = (!ttl.is_zero()).then_some((repository, ttl));
        self
    }

    /// Return the numeric GA4 property ID.
    #[must_use]
    pub fn property_id(&self) -> &str {
        &self.config.property_id
    }

    /// Daily active users and pageviews, oldest first. `max_results` must be positive.
    /// A 30-day lookback includes 31 dates. Missing days are omitted, not zero-filled.
    pub async fn fetch_total_visitors_and_page_views(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<DailyVisitorsAndPageViews>, Error> {
        self.fetch(Kind::Daily, period, max_results, offset, |row| {
            let date = jiff::civil::Date::strptime("%Y%m%d", &row.dimension_values[0].value)
                .map_err(|_| Error::InvalidReport("invalid GA4 date".into()))?;
            Ok(DailyVisitorsAndPageViews {
                date,
                active_users: row.count(0)?,
                screen_page_views: row.count(1)?,
            })
        })
        .await
    }

    /// Period-wide active users and pageviews. Use this for distinct users across the period,
    /// rather than summing daily active users. Empty reports yield zero counts.
    pub async fn fetch_period_totals(&self, period: Period) -> Result<VisitorsAndPageViews, Error> {
        let mut rows = self
            .fetch(Kind::Totals, period, 1, 0, |row| {
                Ok(VisitorsAndPageViews {
                    active_users: row.count(0)?,
                    screen_page_views: row.count(1)?,
                })
            })
            .await?;
        Ok(rows.pop().unwrap_or_default())
    }

    /// Page-title/URL combinations ranked by pageviews descending, with deterministic tie order.
    /// URL variants are preserved; application code can aggregate them by its own post IDs.
    pub async fn fetch_most_visited_pages(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<MostVisitedPage>, Error> {
        self.fetch(Kind::Pages, period, max_results, offset, |row| {
            Ok(MostVisitedPage {
                page_title: row.dimension_values[0].value.clone(),
                full_page_url: row.dimension_values[1].value.clone(),
                screen_page_views: row.count(0)?,
            })
        })
        .await
    }

    /// Referring URLs ranked by screenPageViews, not sessions or users.
    pub async fn fetch_top_referrers(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<Referrer>, Error> {
        self.fetch(Kind::Referrers, period, max_results, offset, |row| {
            Ok(Referrer {
                page_referrer: row.dimension_values[0].value.clone(),
                screen_page_views: row.count(0)?,
            })
        })
        .await
    }

    /// Countries ranked by screenPageViews, not sessions or users.
    pub async fn fetch_top_countries(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<Country>, Error> {
        self.fetch(Kind::Countries, period, max_results, offset, |row| {
            Ok(Country {
                country: row.dimension_values[0].value.clone(),
                screen_page_views: row.count(0)?,
            })
        })
        .await
    }

    async fn fetch<T: Serialize + DeserializeOwned>(
        &self,
        kind: Kind,
        period: Period,
        max_results: u32,
        offset: u64,
        decode: impl Fn(Row) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        if max_results == 0 || offset > (i64::MAX as u64).saturating_sub(u64::from(max_results)) {
            return Err(Error::Configuration(
                "positive maximum and int64 pagination required".into(),
            ));
        }
        let dimensions = kind.dimensions();
        let metrics = kind.metrics();
        let mut order = Vec::new();
        if matches!(kind, Kind::Daily) {
            order.push(json!({"dimension": {"dimensionName": "date"}, "desc": false}));
        } else if !matches!(kind, Kind::Totals) {
            order.push(json!({"metric": {"metricName": "screenPageViews"}, "desc": true}));
            for dimension in dimensions {
                order.push(json!({"dimension": {"dimensionName": dimension}, "desc": false}));
            }
        }
        let mut request = json!({
            "dateRanges": [period],
            "dimensions": dimensions.iter().map(|name| json!({"name": name})).collect::<Vec<_>>(),
            "metrics": metrics.iter().map(|name| json!({"name": name})).collect::<Vec<_>>(),
            "orderBys": order,
            "offset": offset.to_string(), "limit": max_results.to_string(),
        });
        let key = format!(
            "spatie.analytics.v1.{:x}",
            Sha256::digest(serde_json::to_vec(&(
                &self.identity,
                self.config.endpoint.as_str(),
                &self.config.property_id,
                &request,
            ))?)
        );
        if let Some((cache, _)) = &self.cache
            && let Some(value) = cache.get(&key).await.map_err(Error::Cache)?
        {
            return Ok(value);
        }
        let url = self
            .config
            .endpoint
            .join(&format!(
                "v1beta/properties/{}:runReport",
                self.config.property_id
            ))
            .map_err(|_| Error::Configuration("invalid report endpoint".into()))?;
        let mut result = Vec::new();
        let mut next_offset = offset;
        loop {
            let limit = (max_results - result.len() as u32).min(self.config.page_size);
            request["offset"] = json!(next_offset.to_string());
            request["limit"] = json!(limit.to_string());
            let token = self.auth.token(&self.http).await?;
            let response = self
                .http
                .post(url.clone())
                .bearer_auth(&token)
                .json(&request)
                .send()
                .await
                .map_err(Error::Transport)?;
            let status = response.status();
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok())
                .map(Duration::from_secs);
            let body = response.bytes().await.map_err(Error::Transport)?;
            if !status.is_success() {
                let error: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                return Err(Error::Api {
                    status: status.as_u16(),
                    code: error["error"]["status"].as_str().unwrap_or_default().into(),
                    message: error["error"]["message"]
                        .as_str()
                        .unwrap_or("non-JSON or unrecognized API error")
                        .into(),
                    retry_after,
                });
            }
            let page: Response = serde_json::from_slice(&body)?;
            if page
                .dimension_headers
                .iter()
                .map(|h| h.name.as_str())
                .ne(dimensions.iter().copied())
                || page
                    .metric_headers
                    .iter()
                    .map(|h| h.name.as_str())
                    .ne(metrics.iter().copied())
                || page.rows.iter().any(|r| {
                    r.dimension_values.len() != dimensions.len()
                        || r.metric_values.len() != metrics.len()
                })
                || page.rows.len() > limit as usize
                || (!page.rows.is_empty() && next_offset + page.rows.len() as u64 > page.row_count)
            {
                return Err(Error::InvalidReport(
                    "columns, row sizes, or rowCount do not match the request".into(),
                ));
            }
            if page.rows.is_empty() && next_offset < page.row_count {
                return Err(Error::InvalidReport(
                    "pagination made no progress before rowCount".into(),
                ));
            }
            next_offset += page.rows.len() as u64;
            for row in page.rows {
                result.push(decode(row)?);
            }
            if result.len() == max_results as usize || next_offset >= page.row_count {
                break;
            }
        }
        if let Some((cache, ttl)) = &self.cache {
            cache.put(&key, &result, *ttl).await.map_err(Error::Cache)?;
        }
        Ok(result)
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Daily,
    Totals,
    Pages,
    Referrers,
    Countries,
}

impl Kind {
    fn dimensions(self) -> &'static [&'static str] {
        match self {
            Self::Daily => &["date"],
            Self::Totals => &[],
            Self::Pages => &["pageTitle", "fullPageUrl"],
            Self::Referrers => &["pageReferrer"],
            Self::Countries => &["country"],
        }
    }

    fn metrics(self) -> &'static [&'static str] {
        match self {
            Self::Daily | Self::Totals => &["activeUsers", "screenPageViews"],
            _ => &["screenPageViews"],
        }
    }
}
