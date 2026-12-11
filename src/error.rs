//! Typed errors returned by the client.

use std::fmt;

/// Result alias used by every fallible operation of this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// One `infos.info[]` entry of a NetLicensing response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    /// Id of the message, for example `NotFoundException`.
    pub id: Option<String>,
    /// `ERROR`, `WARNING` or `INFO`.
    pub kind: Option<String>,
    /// Text of the message.
    pub value: Option<String>,
}

impl Info {
    /// True for an `ERROR` message.
    pub fn is_error(&self) -> bool {
        self.kind.as_deref() == Some("ERROR")
    }
}

/// A NetLicensing API error response (HTTP status plus the parsed envelope).
#[derive(Debug, Clone)]
pub struct ApiError {
    /// HTTP status. A missing entity is 400 with `NotFoundException`, not 404.
    pub status_code: u16,
    /// Id of the first `ERROR` info, for example `NotFoundException`.
    pub error_id: Option<String>,
    /// The `ERROR` texts of the response; without any, its other message texts; without those,
    /// the HTTP reason. When the response is not from NetLicensing, the HTTP reason and a note
    /// that says so.
    pub message: String,
    /// All messages of the response.
    pub infos: Vec<Info>,
    /// Seconds the server asked the client to wait, from the `Retry-After` header.
    pub retry_after: Option<f64>,
    /// `false` when a gateway or proxy answered instead of NetLicensing.
    pub netlicensing_response: bool,
    /// HTTP method of the request.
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
#[non_exhaustive]
pub enum Error {
    /// The API answered with an error (any status that is not mapped to a more specific variant).
    #[error("NetLicensing API error: {0}")]
    Api(Box<ApiError>),
    /// The first error info was `NotFoundException`.
    #[error("NetLicensing resource not found: {0}")]
    NotFound(Box<ApiError>),
    /// HTTP 401 or 403: wrong credentials, or a role that may not call this operation.
    #[error("NetLicensing authentication failed: {0}")]
    Auth(Box<ApiError>),
    /// HTTP 402.
    #[error("NetLicensing payment required: {0}")]
    PaymentRequired(Box<ApiError>),
    /// HTTP 429.
    #[error("NetLicensing rate limit exceeded: {0}")]
    RateLimited(Box<ApiError>),
    /// A successful response could not be understood (not a NetLicensing envelope, unparsable item).
    #[error("NetLicensing response error: {0}")]
    InvalidResponse(String),
    /// The request did not reach NetLicensing, or the answer could not be read.
    #[error("NetLicensing request failed: {0}")]
    Network(String),
    /// No answer within [`crate::Config::timeout`].
    #[error("NetLicensing request timed out: {0}")]
    Timeout(String),
    /// A signed validation response failed the signature check, or was not signed.
    #[error("NetLicensing signature check failed: {0}")]
    Signature(String),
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

    /// HTTP status of an API error.
    pub fn status_code(&self) -> Option<u16> {
        self.api_error().map(|error| error.status_code)
    }

    /// Id of the first `ERROR` message of an API error.
    pub fn error_id(&self) -> Option<&str> {
        self.api_error().and_then(|error| error.error_id.as_deref())
    }

    /// Seconds from the `Retry-After` header of an API error.
    pub fn retry_after(&self) -> Option<f64> {
        self.api_error().and_then(|error| error.retry_after)
    }

    /// Messages of an API error; empty for other errors.
    pub fn infos(&self) -> &[Info] {
        self.api_error()
            .map(|error| error.infos.as_slice())
            .unwrap_or_default()
    }

    /// True when the entity does not exist (`NotFoundException`).
    pub fn is_not_found(&self) -> bool {
        matches!(self, Error::NotFound(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_api_errors_have_no_api_details() {
        let error = Error::Timeout("GET product".into());
        assert!(error.api_error().is_none());
        assert_eq!(error.status_code(), None);
        assert_eq!(error.error_id(), None);
        assert_eq!(error.retry_after(), None);
        assert!(error.infos().is_empty());
        assert!(!error.is_not_found());
        assert_eq!(
            error.to_string(),
            "NetLicensing request timed out: GET product"
        );
    }

    #[test]
    fn api_errors_display_status_message_and_id() {
        let error = Error::RateLimited(Box::new(ApiError {
            status_code: 429,
            error_id: Some("RateLimitException".into()),
            message: "Too many requests".into(),
            infos: Vec::new(),
            retry_after: Some(2.0),
            netlicensing_response: true,
            method: "GET".into(),
            path: "product".into(),
        }));
        assert_eq!(
            error.to_string(),
            "NetLicensing rate limit exceeded: HTTP 429: Too many requests (RateLimitException)"
        );
        assert_eq!(error.retry_after(), Some(2.0));
    }
}
