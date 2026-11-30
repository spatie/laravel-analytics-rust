use std::time::Duration;

use crate::Error;

/// Application analytics settings, discoverable as a native typed config section.
/// Credentials are loaded only when explicitly requested with `Analytics::from_config`.
#[derive(Clone, Debug, laravel::config::Section)]
pub struct Config {
    /// Numeric GA4 property ID, read from ANALYTICS_PROPERTY_ID.
    #[env("ANALYTICS_PROPERTY_ID")]
    pub property_id: String,
    /// Named framework storage disk containing the service-account JSON.
    #[env("ANALYTICS_CREDENTIALS_DISK")]
    #[section(default = "local".to_owned())]
    pub credentials_disk: String,
    /// Path relative to that disk, never a public asset path.
    #[env("ANALYTICS_CREDENTIALS_PATH")]
    #[section(default = "analytics/service-account-credentials.json".to_owned())]
    pub credentials_path: String,
    /// Optional named framework cache store; None disables caching.
    #[env("ANALYTICS_CACHE_STORE")]
    pub cache_store: Option<String>,
    /// Successful report lifetime in minutes. Zero disables caching.
    #[env("ANALYTICS_CACHE_LIFETIME_IN_MINUTES")]
    #[section(default = 1440)]
    pub cache_lifetime_in_minutes: u64,
    #[section(default = reqwest::Url::parse("https://analyticsdata.googleapis.com/").expect("static URL"))]
    pub(crate) endpoint: reqwest::Url,
    #[section(default = Duration::from_secs(30))]
    pub(crate) timeout: Duration,
    #[section(default = 10_000)]
    pub(crate) page_size: u32,
}

impl Config {
    /// Use a numeric GA4 property ID (not a measurement ID).
    pub fn new(property_id: impl Into<String>) -> Result<Self, Error> {
        let config = Self {
            property_id: property_id.into(),
            ..Self::default()
        };
        config.validate()?;
        Ok(config)
    }

    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.property_id.is_empty() || !self.property_id.bytes().all(|c| c.is_ascii_digit()) {
            return Err(Error::Configuration(
                "property ID must contain only digits".into(),
            ));
        }
        Ok(())
    }

    /// Override the trusted report origin. Only HTTPS or loopback HTTP is accepted.
    pub fn endpoint(mut self, url: &str) -> Result<Self, Error> {
        self.endpoint = endpoint(url)?;
        Ok(self)
    }

    /// Positive timeout per report or OAuth request.
    pub fn timeout(mut self, timeout: Duration) -> Result<Self, Error> {
        if timeout.is_zero() {
            return Err(Error::Configuration("timeout must be positive".into()));
        }
        self.timeout = timeout;
        Ok(self)
    }

    /// Maximum rows per request, from 1 through 250,000.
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
