//! Operations beyond list, get, create, update and delete: validation, transfer, shop tokens,
//! bundles, discounts, reference data, pricing tables and reports.

use std::sync::Arc;

use serde_json::Value;

use crate::client::Inner;
use crate::envelope::{self, Envelope};
#[allow(unused_imports)] // named by the docs
use crate::error::Error;
use crate::error::Result;
use crate::filter::Filter;
use crate::models::*;
use crate::resource::{quote_segment, Resource};
#[cfg(feature = "signature")]
use crate::signature::{self, PublicKey};

impl Resource<Licensee> {
    /// Validate the licensee's licenses for all product modules of its product.
    ///
    /// With [`crate::Config::public_key`] set, the client asks for the signed XML response, checks
    /// its signature and reads the result from the signed content only; the result then holds the
    /// XML in [`ValidationResult::signed_xml`]. NetLicensing signs only when the API key has a
    /// `privateKey`.
    ///
    /// # Errors
    ///
    /// [`Error::Signature`](crate::Error::Signature) when a public key is set and the response is not signed, or the
    /// signature does not match.
    pub fn validate(
        &self,
        number: &str,
        parameters: &ValidationParameters,
    ) -> Result<ValidationResult> {
        let path = format!("{}/validate", self.item_path(number)?);
        let form = parameters.to_form();
        #[cfg(feature = "signature")]
        if let Some(key) = &self.client.public_key {
            let body = self.client.send(
                "POST",
                &path,
                &[],
                Some(&form),
                Some("application/xml"),
                true,
            )?;
            return verified_validation(body, key);
        }
        let body = self
            .client
            .send("POST", &path, &[], Some(&form), None, true)?;
        ValidationResult::from_envelope(&envelope::parse(&body)?)
    }

    /// Move the licenses of a licensee marked for transfer to this licensee.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for an empty number.
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn transfer(&self, number: &str, source_licensee_number: &str) -> Result<()> {
        let path = format!("{}/transfer", self.item_path(number)?);
        let form = vec![(
            "sourceLicenseeNumber".to_string(),
            source_licensee_number.to_string(),
        )];
        self.client
            .send("POST", &path, &[], Some(&form), None, true)?;
        Ok(())
    }
}

#[cfg(feature = "signature")]
fn verified_validation(xml: String, key: &PublicKey) -> Result<ValidationResult> {
    let signed = signature::verify(&xml, key)?;
    let mut result = ValidationResult::from_envelope(&envelope::parse_xml(&signed)?)?;
    result.signed_xml = Some(xml);
    Ok(result)
}

/// Validate offline: check the signature of a stored validation response and read it.
///
/// `xml` is [`ValidationResult::signed_xml`] of an earlier online validation made with
/// `for_offline_use`. `public_key` is the PEM public key of the API key that signed it.
///
/// A valid signature does not say that the file is still current, or that it belongs to this
/// customer. Check both yourself: after [`ValidationResult::ttl`] validate online again, and
/// compare the number in [`ValidationResult::licensee`] with the customer you expect, or a file
/// copied from another customer passes. The licensee is in the response only with
/// `for_offline_use`.
///
/// # Errors
///
/// [`Error::Validation`](crate::Error::Validation) for a bad key, [`Error::Signature`](crate::Error::Signature) when the file is not signed, was
/// changed, or was signed with another key, and
/// [`Error::InvalidResponse`](crate::Error::InvalidResponse) when the signed document is not a
/// NetLicensing response.
///
/// ```no_run
/// use netlicensing::{Config, NetLicensingClient, ValidationParameters};
///
/// # fn main() -> netlicensing::Result<()> {
/// let public_key = std::fs::read_to_string("public.pem").expect("public key");
/// let client = NetLicensingClient::with_config(Config {
///     api_key: Some("YOUR_API_KEY".into()),
///     public_key: Some(public_key.clone()),
///     ..Config::default()
/// })?;
/// let parameters = ValidationParameters {
///     for_offline_use: Some(true),
///     ..ValidationParameters::new().product_number("P001")
/// };
/// let stored = client.validate("customer-42", &parameters)?.signed_xml.unwrap_or_default();
///
/// // later, without a connection
/// let result = netlicensing::validate_offline(&stored, &public_key)?;
/// let licensee = result.licensee.as_ref().and_then(|l| l.number.as_deref());
/// let ours = licensee == Some("customer-42");
/// println!("licensed: {}, until {:?}", ours && result.is_valid(), result.ttl);
/// # Ok(())
/// # }
/// ```
#[cfg(feature = "signature")]
pub fn validate_offline(xml: &str, public_key: &str) -> Result<ValidationResult> {
    verified_validation(xml.to_string(), &PublicKey::from_pem(public_key)?)
}

impl Resource<Token> {
    /// Create a `SHOP` token for a licensee; give the customer its [`Token::shop_url`].
    ///
    /// # Errors
    ///
    /// As [`Resource::create`].
    pub fn create_shop_token(&self, licensee_number: &str) -> Result<Token> {
        self.create(&Token {
            token_type: Some("SHOP".to_string()),
            licensee_number: Some(licensee_number.to_string()),
            ..Token::default()
        })
    }
}

impl Resource<Bundle> {
    /// Create the licenses of a bundle for a licensee and return them.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for an empty number.
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn obtain(
        &self,
        number: &str,
        licensee_number: &str,
        transaction_number: Option<&str>,
    ) -> Result<Vec<License>> {
        let path = format!("{}/obtain", self.item_path(number)?);
        let mut form = vec![("licenseeNumber".to_string(), licensee_number.to_string())];
        if let Some(transaction_number) = transaction_number {
            form.push((
                "transactionNumber".to_string(),
                transaction_number.to_string(),
            ));
        }
        let body = self
            .client
            .send("POST", &path, &[], Some(&form), None, true)?;
        envelope::parse(&body)?.models("License")
    }
}

impl Resource<Transaction> {
    /// E-mail the order confirmation of a transaction to the licensee. It sends a real e-mail
    /// and is never retried.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for an empty number.
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn send_order_confirmation(&self, number: &str) -> Result<()> {
        let path = format!("{}/sendorderconfirmation", self.item_path(number)?);
        self.client.send("GET", &path, &[], None, None, false)?;
        Ok(())
    }
}

impl Resource<Product> {
    /// Find the `Discount` license template of a promo code. `cart_total` (a decimal string)
    /// checks the template's minimum cart total.
    ///
    /// # Errors
    ///
    /// An API error when the code is unknown, inactive, expired or below the minimum cart total.
    pub fn resolve_discount(
        &self,
        number: &str,
        promo_code: &str,
        cart_total: Option<&str>,
    ) -> Result<LicenseTemplate> {
        let path = format!(
            "{}/discount/{}/resolve",
            self.item_path(number)?,
            quote_segment(promo_code)?
        );
        let form = cart_total.map(|total| vec![("cartTotal".to_string(), total.to_string())]);
        let body = self
            .client
            .send("POST", &path, &[], form.as_ref(), None, true)?;
        envelope::parse(&body)?.model("LicenseTemplate")
    }
}

/// Reference data: licensing models, license types, countries and currencies (`client.utility`).
#[derive(Clone)]
pub struct Utility {
    client: Arc<Inner>,
}

impl Utility {
    pub(crate) fn new(client: Arc<Inner>) -> Self {
        Self { client }
    }

    /// All countries with their VAT rates.
    ///
    /// # Errors
    ///
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn list_countries(&self) -> Result<Vec<Country>> {
        let body = self
            .client
            .send("GET", "utility/countries", &[], None, None, true)?;
        envelope::parse(&body)?.models("Country")
    }

    /// Names of the license types; see [`crate::constants::license_type`].
    ///
    /// # Errors
    ///
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn list_license_types(&self) -> Result<Vec<String>> {
        self.reference_values("utility/licenseTypes", "LicenseType", &["name"])
    }

    /// Names of the licensing models; see [`crate::constants::licensing_model`].
    ///
    /// # Errors
    ///
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn list_licensing_models(&self) -> Result<Vec<String>> {
        self.reference_values(
            "utility/licensingModels",
            "LicensingModelProperties",
            &["name"],
        )
    }

    /// Currency codes.
    ///
    /// # Errors
    ///
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn list_currencies(&self) -> Result<Vec<String>> {
        self.reference_values("utility/currencies", "Currency", &["name"])
    }

    fn reference_values(&self, path: &str, item_type: &str, keys: &[&str]) -> Result<Vec<String>> {
        let body = self.client.send("GET", path, &[], None, None, true)?;
        let envelope = envelope::parse(&body)?;
        Ok(reference_values(&envelope, item_type, keys))
    }
}

/// Operations of specific licensing models (`client.licensing_models`).
#[derive(Clone)]
pub struct LicensingModels {
    client: Arc<Inner>,
}

impl LicensingModels {
    pub(crate) fn new(client: Arc<Inner>) -> Self {
        Self { client }
    }

    /// The HTML pricing table of a `PricingTable` product module.
    ///
    /// # Errors
    ///
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails.
    pub fn render_pricing_table(&self, product_module_number: &str) -> Result<String> {
        let query = vec![(
            "productModuleNumber".to_string(),
            product_module_number.to_string(),
        )];
        self.client.send(
            "GET",
            "licensingmodel/PricingTable/render",
            &query,
            None,
            Some("text/html"),
            true,
        )
    }
}

/// Chart reports of usage and revenue (`client.reporting`).
#[derive(Clone)]
pub struct Reporting {
    client: Arc<Inner>,
}

impl Reporting {
    pub(crate) fn new(client: Arc<Inner>) -> Self {
        Self { client }
    }

    /// A chart report; see [`crate::constants::report`] for the names. Filter keys include the
    /// period (`start`, `end`) and `unit`.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for an empty report name.
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn get(&self, report_name: &str, filter: Option<&Filter>) -> Result<Chart> {
        let path = format!("reporting/{}", quote_segment(report_name)?);
        let query = filter_query(filter);
        let body = self.client.send("GET", &path, &query, None, None, true)?;
        envelope::parse(&body)?.model("Chart")
    }
}

fn filter_query(filter: Option<&Filter>) -> Vec<(String, String)> {
    match filter {
        Some(filter) if !filter.to_query().is_empty() => {
            vec![("filter".to_string(), filter.to_query())]
        }
        _ => Vec::new(),
    }
}

fn reference_values(envelope: &Envelope, item_type: &str, keys: &[&str]) -> Vec<String> {
    envelope
        .items
        .iter()
        .filter(|item| item.kind.as_deref() == Some(item_type))
        .filter_map(|item| {
            keys.iter()
                .find_map(|key| item.properties.get(*key).and_then(value_text))
        })
        .collect()
}

fn value_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}
