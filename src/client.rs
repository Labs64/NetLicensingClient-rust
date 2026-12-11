//! The synchronous client and its HTTP gateway.

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{HeaderMap, CONTENT_TYPE, RETRY_AFTER};
use reqwest::StatusCode;

use crate::config::Config;
use crate::envelope;
use crate::error::{ApiError, Error, Info, Result};
use crate::form::Form;
use crate::models::*;
use crate::resource::Resource;
use crate::services::{LicensingModels, Reporting, Utility};

const USER_AGENT: &str = concat!("NetLicensing/Rust ", env!("CARGO_PKG_VERSION"));
const RETRYABLE_STATUS: [u16; 6] = [408, 429, 500, 502, 503, 504];

pub(crate) struct Inner {
    pub(crate) config: Config,
    #[cfg(feature = "signature")]
    pub(crate) public_key: Option<crate::signature::PublicKey>,
    http: reqwest::blocking::Client,
}

/// Synchronous NetLicensing client.
///
/// One client holds one connection pool; clone it (cheap) to share it between threads. Each
/// field is the service of one endpoint.
///
/// ```no_run
/// use netlicensing::NetLicensingClient;
///
/// # fn main() -> netlicensing::Result<()> {
/// let client = NetLicensingClient::new("YOUR_API_KEY")?;
/// let product = client.products.get("P-1")?;
/// println!("{:?}", product.name);
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct NetLicensingClient {
    inner: Arc<Inner>,
    /// Products (`product`).
    pub products: Resource<Product>,
    /// Product modules (`productmodule`).
    pub product_modules: Resource<ProductModule>,
    /// License templates (`licensetemplate`).
    pub license_templates: Resource<LicenseTemplate>,
    /// Licensees, validation and transfer (`licensee`).
    pub licensees: Resource<Licensee>,
    /// Licenses (`license`).
    pub licenses: Resource<License>,
    /// API keys, shop and action tokens (`token`).
    pub tokens: Resource<Token>,
    /// Transactions (`transaction`).
    pub transactions: Resource<Transaction>,
    /// Payment methods (`paymentmethod`).
    pub payment_methods: Resource<PaymentMethod>,
    /// Bundles (`bundle`).
    pub bundles: Resource<Bundle>,
    /// Webhook notifications (`notification`).
    pub notifications: Resource<Notification>,
    /// Reference data (`utility`).
    pub utility: Utility,
    /// Licensing model operations (`licensingmodel`).
    pub licensing_models: LicensingModels,
    /// Reports (`reporting`).
    pub reporting: Reporting,
}

impl std::fmt::Debug for NetLicensingClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetLicensingClient")
            .field("config", &self.inner.config)
            .finish_non_exhaustive()
    }
}

impl NetLicensingClient {
    /// Client that authenticates with an API key; all other settings at their defaults.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] when the key is empty.
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        Self::with_config(Config {
            api_key: Some(api_key.into()),
            ..Config::default()
        })
    }

    /// Client configured from `NETLICENSING_*` environment variables.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] when the variables give an invalid configuration; see
    /// [`Config::from_env`].
    pub fn from_env() -> Result<Self> {
        Self::with_config(Config::from_env()?)
    }

    /// Client with a full configuration.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for an invalid configuration, before any request is sent.
    pub fn with_config(config: Config) -> Result<Self> {
        let config = config.normalized()?;
        #[cfg(feature = "signature")]
        let public_key = config
            .public_key
            .as_deref()
            .map(crate::signature::PublicKey::from_pem)
            .transpose()?;
        #[cfg(not(feature = "signature"))]
        if config.public_key.is_some() {
            return Err(Error::Validation(
                "public_key needs the \"signature\" feature of the netlicensing crate".into(),
            ));
        }
        let builder = reqwest::blocking::Client::builder()
            .timeout(config.timeout)
            .connect_timeout(config.connect_timeout);
        let http = builder
            .build()
            .map_err(|error| Error::Validation(format!("cannot build HTTP client: {error}")))?;
        let inner = Arc::new(Inner {
            config,
            #[cfg(feature = "signature")]
            public_key,
            http,
        });

        Ok(Self {
            products: Resource::new(Arc::clone(&inner)),
            product_modules: Resource::new(Arc::clone(&inner)),
            license_templates: Resource::new(Arc::clone(&inner)),
            licensees: Resource::new(Arc::clone(&inner)),
            licenses: Resource::new(Arc::clone(&inner)),
            tokens: Resource::new(Arc::clone(&inner)),
            transactions: Resource::new(Arc::clone(&inner)),
            payment_methods: Resource::new(Arc::clone(&inner)),
            bundles: Resource::new(Arc::clone(&inner)),
            notifications: Resource::new(Arc::clone(&inner)),
            utility: Utility::new(Arc::clone(&inner)),
            licensing_models: LicensingModels::new(Arc::clone(&inner)),
            reporting: Reporting::new(Arc::clone(&inner)),
            inner,
        })
    }

    /// The configuration in use.
    pub fn config(&self) -> &Config {
        &self.inner.config
    }

    /// Shortcut for `client.licensees.validate(...)`.
    ///
    /// # Errors
    ///
    /// See [`Resource::validate`].
    pub fn validate(
        &self,
        licensee_number: &str,
        parameters: &ValidationParameters,
    ) -> Result<ValidationResult> {
        self.licensees.validate(licensee_number, parameters)
    }
}

impl Inner {
    pub(crate) fn send(
        &self,
        method: &'static str,
        path: &str,
        query: &[(String, String)],
        form: Option<&Form>,
        accept: Option<&str>,
        retry: bool,
    ) -> Result<String> {
        let url = format!("{}/{}", self.config.base_url, path);
        let http_method = reqwest::Method::from_bytes(method.as_bytes())
            .map_err(|_| Error::Validation(format!("invalid HTTP method {method}")))?;
        let mut attempt = 0u32;

        loop {
            let mut request = self
                .http
                .request(http_method.clone(), &url)
                .header(
                    reqwest::header::ACCEPT,
                    accept.unwrap_or("application/json"),
                )
                .header(reqwest::header::USER_AGENT, USER_AGENT);
            if !query.is_empty() {
                request = request.query(query);
            }
            if let Some(form) = form {
                request = request.form(form);
            }
            for (name, value) in &self.config.headers {
                request = request.header(name.as_str(), value.as_str());
            }
            if let Some(api_key) = &self.config.api_key {
                request = request.basic_auth("apiKey", Some(api_key));
            } else if let (Some(username), Some(password)) =
                (&self.config.username, &self.config.password)
            {
                request = request.basic_auth(username, Some(password));
            }

            match request.send() {
                Ok(response) => {
                    let status = response.status().as_u16();
                    if retry
                        && attempt < self.config.retries
                        && is_idempotent(method)
                        && RETRYABLE_STATUS.contains(&status)
                    {
                        let retry_after = parse_retry_after(response.headers());
                        if let Some(delay) = self.retry_delay(attempt, retry_after) {
                            std::thread::sleep(delay);
                            attempt += 1;
                            continue;
                        }
                    }
                    return self.finish(response, method, path);
                }
                Err(error) => {
                    // Writes are retried only when the request certainly never reached the server.
                    let never_sent = error.is_connect();
                    if retry
                        && attempt < self.config.retries
                        && (is_idempotent(method) || never_sent)
                    {
                        if let Some(delay) = self.retry_delay(attempt, None) {
                            std::thread::sleep(delay);
                            attempt += 1;
                            continue;
                        }
                    }
                    let target = format!("{method} {}", redact_path(path));
                    return Err(if error.is_timeout() {
                        Error::Timeout(target)
                    } else {
                        Error::Network(format!("{target}: {}", error.without_url()))
                    });
                }
            }
        }
    }

    fn finish(
        &self,
        response: reqwest::blocking::Response,
        method: &str,
        path: &str,
    ) -> Result<String> {
        let status = response.status();
        let retry_after = parse_retry_after(response.headers());
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let body = response.text().map_err(|error| {
            let target = format!("{method} {}", redact_path(path));
            if error.is_timeout() {
                Error::Timeout(target)
            } else {
                Error::Network(format!(
                    "{target}: cannot read response body: {}",
                    error.without_url()
                ))
            }
        })?;

        let envelope = if content_type.contains("html") || body.trim().is_empty() {
            None
        } else if content_type.contains("xml") {
            parse_xml(&body)
        } else {
            Some(envelope::parse(&body))
        };
        if !status.is_success() {
            let infos = envelope.and_then(|envelope| envelope.ok()).map(|e| e.infos);
            let netlicensing_response = infos.is_some();
            return Err(api_error_from_infos(
                status.as_u16(),
                retry_after,
                infos.unwrap_or_default(),
                method,
                path,
                netlicensing_response,
            ));
        }
        if let Some(envelope) = envelope {
            let envelope = envelope?;
            if envelope.errors().next().is_some() {
                return Err(api_error_from_infos(
                    status.as_u16(),
                    retry_after,
                    envelope.infos,
                    method,
                    path,
                    true,
                ));
            }
        }
        Ok(body)
    }

    fn retry_delay(&self, attempt: u32, retry_after: Option<f64>) -> Option<Duration> {
        if let Some(seconds) = retry_after {
            if seconds > self.config.max_retry_after.as_secs_f64() {
                return None;
            }
            return Some(Duration::from_secs_f64(seconds));
        }
        let base = self.config.retry_backoff.as_secs_f64();
        if base <= 0.0 {
            return Some(Duration::ZERO);
        }
        let exponential = base * 2f64.powi(attempt.min(30) as i32);
        Some(Duration::from_secs_f64(
            exponential.min(self.config.max_retry_after.as_secs_f64().max(base)),
        ))
    }
}

fn is_idempotent(method: &str) -> bool {
    matches!(method, "GET" | "HEAD" | "OPTIONS")
}

fn parse_retry_after(headers: &HeaderMap) -> Option<f64> {
    let value = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    let seconds: f64 = value.parse().ok()?;
    // shortcut: HTTP-date Retry-After values fall back to exponential backoff; the API sends seconds.
    (seconds.is_finite() && seconds >= 0.0).then_some(seconds)
}

/// Mask the credential of `token/<number>` paths in messages.
pub(crate) fn redact_path(path: &str) -> String {
    let mut segments: Vec<&str> = path.split('/').collect();
    if let Some(index) = segments
        .iter()
        .position(|segment| segment.eq_ignore_ascii_case("token"))
    {
        if let Some(number) = segments.get_mut(index + 1) {
            *number = "***";
        }
    }
    segments.join("/")
}

#[cfg(feature = "signature")]
fn parse_xml(body: &str) -> Option<Result<envelope::Envelope>> {
    Some(envelope::parse_xml(body))
}

#[cfg(not(feature = "signature"))]
fn parse_xml(_body: &str) -> Option<Result<envelope::Envelope>> {
    None
}

fn api_error_from_infos(
    status: u16,
    retry_after: Option<f64>,
    infos: Vec<Info>,
    method: &str,
    path: &str,
    netlicensing_response: bool,
) -> Error {
    let errors: Vec<&Info> = infos.iter().filter(|info| info.is_error()).collect();
    let message = if !netlicensing_response {
        format!(
            "{} (the response has no NetLicensing message)",
            reason(status)
        )
    } else {
        let text = errors
            .iter()
            .filter_map(|info| info.value.as_deref())
            .collect::<Vec<_>>()
            .join("; ");
        if !text.is_empty() {
            text
        } else {
            let text = infos
                .iter()
                .filter_map(|info| info.value.as_deref())
                .collect::<Vec<_>>()
                .join("; ");
            if text.is_empty() {
                reason(status)
            } else {
                text
            }
        }
    };

    let error = ApiError {
        status_code: status,
        error_id: errors.first().and_then(|info| info.id.clone()),
        message,
        infos,
        retry_after,
        netlicensing_response,
        method: method.to_string(),
        path: redact_path(path),
    };
    if error.error_id.as_deref() == Some("NotFoundException") {
        Error::NotFound(Box::new(error))
    } else if status == 401 || status == 403 {
        Error::Auth(Box::new(error))
    } else if status == 402 {
        Error::PaymentRequired(Box::new(error))
    } else if status == 429 {
        Error::RateLimited(Box::new(error))
    } else {
        Error::Api(Box::new(error))
    }
}

fn reason(status: u16) -> String {
    StatusCode::from_u16(status)
        .ok()
        .and_then(|status| status.canonical_reason())
        .unwrap_or("NetLicensing API error")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_numbers_are_masked() {
        assert_eq!(redact_path("token/ABC-123"), "token/***");
        assert_eq!(redact_path("token/ABC-123/shop"), "token/***/shop");
        assert_eq!(redact_path("product/P-1"), "product/P-1");
    }

    #[test]
    fn error_classification_uses_error_id_and_status() {
        let not_found = api_error_from_infos(
            400,
            None,
            vec![Info {
                id: Some("NotFoundException".into()),
                kind: Some("ERROR".into()),
                value: Some("Licensee not found".into()),
            }],
            "GET",
            "licensee/C-1",
            true,
        );
        assert!(not_found.is_not_found());
        assert_eq!(not_found.status_code(), Some(400));
        assert_eq!(not_found.error_id(), Some("NotFoundException"));

        let unauthorized = api_error_from_infos(401, None, Vec::new(), "GET", "product", false);
        assert!(matches!(unauthorized, Error::Auth(_)));
        assert!(!unauthorized.api_error().unwrap().netlicensing_response);
    }

    #[test]
    fn retry_after_beyond_cap_is_not_waited() {
        let config = Config {
            max_retry_after: Duration::from_secs(5),
            ..Config::default()
        };
        let client = NetLicensingClient::with_config(config).unwrap();
        assert!(client.inner.retry_delay(0, Some(300.0)).is_none());
        assert_eq!(
            client.inner.retry_delay(0, Some(1.0)),
            Some(Duration::from_secs(1))
        );
    }
}
