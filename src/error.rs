use std::time::Duration;

/// Failures are returned to the caller; they are never replaced with empty reports.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Invalid property ID, period, endpoint, or pagination argument.
    #[error("invalid analytics configuration: {0}")]
    Configuration(String),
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
    AuthenticationTransport(#[source] reqwest::Error),
    /// The token endpoint returned an unusable success response.
    #[error("invalid analytics token response")]
    InvalidTokenResponse,
    /// The token exchange exceeded the configured timeout.
    #[error("analytics authentication timed out")]
    AuthenticationTimeout,
    /// DNS, TLS, connection, timeout, or response-body read failure.
    #[error("analytics HTTP transport failed")]
    Transport(#[source] reqwest::Error),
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
    InvalidReport(String),
    /// The configured real framework cache failed.
    #[error("analytics cache operation failed: {0}")]
    Cache(laravel::Error),
}
