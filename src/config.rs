//! Client configuration.

use std::env;
use std::fmt;
use std::time::Duration;

use reqwest::header::{HeaderName, HeaderValue};

use crate::error::{Error, Result};

/// The NetLicensing API.
pub const DEFAULT_BASE_URL: &str = "https://go.netlicensing.io/core/v2/rest";
/// Time for a whole request.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Time to connect.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Retries of a failed request.
pub const DEFAULT_RETRIES: u32 = 2;
/// Wait before the first retry; it doubles with each further retry.
pub const DEFAULT_RETRY_BACKOFF: Duration = Duration::from_millis(250);
/// Longest `Retry-After` the client waits for.
pub const DEFAULT_MAX_RETRY_AFTER: Duration = Duration::from_secs(60);

/// Configuration of a [`crate::NetLicensingClient`].
///
/// Environment variables are read only by [`Config::from_env`]; a `Config` built with
/// `..Default::default()` never touches the environment.
#[derive(Clone)]
pub struct Config {
    /// API base URL; [`DEFAULT_BASE_URL`] unless you test against a mock.
    pub base_url: String,
    /// API key, sent as Basic auth user `apiKey`. Takes precedence over username/password.
    pub api_key: Option<String>,
    /// Vendor username (Basic auth). Use API keys in software you ship.
    pub username: Option<String>,
    /// Vendor password.
    pub password: Option<String>,
    /// PEM public key that matches the `privateKey` of the API key. When set, every validation
    /// asks for the signed XML response and fails unless its signature matches. Needs `api_key`
    /// and the `signature` feature (on by default).
    pub public_key: Option<String>,
    /// Time for a whole request.
    pub timeout: Duration,
    /// Time to connect.
    pub connect_timeout: Duration,
    /// Number of retries (a value of `2` means at most three attempts).
    pub retries: u32,
    /// Wait before the first retry; it doubles with each further retry.
    pub retry_backoff: Duration,
    /// Longest `Retry-After` the client is willing to sleep; a longer one fails the call instead.
    pub max_retry_after: Duration,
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
            public_key: None,
            timeout: DEFAULT_TIMEOUT,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            retries: DEFAULT_RETRIES,
            retry_backoff: DEFAULT_RETRY_BACKOFF,
            max_retry_after: DEFAULT_MAX_RETRY_AFTER,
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
            .field("public_key", &self.public_key.as_ref().map(|_| "PEM"))
            .field("timeout", &self.timeout)
            .field("connect_timeout", &self.connect_timeout)
            .field("retries", &self.retries)
            .field("retry_backoff", &self.retry_backoff)
            .field("max_retry_after", &self.max_retry_after)
            .field("headers", &self.headers)
            .finish()
    }
}

impl Config {
    /// Base URL from `NETLICENSING_BASE_URL`, credentials from `NETLICENSING_API_KEY` or
    /// `NETLICENSING_USERNAME` + `NETLICENSING_PASSWORD`, and the same tuning variables as the
    /// other NetLicensing clients. Invalid numbers, and a timeout of zero, fall back to the
    /// defaults.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] when the result does not pass [`Config::validate`]: a base URL
    /// without `http://` or `https://`, or a username without a password or the reverse.
    pub fn from_env() -> Result<Self> {
        let config = Self {
            base_url: env_string("NETLICENSING_BASE_URL")
                .unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
            api_key: env_string("NETLICENSING_API_KEY"),
            username: env_string("NETLICENSING_USERNAME"),
            password: env_string("NETLICENSING_PASSWORD"),
            timeout: env_timeout("NETLICENSING_TIMEOUT", DEFAULT_TIMEOUT),
            connect_timeout: env_timeout("NETLICENSING_CONNECT_TIMEOUT", DEFAULT_CONNECT_TIMEOUT),
            retries: env_string("NETLICENSING_RETRIES")
                .and_then(|value| value.parse().ok())
                .unwrap_or(DEFAULT_RETRIES),
            retry_backoff: env_duration("NETLICENSING_RETRY_BACKOFF", DEFAULT_RETRY_BACKOFF),
            max_retry_after: env_duration("NETLICENSING_MAX_RETRY_AFTER", DEFAULT_MAX_RETRY_AFTER),
            ..Self::default()
        };
        config.validate()?;
        Ok(config)
    }

    /// Check the configuration before an HTTP client is built.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for a base URL without `http://` or `https://`, an empty API key, a
    /// public key without an API key, a username without a password or the reverse, an invalid
    /// extra header, or a timeout of zero.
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
        if self.public_key.is_some() && self.api_key.is_none() {
            return Err(Error::Validation(
                "public_key needs api_key: NetLicensing signs validation responses only for API keys with a privateKey".into(),
            ));
        }
        if self.username.is_some() != self.password.is_some() {
            return Err(Error::Validation(
                "username and password must be set together".into(),
            ));
        }
        for (name, value) in &self.headers {
            if HeaderName::from_bytes(name.as_bytes()).is_err() {
                return Err(Error::Validation(format!("invalid header name {name:?}")));
            }
            // the value may be a secret, so the message leaves it out
            if HeaderValue::from_str(value).is_err() {
                return Err(Error::Validation(format!("invalid value of header {name}")));
            }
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
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .unwrap_or(default)
}

/// Like [`env_duration`], but zero is invalid too.
fn env_timeout(name: &str, default: Duration) -> Duration {
    Some(env_duration(name, default))
        .filter(|duration| !duration.is_zero())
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
    fn from_env_reads_every_variable_and_ignores_bad_values() {
        // The only test that touches the environment, so no other test races with it.
        let variables = [
            ("NETLICENSING_BASE_URL", "https://example.test/rest"),
            ("NETLICENSING_API_KEY", " key "),
            ("NETLICENSING_TIMEOUT", "1.5"),
            ("NETLICENSING_CONNECT_TIMEOUT", "-3"),
            ("NETLICENSING_RETRIES", "x"),
            ("NETLICENSING_RETRY_BACKOFF", "0"),
            ("NETLICENSING_MAX_RETRY_AFTER", "NaN"),
        ];
        for (name, value) in variables {
            env::set_var(name, value);
        }
        let config = Config::from_env();
        for (name, _) in variables {
            env::remove_var(name);
        }
        let config = config.unwrap();
        assert_eq!(config.base_url, "https://example.test/rest");
        assert_eq!(config.api_key.as_deref(), Some("key"));
        assert_eq!(config.timeout, Duration::from_millis(1500));
        assert_eq!(config.connect_timeout, DEFAULT_CONNECT_TIMEOUT);
        assert_eq!(config.retries, DEFAULT_RETRIES);
        assert_eq!(config.retry_backoff, Duration::ZERO);
        assert_eq!(config.max_retry_after, DEFAULT_MAX_RETRY_AFTER);
        assert!(config.username.is_none());

        // too large for a Duration, and zero where a timeout needs more
        let variables = [
            ("NETLICENSING_TIMEOUT", "1e20"),
            ("NETLICENSING_CONNECT_TIMEOUT", "0"),
        ];
        for (name, value) in variables {
            env::set_var(name, value);
        }
        let config = Config::from_env();
        for (name, _) in variables {
            env::remove_var(name);
        }
        let config = config.unwrap();
        assert_eq!(config.timeout, DEFAULT_TIMEOUT);
        assert_eq!(config.connect_timeout, DEFAULT_CONNECT_TIMEOUT);
    }

    #[test]
    fn invalid_configurations_are_refused() {
        let invalid = [
            Config {
                base_url: "ftp://example.test".into(),
                ..Config::default()
            },
            Config {
                username: Some("user".into()),
                ..Config::default()
            },
            Config {
                timeout: Duration::ZERO,
                ..Config::default()
            },
            Config {
                public_key: Some("PEM".into()),
                username: Some("user".into()),
                password: Some("password".into()),
                ..Config::default()
            },
        ];
        for config in invalid {
            assert!(
                matches!(config.validate(), Err(Error::Validation(_))),
                "{config:?}"
            );
        }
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
