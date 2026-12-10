//! Entity models, paging and validation results.

use std::collections::BTreeMap;
use std::slice::Iter;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::envelope::Envelope;
use crate::form::Form;

/// A page of resources returned by a list call.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub page_number: Option<i64>,
    pub items_number: Option<i64>,
    pub total_pages: Option<i64>,
    pub total_items: Option<i64>,
    pub has_next: bool,
}

impl<T> Page<T> {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn iter(&self) -> Iter<'_, T> {
        self.items.iter()
    }
}

impl<T> IntoIterator for Page<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}

impl<'a, T> IntoIterator for &'a Page<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

/// Vendor-defined custom properties of an entity.
///
/// All response properties are captured here; on writes only scalar values are sent back, so nested
/// response lists (`discount`, `licenseTransactionJoin`, ...) and JSON objects are never echoed.
/// Use `create_form` / `update_form` to write custom properties of any shape.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct Extra(pub BTreeMap<String, Value>);

impl Serialize for Extra {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(None)?;
        for (key, value) in &self.0 {
            if !value.is_array() && !value.is_object() {
                map.serialize_entry(key, value)?;
            }
        }
        map.end()
    }
}

impl Extra {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<Value>) -> Option<Value> {
        self.0.insert(key.into(), value.into())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Product {
    pub active: Option<bool>,
    pub number: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub licensing_info: Option<String>,
    pub licensee_auto_create: Option<bool>,
    pub licensee_secret_mode: Option<String>,
    pub vat_mode: Option<String>,
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProductModule {
    pub active: Option<bool>,
    pub number: Option<String>,
    pub name: Option<String>,
    pub licensing_model: Option<String>,
    pub product_number: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub max_checkout_validity: Option<i64>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub yellow_threshold: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub red_threshold: Option<String>,
    pub node_secret_mode: Option<String>,
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Licensee {
    pub active: Option<bool>,
    pub number: Option<String>,
    pub name: Option<String>,
    pub product_number: Option<String>,
    pub marked_for_transfer: Option<bool>,
    pub licensee_secret: Option<String>,
    #[serde(
        deserialize_with = "deserialize_opt_string_list",
        serialize_with = "serialize_opt_comma"
    )]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LicenseTemplate {
    pub active: Option<bool>,
    pub number: Option<String>,
    pub name: Option<String>,
    pub license_type: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub price: Option<String>,
    pub currency: Option<String>,
    pub automatic: Option<bool>,
    pub hidden: Option<bool>,
    pub hide_licenses: Option<bool>,
    pub product_module_number: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub time_volume: Option<i64>,
    pub time_volume_period: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub max_sessions: Option<i64>,
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub quantity: Option<i64>,
    pub grace_period: Option<bool>,
    pub promo_code: Option<String>,
    pub discount_type: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub discount_amount: Option<String>,
    pub discount_currency: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub min_cart_total: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct License {
    pub active: Option<bool>,
    pub number: Option<String>,
    pub name: Option<String>,
    #[serde(skip_serializing, deserialize_with = "deserialize_opt_string")]
    pub price: Option<String>,
    #[serde(skip_serializing)]
    pub currency: Option<String>,
    pub hidden: Option<bool>,
    pub licensee_number: Option<String>,
    pub license_template_number: Option<String>,
    #[serde(skip_serializing)]
    pub product_module_number: Option<String>,
    pub start_date: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub time_volume: Option<i64>,
    pub time_volume_period: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub max_sessions: Option<i64>,
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub quantity: Option<i64>,
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub used_quantity: Option<i64>,
    pub parent_feature: Option<String>,
    pub grace_period: Option<bool>,
    pub transaction_number: Option<String>,
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Token {
    pub active: Option<bool>,
    pub number: Option<String>,
    pub expiration_time: Option<String>,
    pub token_type: Option<String>,
    #[serde(skip_serializing)]
    pub vendor_number: Option<String>,
    pub licensee_number: Option<String>,
    pub license_template_number: Option<String>,
    pub action: Option<String>,
    pub api_key_role: Option<String>,
    pub bundle_number: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub bundle_price: Option<String>,
    pub product_number: Option<String>,
    pub predefined_shopping_item: Option<String>,
    #[serde(rename = "successURL")]
    pub success_url: Option<String>,
    #[serde(rename = "successURLTitle")]
    pub success_url_title: Option<String>,
    #[serde(rename = "cancelURL")]
    pub cancel_url: Option<String>,
    #[serde(rename = "cancelURLTitle")]
    pub cancel_url_title: Option<String>,
    #[serde(rename = "shopURL", skip_serializing)]
    pub shop_url: Option<String>,
    pub private_key: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Token")
            .field("active", &self.active)
            .field("number", &self.number)
            .field("expiration_time", &self.expiration_time)
            .field("token_type", &self.token_type)
            .field("vendor_number", &self.vendor_number)
            .field("licensee_number", &self.licensee_number)
            .field("license_template_number", &self.license_template_number)
            .field("action", &self.action)
            .field("api_key_role", &self.api_key_role)
            .field("bundle_number", &self.bundle_number)
            .field("bundle_price", &self.bundle_price)
            .field("product_number", &self.product_number)
            .field("predefined_shopping_item", &self.predefined_shopping_item)
            .field("success_url", &self.success_url)
            .field("success_url_title", &self.success_url_title)
            .field("cancel_url", &self.cancel_url)
            .field("cancel_url_title", &self.cancel_url_title)
            .field("shop_url", &self.shop_url)
            .field("private_key", &self.private_key.as_ref().map(|_| "***"))
            .field("extra", &self.extra)
            .finish()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Transaction {
    pub active: Option<bool>,
    pub number: Option<String>,
    pub status: Option<String>,
    pub source: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub grand_total: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub discount: Option<String>,
    pub currency: Option<String>,
    #[serde(skip_serializing)]
    pub date_created: Option<String>,
    #[serde(skip_serializing)]
    pub date_closed: Option<String>,
    #[serde(skip_serializing)]
    pub payment_method: Option<String>,
    #[serde(rename = "licenseTransactionJoin", skip_serializing)]
    pub license_transaction_joins: Option<Vec<Value>>,
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PaymentMethod {
    pub active: Option<bool>,
    pub number: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Bundle {
    pub active: Option<bool>,
    pub number: Option<String>,
    pub name: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub price: Option<String>,
    pub currency: Option<String>,
    #[serde(skip_serializing)]
    pub product_number: Option<String>,
    #[serde(
        deserialize_with = "deserialize_opt_string_list",
        serialize_with = "serialize_opt_comma"
    )]
    pub license_template_numbers: Option<Vec<String>>,
    #[serde(skip_serializing)]
    pub stale_license_template_numbers: Option<Vec<String>>,
    pub description: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Notification {
    pub active: Option<bool>,
    pub number: Option<String>,
    pub name: Option<String>,
    pub protocol: Option<String>,
    #[serde(
        deserialize_with = "deserialize_opt_string_list",
        serialize_with = "serialize_opt_comma"
    )]
    pub events: Option<Vec<String>>,
    pub payload: Option<String>,
    pub endpoint: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Country {
    pub code: Option<String>,
    pub name: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub vat_percent: Option<String>,
    pub is_eu: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A report chart. `data` is normally a JSON-encoded array of points; [`Chart::points`] decodes it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Chart {
    pub data: Option<Value>,
    #[serde(rename = "Properties")]
    pub properties: Option<Value>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Chart {
    pub fn points(&self) -> Option<Vec<Value>> {
        match self.data.as_ref()? {
            Value::Array(points) => Some(points.clone()),
            Value::String(text) => serde_json::from_str::<Vec<Value>>(text).ok(),
            _ => None,
        }
    }
}

/// One product module's result inside a [`ValidationResult`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProductModuleValidation {
    pub product_module_number: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_bool")]
    pub valid: Option<bool>,
    pub licensing_model: Option<String>,
    pub license_type: Option<String>,
    pub warning_level: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl ProductModuleValidation {
    pub fn is_valid(&self) -> bool {
        self.valid == Some(true)
    }
}

/// Result of a licensee validation call.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValidationResult {
    pub licensee: Option<Licensee>,
    pub validations: Vec<ProductModuleValidation>,
    /// Validity of the result: a timestamp (string) or a number, as returned by the API.
    pub ttl: Option<Value>,
}

impl ValidationResult {
    /// True when every module validation is explicitly valid.
    pub fn is_valid(&self) -> bool {
        !self.validations.is_empty()
            && self
                .validations
                .iter()
                .all(ProductModuleValidation::is_valid)
    }

    pub fn by_product_module(
        &self,
        product_module_number: &str,
    ) -> Option<&ProductModuleValidation> {
        self.validations.iter().find(|validation| {
            validation.product_module_number.as_deref() == Some(product_module_number)
        })
    }

    pub(crate) fn from_envelope(envelope: &Envelope) -> crate::Result<Self> {
        let licensee = envelope.first_item("Licensee").and_then(|item| {
            // Informational only: an unreadable licensee must not cost the caller the validation result.
            serde_json::from_value(Value::Object(item.properties.clone())).ok()
        });
        Ok(Self {
            licensee,
            validations: envelope.models("ProductModuleValidation")?,
            ttl: envelope.ttl.clone(),
        })
    }
}

/// Parameters of a licensee validation call (form fields of `POST /licensee/{number}/validate`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValidationParameters {
    pub product_number: Option<String>,
    pub licensee_name: Option<String>,
    pub licensee_secret: Option<String>,
    pub for_offline_use: Option<bool>,
    pub dry_run: Option<bool>,
    /// Licensee properties, inlined into the form.
    pub licensee_properties: BTreeMap<String, String>,
    /// Module number -> module parameters (floating `sessionId`, node-locked `nodeSecret`, ...).
    pub product_module_parameters: BTreeMap<String, BTreeMap<String, String>>,
}

impl ValidationParameters {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn property(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.licensee_properties.insert(key.into(), value.into());
        self
    }

    pub fn module_parameter(
        mut self,
        product_module_number: impl Into<String>,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        self.product_module_parameters
            .entry(product_module_number.into())
            .or_default()
            .insert(key.into(), value.into());
        self
    }

    pub(crate) fn to_form(&self) -> Form {
        let mut form = Form::new();
        push(&mut form, "productNumber", self.product_number.as_deref());
        push(&mut form, "licenseeName", self.licensee_name.as_deref());
        push(&mut form, "licenseeSecret", self.licensee_secret.as_deref());
        push(
            &mut form,
            "forOfflineUse",
            self.for_offline_use.map(bool_text).as_deref(),
        );
        push(&mut form, "dryRun", self.dry_run.map(bool_text).as_deref());
        for (key, value) in &self.licensee_properties {
            form.push((key.clone(), value.clone()));
        }
        for (index, (module, parameters)) in self.product_module_parameters.iter().enumerate() {
            form.push((format!("productModuleNumber{index}"), module.clone()));
            for (key, value) in parameters {
                form.push((format!("{key}{index}"), value.clone()));
            }
        }
        form
    }
}

fn push(form: &mut Form, key: &str, value: Option<&str>) {
    if let Some(value) = value {
        form.push((key.to_string(), value.to_string()));
    }
}

fn bool_text(value: bool) -> String {
    value.to_string()
}

fn deserialize_opt_i64<'de, D>(deserializer: D) -> std::result::Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match Option::<Value>::deserialize(deserializer)? {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => number.as_i64(),
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.is_empty() || text.eq_ignore_ascii_case("null") {
                None
            } else {
                text.parse().ok()
            }
        }
        _ => None,
    })
}

fn deserialize_opt_string<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match Option::<Value>::deserialize(deserializer)? {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text),
        Some(Value::Number(number)) => Some(number.to_string()),
        Some(Value::Bool(value)) => Some(value.to_string()),
        _ => None,
    })
}

fn deserialize_opt_bool<'de, D>(deserializer: D) -> std::result::Result<Option<bool>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match Option::<Value>::deserialize(deserializer)? {
        None | Some(Value::Null) => None,
        Some(Value::Bool(value)) => Some(value),
        Some(Value::Number(number)) => number.as_i64().map(|value| value != 0),
        Some(Value::String(text)) => match text.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" => Some(true),
            "false" | "no" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    })
}

fn deserialize_opt_string_list<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Vec<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match Option::<Value>::deserialize(deserializer)? {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(
            text.split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect(),
        ),
        Some(Value::Array(items)) => Some(
            items
                .iter()
                .filter_map(|item| match item {
                    Value::String(text) => Some(text.clone()),
                    Value::Number(number) => Some(number.to_string()),
                    Value::Bool(value) => Some(value.to_string()),
                    _ => None,
                })
                .collect(),
        ),
        Some(value) => Some(vec![value.to_string()]),
    })
}

fn serialize_opt_comma<S>(
    value: &Option<Vec<String>>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        Some(values) => serializer.serialize_str(&values.join(",")),
        None => serializer.serialize_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenient_fields_accept_api_strings() {
        let module: ProductModule = serde_json::from_value(serde_json::json!({
            "number": "PM-1",
            "maxCheckoutValidity": "60",
            "yellowThreshold": "10",
            "inUse": true
        }))
        .unwrap();
        assert_eq!(module.max_checkout_validity, Some(60));
        assert_eq!(module.yellow_threshold.as_deref(), Some("10"));
        assert_eq!(module.in_use, Some(true));
    }

    #[test]
    fn comma_lists_round_trip() {
        let licensee: Licensee =
            serde_json::from_value(serde_json::json!({"aliases": "a,b"})).unwrap();
        assert_eq!(licensee.aliases, Some(vec!["a".into(), "b".into()]));
        assert_eq!(
            serde_json::to_value(&licensee).unwrap()["aliases"],
            serde_json::json!("a,b")
        );
    }

    #[test]
    fn read_only_fields_are_not_serialized() {
        let license: License = serde_json::from_value(
            serde_json::json!({"number": "L-1", "price": "10.00", "inUse": true}),
        )
        .unwrap();
        let json = serde_json::to_value(&license).unwrap();
        assert!(json.get("price").is_none());
        assert!(json.get("inUse").is_none());
        assert_eq!(json["number"], "L-1");
    }

    #[test]
    fn validation_parameters_index_modules() {
        let parameters = ValidationParameters {
            product_number: Some("P-1".into()),
            dry_run: Some(true),
            ..ValidationParameters::new()
        }
        .property("licenseeSecret", "s")
        .module_parameter("PM-1", "sessionId", "abc")
        .module_parameter("PM-2", "nodeSecret", "def");
        let form = parameters.to_form();
        assert!(form.contains(&("productNumber".into(), "P-1".into())));
        assert!(form.contains(&("dryRun".into(), "true".into())));
        assert!(form.contains(&("licenseeSecret".into(), "s".into())));
        assert!(form.contains(&("productModuleNumber0".into(), "PM-1".into())));
        assert!(form.contains(&("sessionId0".into(), "abc".into())));
        assert!(form.contains(&("productModuleNumber1".into(), "PM-2".into())));
    }

    #[test]
    fn extra_serializes_scalars_but_not_nested_lists() {
        let product: Product = serde_json::from_value(serde_json::json!({
            "number": "P-1",
            "customTag": "crm",
            "discount": [{"totalPrice": "100.00", "currency": "EUR", "amountPercent": "10"}]
        }))
        .unwrap();
        assert!(product.extra.get("discount").is_some());
        let json = serde_json::to_value(&product).unwrap();
        assert_eq!(json["customTag"], "crm");
        assert!(json.get("discount").is_none());
    }

    #[test]
    fn token_debug_masks_the_private_key() {
        let token = Token {
            private_key: Some("top-secret".into()),
            ..Token::default()
        };
        let debug = format!("{token:?}");
        assert!(!debug.contains("top-secret"));
        assert!(debug.contains("***"));
    }

    #[test]
    fn validation_result_requires_every_module_to_be_valid() {
        let result = ValidationResult {
            validations: vec![
                ProductModuleValidation {
                    valid: Some(true),
                    ..Default::default()
                },
                ProductModuleValidation {
                    valid: Some(false),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert!(!result.is_valid());
        assert!(!ValidationResult::default().is_valid());
    }
}
