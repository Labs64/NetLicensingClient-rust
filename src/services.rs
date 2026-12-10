//! Operations beyond generic CRUD: validation, transfer, shop tokens, bundles, reference data.

use std::sync::Arc;

use serde_json::Value;

use crate::client::Inner;
use crate::envelope::{self, Envelope};
use crate::error::Result;
use crate::filter::Filter;
use crate::models::*;
use crate::resource::{quote_segment, Resource};

impl Resource<Licensee> {
    /// Validate the licensee's licenses.
    ///
    /// Signed (XML-DSig) validation is not implemented yet; the response is read as JSON.
    pub fn validate(
        &self,
        number: &str,
        parameters: &ValidationParameters,
    ) -> Result<ValidationResult> {
        let path = format!("{}/validate", self.item_path(number)?);
        let form = parameters.to_form();
        let body = self
            .client
            .send("POST", &path, &[], Some(&form), None, true)?;
        ValidationResult::from_envelope(&envelope::parse(&body)?)
    }

    /// Move the licenses of a source licensee (marked for transfer) to this licensee.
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

impl Resource<Token> {
    /// Create a SHOP token; its [`Token::shop_url`] is the one-time checkout URL.
    pub fn create_shop_token(&self, licensee_number: &str) -> Result<Token> {
        self.create(&Token {
            token_type: Some("SHOP".to_string()),
            licensee_number: Some(licensee_number.to_string()),
            ..Token::default()
        })
    }
}

impl Resource<Bundle> {
    /// Create the bundle's licenses for a licensee and return them.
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
    /// E-mail the order confirmation. A GET with a side effect, so it is never retried.
    pub fn send_order_confirmation(&self, number: &str) -> Result<()> {
        let path = format!("{}/sendorderconfirmation", self.item_path(number)?);
        self.client.send("GET", &path, &[], None, None, false)?;
        Ok(())
    }
}

impl Resource<Product> {
    /// Resolve a promo code to its discount license template.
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

/// Reference data: licensing models, license types, countries and currencies.
#[derive(Clone)]
pub struct Utility {
    client: Arc<Inner>,
}

impl Utility {
    pub(crate) fn new(client: Arc<Inner>) -> Self {
        Self { client }
    }

    pub fn list_countries(&self, filter: Option<&Filter>) -> Result<Page<Country>> {
        let query = filter_query(filter);
        let body = self
            .client
            .send("GET", "utility/countries", &query, None, None, true)?;
        envelope::parse(&body)?.page("Country")
    }

    pub fn list_license_types(&self) -> Result<Vec<String>> {
        self.reference_values("utility/licenseTypes", "LicenseType", &["name"])
    }

    pub fn list_licensing_models(&self) -> Result<Vec<String>> {
        self.reference_values(
            "utility/licensingModels",
            "LicensingModelProperties",
            &["name"],
        )
    }

    pub fn list_currencies(&self) -> Result<Vec<String>> {
        self.reference_values("utility/currencies", "Currency", &["name"])
    }

    fn reference_values(&self, path: &str, item_type: &str, keys: &[&str]) -> Result<Vec<String>> {
        let body = self.client.send("GET", path, &[], None, None, true)?;
        let envelope = envelope::parse(&body)?;
        Ok(reference_values(&envelope, item_type, keys))
    }
}

/// Extra operations offered by specific licensing models.
#[derive(Clone)]
pub struct LicensingModels {
    client: Arc<Inner>,
}

impl LicensingModels {
    pub(crate) fn new(client: Arc<Inner>) -> Self {
        Self { client }
    }

    /// Render the HTML pricing table of a `PricingTable` product module.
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

/// Chart reports (usage and revenue).
#[derive(Clone)]
pub struct Reporting {
    client: Arc<Inner>,
}

impl Reporting {
    pub(crate) fn new(client: Arc<Inner>) -> Self {
        Self { client }
    }

    /// Fetch a report: `requests-day`, `licenses-revenue-day` or `revenue-license-type`.
    /// Filter keys per the API: `start`, `end`, `unit`.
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
