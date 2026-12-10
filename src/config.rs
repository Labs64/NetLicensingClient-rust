//! Client configuration.

use std::env;
use std::fmt;
use std::time::Duration;

use crate::error::{Error, Result};

pub const DEFAULT_BASE_URL: &str = "https://go.netlicensing.io/core/v2/rest";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const DEFAULT_RETRIES: u32 = 2;
pub const DEFAULT_RETRY_BACKOFF: Duration = Duration::from_millis(250);
pub const DEFAULT_MAX_RETRY_AFTER: Duration = Duration::from_secs(60);

/// Configuration of a [`crate::NetLicensingClient`].
///
/// Environment variables are read only by [`Config::from_env`]; a `Config` built with
/// `..Default::default()` never touches the environment.
#[derive(Clone)]
pub struct Config {
    pub base_url: String,
    /// API key, sent as Basic auth user `apiKey`. Do not set it together with username/password.
    pub api_key: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub timeout: Duration,
    pub connect_timeout: Duration,
    /// Number of retries (a value of `2` means at most three attempts).
    pub retries: u32,
    pub retry_backoff: Duration,
    /// Longest `Retry-After` the client is willing to sleep; a longer one fails the call instead.
    pub max_retry_after: Duration,
    /// TLS certificate verification.
    pub verify: bool,
    /// Extra headers sent with every request.
    pub headers: Vec<(String, String)>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_string(),
            api_key: None,
            username: None,
            password: None,
            timeout: DEFAULT_TIMEOUT,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            retries: DEFAULT_RETRIES,
            retry_backoff: DEFAULT_RETRY_BACKOFF,
            max_retry_after: DEFAULT_MAX_RETRY_AFTER,
            verify: true,
            headers: Vec::new(),
        }
    }
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "***"))
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .field("timeout", &self.timeout)
            .field("connect_timeout", &self.connect_timeout)
            .field("retries", &self.retries)
            .field("retry_backoff", &self.retry_backoff)
            .field("max_retry_after", &self.max_retry_after)
            .field("verify", &self.verify)
            .field("headers", &self.headers)
            .finish()
    }
}

impl Config {
    /// Base URL from `NETLICENSING_BASE_URL`, credentials from `NETLICENSING_API_KEY` or
    /// `NETLICENSING_USERNAME` + `NETLICENSING_PASSWORD`, and the same tuning variables as the
    /// other NetLicensing clients. Invalid values fall back to the defaults.
    pub fn from_env() -> Result<Self> {
        let config = Self {
            base_url: env_string("NETLICENSING_BASE_URL")
                .unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
            api_key: env_string("NETLICENSING_API_KEY"),
            username: env_string("NETLICENSING_USERNAME"),
            password: env_string("NETLICENSING_PASSWORD"),
            timeout: env_duration("NETLICENSING_TIMEOUT", DEFAULT_TIMEOUT),
            connect_timeout: env_duration("NETLICENSING_CONNECT_TIMEOUT", DEFAULT_CONNECT_TIMEOUT),
            retries: env_string("NETLICENSING_RETRIES")
                .and_then(|value| value.parse().ok())
                .unwrap_or(DEFAULT_RETRIES),
            retry_backoff: env_duration("NETLICENSING_RETRY_BACKOFF", DEFAULT_RETRY_BACKOFF),
            max_retry_after: env_duration("NETLICENSING_MAX_RETRY_AFTER", DEFAULT_MAX_RETRY_AFTER),
            verify: env_string("NETLICENSING_VERIFY")
                .map(|value| {
                    !matches!(
                        value.to_ascii_lowercase().as_str(),
                        "0" | "false" | "no" | "off"
                    )
                })
                .unwrap_or(true),
            ..Self::default()
        };
        config.validate()?;
        Ok(config)
    }

    /// Check the configuration before an HTTP client is built.
    pub fn validate(&self) -> Result<()> {
        if !(self.base_url.starts_with("http://") || self.base_url.starts_with("https://")) {
            return Err(Error::Validation(
                "base_url must start with http:// or https://".into(),
            ));
        }
        if self
            .api_key
            .as_ref()
            .is_some_and(|key| key.trim().is_empty())
        {
            return Err(Error::Validation(
                "api_key must not be empty; use None to authenticate with username/password".into(),
            ));
        }
        if self.username.is_some() != self.password.is_some() {
            return Err(Error::Validation(
                "username and password must be set together".into(),
            ));
        }
        if self.timeout.is_zero() || self.connect_timeout.is_zero() {
            return Err(Error::Validation(
                "timeout and connect_timeout must be greater than zero".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn normalized(mut self) -> Result<Self> {
        self.base_url = self.base_url.trim().trim_end_matches('/').to_string();
        self.validate()?;
        Ok(self)
    }
}

fn env_string(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn env_duration(name: &str, default: Duration) -> Duration {
    env_string(name)
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        .map(Duration::from_secs_f64)
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_masks_secrets() {
        let config = Config {
            api_key: Some("secret-key".into()),
            password: Some("secret-password".into()),
            username: Some("user".into()),
            ..Config::default()
        };
        let debug = format!("{config:?}");
        assert!(!debug.contains("secret-key"));
        assert!(!debug.contains("secret-password"));
    }

    #[test]
    fn base_url_is_normalized() {
        let config = Config {
            base_url: "https://example.test/rest///".into(),
            ..Config::default()
        }
        .normalized()
        .unwrap();
        assert_eq!(config.base_url, "https://example.test/rest");
    }

    #[test]
    fn empty_api_key_is_refused() {
        let config = Config {
            api_key: Some("  ".into()),
            ..Config::default()
        };
        assert!(matches!(config.validate(), Err(Error::Validation(_))));
    }
}
