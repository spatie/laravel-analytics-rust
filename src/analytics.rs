use std::{fmt, path::Path, sync::Arc, time::Duration};

use laravel::cache::Repository;
use laravel::http::client::{Client, reqwest};
use serde::{Serialize, de::DeserializeOwned};

use crate::auth::ServiceAccount;
use crate::query::{Range, cast};
use crate::report::Row;
use crate::{
    Browser, Config, ConfigurationError, Country, DailyPageVisitorsAndPageViews,
    DailyVisitorsAndPageViews, Error, MinuteRange, MostVisitedPage, OperatingSystem, OrderBy,
    PageVisitorsAndPageViews, Period, Query, Referrer, ReportRow, UserType, VisitorsAndPageViews,
};

/// Shared GA4 authentication, HTTP pool, and optional native framework cache.
/// HTTP, cache and storage operations require an active application scope.
#[derive(Clone)]
pub struct Analytics {
    pub(crate) config: Config,
    pub(crate) auth: Arc<ServiceAccount>,
    pub(crate) http: Client,
    pub(crate) identity: String,
    pub(crate) cache: Option<(Repository, Duration)>,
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
    /// Explicitly load credentials from the configured framework storage disk and attach
    /// the configured cache repository. No network request is made during construction.
    pub async fn from_config(config: Config) -> Result<Self, Error> {
        config.validate()?;
        let disk = laravel::storage::disk(&config.credentials_disk).map_err(Error::Storage)?;
        let credentials = disk
            .get(&config.credentials_path)
            .await
            .map_err(Error::Storage)?;
        let credentials = std::str::from_utf8(&credentials).map_err(Error::CredentialsEncoding)?;
        let mut service = Self::from_service_account_json(config, credentials)?;
        if let Some(store) = service
            .config
            .cache_store
            .as_deref()
            .filter(|_| service.config.cache_lifetime_in_minutes != 0)
        {
            let ttl = service
                .config
                .cache_lifetime_in_minutes
                .checked_mul(60)
                .ok_or(ConfigurationError::CacheLifetime)?;
            service.cache = Some((
                laravel::cache::store(store).map_err(Error::Cache)?,
                Duration::from_secs(ttl),
            ));
        }
        Ok(service)
    }

    /// Read a service-account file, without implicit credential discovery.
    pub fn from_service_account_file(
        config: Config,
        path: impl AsRef<Path>,
    ) -> Result<Self, Error> {
        let json = std::fs::read_to_string(path).map_err(Error::CredentialsIo)?;
        Self::from_service_account_json(config, &json)
    }

    /// Parse trusted service-account JSON and validate its RSA private key.
    pub fn from_service_account_json(config: Config, credentials: &str) -> Result<Self, Error> {
        config.validate()?;
        let auth = ServiceAccount::from_json(credentials)?;
        let identity = auth.cache_identity();
        let http = Client::new()
            .timeout(config.timeout)
            .configure_transport(|transport| {
                transport
                    .redirect(reqwest::redirect::Policy::none())
                    .retry(reqwest::retry::never())
            });
        Ok(Self {
            config,
            auth: Arc::new(auth),
            http,
            identity,
            cache: None,
        })
    }

    /// Cache successful decoded reports. Zero disables caching; errors propagate.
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

    /// Change the property while retaining the shared HTTP pool and authentication.
    pub fn set_property_id(&mut self, property_id: impl Into<String>) -> Result<&mut Self, Error> {
        let config = Config::new(property_id)?;
        self.config.property_id = config.property_id;
        Ok(self)
    }

    /// Run a custom report with filters, ordering, pagination and typed known columns.
    pub async fn get(&self, period: Period, query: &Query) -> Result<Vec<ReportRow>, Error> {
        self.custom(Range::Dates(period), query).await
    }

    /// Run a realtime report. GA4 realtime does not support offset pagination or empty rows.
    pub async fn get_realtime(
        &self,
        period: MinuteRange,
        query: &Query,
    ) -> Result<Vec<ReportRow>, Error> {
        self.custom(Range::Minutes(period), query).await
    }

    async fn custom(&self, range: Range, query: &Query) -> Result<Vec<ReportRow>, Error> {
        self.fetch_request(range, query, |row| {
            query
                .dimensions
                .iter()
                .chain(&query.metrics)
                .zip(row.dimension_values.into_iter().chain(row.metric_values))
                .map(|(name, value)| Ok((name.clone(), cast(name, value.value)?)))
                .collect()
        })
        .await
    }

    /// Visitors and pageviews grouped by page title.
    pub async fn fetch_visitors_and_page_views(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<PageVisitorsAndPageViews>, Error> {
        self.fetch(Kind::Visitors, period, max_results, offset, |mut row| {
            Ok(PageVisitorsAndPageViews {
                page_title: row.take_dimension(0),
                active_users: row.count(0)?,
                screen_page_views: row.count(1)?,
            })
        })
        .await
    }

    /// Visitors and pageviews grouped by page title and date, oldest first.
    pub async fn fetch_visitors_and_page_views_by_date(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<DailyPageVisitorsAndPageViews>, Error> {
        self.fetch(
            Kind::VisitorsByDate,
            period,
            max_results,
            offset,
            |mut row| {
                Ok(DailyPageVisitorsAndPageViews {
                    page_title: row.take_dimension(0),
                    date: row.date(1)?,
                    active_users: row.count(0)?,
                    screen_page_views: row.count(1)?,
                })
            },
        )
        .await
    }

    /// Daily active users and pageviews, oldest first. Missing dates stay missing.
    pub async fn fetch_total_visitors_and_page_views(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<DailyVisitorsAndPageViews>, Error> {
        self.fetch(Kind::Daily, period, max_results, offset, |row| {
            Ok(DailyVisitorsAndPageViews {
                date: row.date(0)?,
                active_users: row.count(0)?,
                screen_page_views: row.count(1)?,
            })
        })
        .await
    }

    /// Distinct period-wide active users and pageviews. Empty reports yield zero counts.
    pub async fn fetch_period_totals(&self, period: Period) -> Result<VisitorsAndPageViews, Error> {
        Ok(self
            .fetch(Kind::Totals, period, 1, 0, |row| {
                Ok(VisitorsAndPageViews {
                    active_users: row.count(0)?,
                    screen_page_views: row.count(1)?,
                })
            })
            .await?
            .pop()
            .unwrap_or_default())
    }

    /// Page-title/URL combinations ranked by pageviews, preserving URL variants.
    pub async fn fetch_most_visited_pages(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<MostVisitedPage>, Error> {
        self.fetch(Kind::Pages, period, max_results, offset, |mut row| {
            Ok(MostVisitedPage {
                page_title: row.take_dimension(0),
                full_page_url: row.take_dimension(1),
                screen_page_views: row.count(0)?,
            })
        })
        .await
    }

    /// Referring URLs ranked by pageviews.
    pub async fn fetch_top_referrers(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<Referrer>, Error> {
        self.fetch(Kind::Referrers, period, max_results, offset, |mut row| {
            Ok(Referrer {
                page_referrer: row.take_dimension(0),
                screen_page_views: row.count(0)?,
            })
        })
        .await
    }

    /// Countries ranked by pageviews.
    pub async fn fetch_top_countries(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<Country>, Error> {
        self.fetch(Kind::Countries, period, max_results, offset, |mut row| {
            Ok(Country {
                country: row.take_dimension(0),
                screen_page_views: row.count(0)?,
            })
        })
        .await
    }

    /// Browsers ranked by pageviews.
    pub async fn fetch_top_browsers(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<Browser>, Error> {
        self.fetch(Kind::Browsers, period, max_results, offset, |mut row| {
            Ok(Browser {
                browser: row.take_dimension(0),
                screen_page_views: row.count(0)?,
            })
        })
        .await
    }

    /// Operating systems ranked by pageviews.
    pub async fn fetch_top_operating_systems(
        &self,
        period: Period,
        max_results: u32,
        offset: u64,
    ) -> Result<Vec<OperatingSystem>, Error> {
        self.fetch(
            Kind::OperatingSystems,
            period,
            max_results,
            offset,
            |mut row| {
                Ok(OperatingSystem {
                    operating_system: row.take_dimension(0),
                    screen_page_views: row.count(0)?,
                })
            },
        )
        .await
    }

    /// Active users grouped by new/returning classification.
    pub async fn fetch_user_types(&self, period: Period) -> Result<Vec<UserType>, Error> {
        self.fetch(Kind::UserTypes, period, 10, 0, |mut row| {
            Ok(UserType {
                new_vs_returning: row.take_dimension(0),
                active_users: row.count(0)?,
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
        let mut query = Query::new(
            kind.metrics().iter().copied(),
            kind.dimensions().iter().copied(),
        )
        .max_results(max_results)
        .offset(offset);
        if matches!(kind, Kind::Daily | Kind::VisitorsByDate) {
            query.order_by.push(OrderBy::dimension("date", false));
        } else if !matches!(kind, Kind::Totals | Kind::Visitors | Kind::UserTypes) {
            query
                .order_by
                .push(OrderBy::metric("screenPageViews", true));
            for dimension in &query.dimensions {
                query.order_by.push(OrderBy::dimension(dimension, false));
            }
        }
        self.fetch_request(Range::Dates(period), &query, decode)
            .await
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Daily,
    Totals,
    Pages,
    Referrers,
    Countries,
    Visitors,
    VisitorsByDate,
    Browsers,
    OperatingSystems,
    UserTypes,
}

impl Kind {
    fn dimensions(self) -> &'static [&'static str] {
        match self {
            Self::Daily => &["date"],
            Self::Totals => &[],
            Self::Pages => &["pageTitle", "fullPageUrl"],
            Self::Referrers => &["pageReferrer"],
            Self::Countries => &["country"],
            Self::Visitors => &["pageTitle"],
            Self::VisitorsByDate => &["pageTitle", "date"],
            Self::Browsers => &["browser"],
            Self::OperatingSystems => &["operatingSystem"],
            Self::UserTypes => &["newVsReturning"],
        }
    }
    fn metrics(self) -> &'static [&'static str] {
        match self {
            Self::Daily | Self::Totals | Self::Visitors | Self::VisitorsByDate => {
                &["activeUsers", "screenPageViews"]
            }
            Self::UserTypes => &["activeUsers"],
            _ => &["screenPageViews"],
        }
    }
}
