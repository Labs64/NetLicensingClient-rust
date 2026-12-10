//! Typed errors returned by the client.

use std::fmt;

/// Result alias used by every fallible operation of this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// One `infos.info[]` entry of a NetLicensing response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub id: Option<String>,
    /// `ERROR`, `WARNING` or `INFO`.
    pub kind: Option<String>,
    pub value: Option<String>,
}

impl Info {
    pub fn is_error(&self) -> bool {
        self.kind.as_deref() == Some("ERROR")
    }
}

/// A NetLicensing API error response (HTTP status plus the parsed envelope).
#[derive(Debug, Clone)]
pub struct ApiError {
    pub status_code: u16,
    /// Id of the first `ERROR` info, for example `NotFoundException`.
    pub error_id: Option<String>,
    pub message: String,
    pub infos: Vec<Info>,
    /// Seconds the server asked the client to wait, from the `Retry-After` header.
    pub retry_after: Option<f64>,
    /// `false` when a gateway or proxy answered instead of NetLicensing.
    pub netlicensing_response: bool,
    pub method: String,
    /// Request path with token numbers masked.
    pub path: String,
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HTTP {}: {}", self.status_code, self.message)?;
        if let Some(id) = &self.error_id {
            write!(f, " ({id})")?;
        }
        Ok(())
    }
}

/// Everything that can go wrong in a client call.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The API answered with an error (any status that is not mapped to a more specific variant).
    #[error("NetLicensing API error: {0}")]
    Api(Box<ApiError>),
    /// The first error info was `NotFoundException`.
    #[error("NetLicensing resource not found: {0}")]
    NotFound(Box<ApiError>),
    /// HTTP 401 or 403.
    #[error("NetLicensing authentication failed: {0}")]
    Auth(Box<ApiError>),
    #[error("NetLicensing payment required: {0}")]
    PaymentRequired(Box<ApiError>),
    /// HTTP 429.
    #[error("NetLicensing rate limit exceeded: {0}")]
    RateLimited(Box<ApiError>),
    /// A successful response could not be understood (not a NetLicensing envelope, unparsable item).
    #[error("NetLicensing response error: {0}")]
    InvalidResponse(String),
    #[error("NetLicensing request failed: {0}")]
    Network(String),
    #[error("NetLicensing request timed out: {0}")]
    Timeout(String),
    /// Invalid client-side input (empty entity number, bad config, unsupported value).
    #[error("NetLicensing validation error: {0}")]
    Validation(String),
}

impl Error {
    /// The API error behind this error, when there is one.
    pub fn api_error(&self) -> Option<&ApiError> {
        match self {
            Error::Api(error)
            | Error::NotFound(error)
            | Error::Auth(error)
            | Error::PaymentRequired(error)
            | Error::RateLimited(error) => Some(error),
            _ => None,
        }
    }

    pub fn status_code(&self) -> Option<u16> {
        self.api_error().map(|error| error.status_code)
    }

    pub fn error_id(&self) -> Option<&str> {
        self.api_error().and_then(|error| error.error_id.as_deref())
    }

    pub fn retry_after(&self) -> Option<f64> {
        self.api_error().and_then(|error| error.retry_after)
    }

    pub fn infos(&self) -> &[Info] {
        self.api_error()
            .map(|error| error.infos.as_slice())
            .unwrap_or_default()
    }

    pub fn is_not_found(&self) -> bool {
        matches!(self, Error::NotFound(_))
    }
}
