use std::time::Duration;

/// Invalid settings that callers can correct before requesting a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ConfigurationError {
    /// The property ID is empty or contains anything other than ASCII digits.
    #[error("property ID must contain only digits")]
    PropertyId,
    /// The endpoint is not an HTTPS origin or loopback HTTP origin.
    #[error("endpoint must be an HTTPS origin or loopback HTTP origin")]
    Endpoint,
    /// The request timeout is zero.
    #[error("timeout must be positive")]
    Timeout,
    /// The page size is outside Google's supported range.
    #[error("page size must be 1..=250000")]
    PageSize,
    /// The configured cache lifetime cannot be represented in seconds.
    #[error("cache lifetime exceeds duration range")]
    CacheLifetime,
    /// Credentials are not a service account with an email address.
    #[error("service_account credentials with client_email required")]
    ServiceAccount,
    /// Credentials contain an invalid token URI.
    #[error("invalid token URI")]
    TokenUri,
    /// The period starts after it ends.
    #[error("start date is after end date")]
    PeriodOrder,
    /// Calendar arithmetic exceeded the supported date range.
    #[error("period exceeds date range")]
    PeriodOverflow,
    /// Realtime minutes must satisfy 0 <= end <= start <= 29.
    #[error("realtime range requires 0 <= end <= start <= 29")]
    MinuteRange,
    /// A query has no metrics or an empty column name.
    #[error("at least one metric and nonempty column names required")]
    Columns,
    /// The row limit is zero or pagination exceeds Google's signed int64 range.
    #[error("positive maximum and int64 pagination required")]
    Pagination,
    /// Realtime does not support offsets or empty rows.
    #[error("realtime reports do not support offset or keep_empty_rows")]
    RealtimeOptions,
}

/// A successful response that cannot be decoded into the requested report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ReportError {
    /// Columns, row sizes, or row count do not match the request.
    #[error("columns, row sizes, or rowCount do not match the request")]
    Shape,
    /// An empty page arrived before the reported final row.
    #[error("pagination made no progress before rowCount")]
    Pagination,
    /// A date is not a valid GA4 YYYYMMDD calendar date.
    #[error("invalid GA4 date")]
    Date,
    /// A count is not a nonnegative integer that fits in u64.
    #[error("expected a nonnegative integer count")]
    Count,
}

/// Failures are returned to the caller; they are never replaced with empty reports.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Invalid property ID, period, endpoint, or pagination argument.
    #[error("invalid analytics configuration: {0}")]
    Configuration(#[from] ConfigurationError),
    /// Reading a service-account file failed.
    #[error("could not read analytics credentials")]
    CredentialsIo(#[source] std::io::Error),
    /// The configured framework credentials disk or file could not be read.
    #[error("could not read analytics credentials from storage: {0}")]
    Storage(laravel::Error),
    /// The credential file is not UTF-8 JSON.
    #[error("analytics credentials must be UTF-8 JSON")]
    CredentialsEncoding(#[source] std::str::Utf8Error),
    /// Service-account JSON fields are missing or malformed.
    #[error("invalid analytics service-account JSON")]
    CredentialsJson(#[source] serde_json::Error),
    /// Parsing or signing the service-account RSA key failed.
    #[error("invalid analytics service-account credentials")]
    Credentials(#[source] jsonwebtoken::errors::Error),
    /// Google rejected the service-account token exchange. No automatic retries occur.
    #[error("analytics authentication returned HTTP {status} ({code}): {message}")]
    Authentication {
        /// Token endpoint HTTP status.
        status: u16,
        /// OAuth error code such as invalid_grant.
        code: String,
        /// OAuth error description.
        message: String,
    },
    /// Connection, TLS or response-body failure during authentication.
    #[error("analytics authentication transport failed")]
    AuthenticationTransport(#[source] laravel::http::client::Error),
    /// The token endpoint returned an unusable success response.
    #[error("invalid analytics token response")]
    InvalidTokenResponse,
    /// The token exchange exceeded the configured timeout.
    #[error("analytics authentication timed out")]
    AuthenticationTimeout,
    /// The application clock cannot timestamp a service-account assertion.
    #[error("system clock is before Unix epoch")]
    Clock(#[source] std::num::TryFromIntError),
    /// DNS, TLS, connection, timeout, or response-body read failure.
    #[error("analytics HTTP transport failed")]
    Transport(#[source] laravel::http::client::Error),
    /// Google rejected the report. Retry policy belongs to the caller.
    #[error("analytics API returned HTTP {status} ({code}): {message}")]
    Api {
        /// HTTP status, including 401, 403, 429, and 5xx.
        status: u16,
        /// Google status name, or an empty string for a non-JSON error.
        code: String,
        /// Google error message, or a generic message for a non-JSON error.
        message: String,
        /// Retry-After delay when expressed as seconds.
        retry_after: Option<Duration>,
    },
    /// A successful HTTP response contained invalid JSON.
    #[error("invalid analytics JSON response")]
    Json(#[from] serde_json::Error),
    /// Response columns, values, or pagination were inconsistent.
    #[error("invalid analytics report: {0}")]
    InvalidReport(#[from] ReportError),
    /// The configured real framework cache failed.
    #[error("analytics cache operation failed: {0}")]
    Cache(laravel::Error),
}
