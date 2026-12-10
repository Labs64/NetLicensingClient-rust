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
    http: reqwest::blocking::Client,
}

/// Synchronous NetLicensing client.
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
    pub products: Resource<Product>,
    pub product_modules: Resource<ProductModule>,
    pub license_templates: Resource<LicenseTemplate>,
    pub licensees: Resource<Licensee>,
    pub licenses: Resource<License>,
    pub tokens: Resource<Token>,
    pub transactions: Resource<Transaction>,
    pub payment_methods: Resource<PaymentMethod>,
    pub bundles: Resource<Bundle>,
    pub notifications: Resource<Notification>,
    pub utility: Utility,
    pub licensing_models: LicensingModels,
    pub reporting: Reporting,
}

impl NetLicensingClient {
    /// Client with `api_key` and all other settings at their defaults.
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        Self::with_config(Config {
            api_key: Some(api_key.into()),
            ..Config::default()
        })
    }

    /// Client configured from `NETLICENSING_*` environment variables.
    pub fn from_env() -> Result<Self> {
        Self::with_config(Config::from_env()?)
    }

    pub fn with_config(config: Config) -> Result<Self> {
        let config = config.normalized()?;
        let mut builder = reqwest::blocking::Client::builder()
            .timeout(config.timeout)
            .connect_timeout(config.connect_timeout);
        if !config.verify {
            builder = builder.danger_accept_invalid_certs(true);
        }
        let http = builder
            .build()
            .map_err(|error| Error::Validation(format!("cannot build HTTP client: {error}")))?;
        let inner = Arc::new(Inner { config, http });

        Ok(Self {
            products: Resource::new(Arc::clone(&inner), "product", "Product"),
            product_modules: Resource::new(Arc::clone(&inner), "productmodule", "ProductModule"),
            license_templates: Resource::new(
                Arc::clone(&inner),
                "licensetemplate",
                "LicenseTemplate",
            ),
            licensees: Resource::new(Arc::clone(&inner), "licensee", "Licensee"),
            licenses: Resource::new(Arc::clone(&inner), "license", "License"),
            tokens: Resource::new(Arc::clone(&inner), "token", "Token"),
            transactions: Resource::new(Arc::clone(&inner), "transaction", "Transaction"),
            payment_methods: Resource::new(Arc::clone(&inner), "paymentmethod", "PaymentMethod"),
            bundles: Resource::new(Arc::clone(&inner), "bundle", "Bundle"),
            notifications: Resource::new(Arc::clone(&inner), "notification", "Notification"),
            utility: Utility::new(Arc::clone(&inner)),
            licensing_models: LicensingModels::new(Arc::clone(&inner)),
            reporting: Reporting::new(Arc::clone(&inner)),
            inner,
        })
    }

    pub fn config(&self) -> &Config {
        &self.inner.config
    }

    /// Shortcut for `client.licensees.validate(...)`.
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
                        Error::Network(target)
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
        let is_html = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.to_ascii_lowercase().contains("html"));
        let body = response
            .text()
            .map_err(|error| Error::Network(format!("cannot read response body: {error}")))?;

        if !status.is_success() {
            return Err(api_error(status.as_u16(), retry_after, &body, method, path));
        }
        if body.trim().is_empty() || is_html {
            return Ok(body);
        }
        let envelope = envelope::parse(&body)?;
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

fn api_error(status: u16, retry_after: Option<f64>, body: &str, method: &str, path: &str) -> Error {
    match envelope::parse(body) {
        Ok(envelope) => {
            api_error_from_infos(status, retry_after, envelope.infos, method, path, true)
        }
        Err(_) => api_error_from_infos(status, retry_after, Vec::new(), method, path, false),
    }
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
        "non-NetLicensing response (gateway/proxy?)".to_string()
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
