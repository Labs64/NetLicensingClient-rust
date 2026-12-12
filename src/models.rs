//! Entity models, paging and validation results.
//!
//! Field names follow the OpenAPI spec (`camelCase` on the wire). Every field is optional: a
//! create or update sends only the fields that are set, so an update never resets a field you did
//! not touch. Fields marked *read-only* come from NetLicensing and are never sent.

use std::collections::BTreeMap;
use std::slice::Iter;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::envelope::Envelope;
use crate::form::Form;

/// A page of entities returned by a list call. NetLicensing returns at most 100 items per page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page<T> {
    /// The entities on this page.
    pub items: Vec<T>,
    /// 0-based index of this page.
    pub page_number: Option<i64>,
    /// Number of items on this page.
    pub items_number: Option<i64>,
    /// Number of pages.
    pub total_pages: Option<i64>,
    /// Number of items on all pages.
    pub total_items: Option<i64>,
    /// True when there is a page after this one.
    pub has_next: bool,
}

impl<T> Page<T> {
    /// True when the page has no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Number of items on the page.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Iterate over the items.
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

/// Custom properties of an entity: every property the model has no field for.
///
/// On writes only text, number and boolean values are sent; nested lists and JSON objects from a
/// response are not sent back. Each unknown property you send is stored as a custom property, so a
/// misspelled field name is stored too.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct Extra(pub BTreeMap<String, Value>);

impl Serialize for Extra {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.serialize_without(&[], serializer)
    }
}

impl Extra {
    fn serialize_without<S: Serializer>(
        &self,
        skipped: &[&str],
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(None)?;
        for (key, value) in &self.0 {
            if !value.is_array() && !value.is_object() && !skipped.contains(&key.as_str()) {
                map.serialize_entry(key, value)?;
            }
        }
        map.end()
    }
}

// properties NetLicensing sets that have no field of their own
fn serialize_license_extra<S: Serializer>(
    extra: &Extra,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    extra.serialize_without(&["inUse"], serializer)
}

fn serialize_token_extra<S: Serializer>(
    extra: &Extra,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    extra.serialize_without(&["oAuth"], serializer)
}

impl Extra {
    /// The value of a custom property.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    /// The value of a custom property as text (numbers and booleans are converted).
    pub fn get_str(&self, key: &str) -> Option<String> {
        match self.0.get(key)? {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            Value::Bool(value) => Some(value.to_string()),
            _ => None,
        }
    }

    /// Set a custom property; returns the previous value.
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<Value>) -> Option<Value> {
        self.0.insert(key.into(), value.into())
    }

    /// True when there are no custom properties.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A product: what you sell. Endpoint `product`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Product {
    /// Unique number; NetLicensing generates one when you leave it empty on create.
    pub number: Option<String>,
    /// Inactive products cannot be licensed.
    pub active: Option<bool>,
    /// Name shown to end customers. Required on create.
    pub name: Option<String>,
    /// Product version.
    pub version: Option<String>,
    /// Description.
    pub description: Option<String>,
    /// Licensing information, for example the EULA.
    pub licensing_info: Option<String>,
    /// Create unknown licensees on their first validation.
    pub licensee_auto_create: Option<bool>,
    /// `PREDEFINED` or `CLIENT`.
    pub licensee_secret_mode: Option<String>,
    /// `GROSS` or `NET`.
    pub vat_mode: Option<String>,
    /// Volume discounts. `None` on update keeps them, an empty list removes them all, and a list
    /// replaces them.
    #[serde(
        rename = "discount",
        deserialize_with = "deserialize_discounts",
        serialize_with = "serialize_discounts",
        skip_serializing_if = "Option::is_none"
    )]
    pub discounts: Option<Vec<ProductDiscount>>,
    /// Read-only: true when the product has licensees.
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    /// Custom properties.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A volume discount of a product: from `total_price` in `currency`, the price drops by `amount`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductDiscount {
    /// Cart total from which the discount applies, for example `100.00`.
    pub total_price: String,
    /// Currency of `total_price` and of a fixed amount, for example `EUR`.
    pub currency: String,
    /// The discount.
    pub amount: DiscountAmount,
}

/// Size of a [`ProductDiscount`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscountAmount {
    /// A fixed amount in the discount's currency, for example `5.00`.
    Fix(String),
    /// A percentage, for example `10`.
    Percent(String),
}

impl ProductDiscount {
    /// The form value NetLicensing expects: `totalPrice;currency;amount`, with `%` for a percentage.
    fn to_form_value(&self) -> String {
        match &self.amount {
            DiscountAmount::Fix(amount) => {
                format!("{};{};{amount}", self.total_price, self.currency)
            }
            DiscountAmount::Percent(amount) => {
                format!("{};{};{amount}%", self.total_price, self.currency)
            }
        }
    }
}

/// A product module: one licensed part of a product, with its licensing model. Endpoint
/// `productmodule`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProductModule {
    /// Unique number; generated when empty on create.
    pub number: Option<String>,
    /// Inactive modules are not validated.
    pub active: Option<bool>,
    /// Name shown to end customers. Required on create.
    pub name: Option<String>,
    /// Licensing model; see [`crate::constants::licensing_model`]. Required on create.
    pub licensing_model: Option<String>,
    /// Product the module belongs to. Required on create.
    pub product_number: Option<String>,
    /// `Floating`: longest time a session stays checked out, in seconds.
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub max_checkout_validity: Option<i64>,
    /// Warning level threshold for yellow.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub yellow_threshold: Option<String>,
    /// `Rental`: warning level threshold for red, in days.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub red_threshold: Option<String>,
    /// `NodeLocked`: `PREDEFINED` or `CLIENT`.
    pub node_secret_mode: Option<String>,
    /// Read-only: true when the module has licenses.
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    /// Custom properties.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A licensee: your customer, or one installation, as you identify it. Endpoint `licensee`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Licensee {
    /// Unique number, usually your own customer ID; generated when empty on create.
    pub number: Option<String>,
    /// Inactive licensees fail validation.
    pub active: Option<bool>,
    /// Name.
    pub name: Option<String>,
    /// Product the licensee belongs to. Required on create.
    pub product_number: Option<String>,
    /// Marks the licensee as the source of a license transfer.
    pub marked_for_transfer: Option<bool>,
    /// Alternative identifiers, stored as the text you send. NetLicensing keeps them only from
    /// the create call: an update removes them.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub aliases: Option<String>,
    /// Read-only: true when the licensee has licenses.
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    /// Custom properties.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A license template: what a license looks like when sold or assigned. Endpoint
/// `licensetemplate`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LicenseTemplate {
    /// Unique number; generated when empty on create.
    pub number: Option<String>,
    /// Inactive templates are not offered.
    pub active: Option<bool>,
    /// Name. Required on create.
    pub name: Option<String>,
    /// See [`crate::constants::license_type`]. Required on create.
    pub license_type: Option<String>,
    /// Price as a decimal string, for example `9.90`.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub price: Option<String>,
    /// `EUR` or `USD`; required when the price is above 0.
    pub currency: Option<String>,
    /// Every new licensee gets a license from this template.
    pub automatic: Option<bool>,
    /// Not offered in the NetLicensing Shop.
    pub hidden: Option<bool>,
    /// Licenses from this template are not shown to the end customer.
    pub hide_licenses: Option<bool>,
    /// Product module the template belongs to. Required on create.
    pub product_module_number: Option<String>,
    /// Read-only: name of the product module.
    #[serde(skip_serializing)]
    pub product_module_name: Option<String>,
    /// `TIMEVOLUME`: length, in units of `time_volume_period`.
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub time_volume: Option<i64>,
    /// See [`crate::constants::time_volume_period`].
    pub time_volume_period: Option<String>,
    /// `FLOATING`: concurrent sessions.
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub max_sessions: Option<i64>,
    /// `QUANTITY`: uses, quota or nodes.
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub quantity: Option<i64>,
    /// `Rental`, `Subscription`: the grace period template.
    pub grace_period: Option<bool>,
    /// `Discount`: the promo code.
    pub promo_code: Option<String>,
    /// `Discount`: `PERCENT` or `FIX`.
    pub discount_type: Option<String>,
    /// `Discount`: percentage or decimal amount.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub discount_amount: Option<String>,
    /// `Discount`: currency of a fixed amount.
    pub discount_currency: Option<String>,
    /// `Discount`: smallest cart total the promo code applies to.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub min_cart_total: Option<String>,
    /// `Discount`: start of validity (ISO 8601).
    pub start_date: Option<String>,
    /// `Discount`: end of validity (ISO 8601).
    pub end_date: Option<String>,
    /// Read-only: true when licenses use the template.
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    /// Custom properties.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A license of a licensee, created from a license template. Endpoint `license`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct License {
    /// Unique number; generated when empty on create.
    pub number: Option<String>,
    /// Inactive licenses do not count in validation.
    pub active: Option<bool>,
    /// Name; taken from the template when empty.
    pub name: Option<String>,
    /// Read-only: price from the template.
    #[serde(skip_serializing, deserialize_with = "deserialize_opt_string")]
    pub price: Option<String>,
    /// Read-only: currency from the template.
    #[serde(skip_serializing)]
    pub currency: Option<String>,
    /// Not shown to the end customer.
    pub hidden: Option<bool>,
    /// Licensee that holds the license. Required on create.
    pub licensee_number: Option<String>,
    /// Template the license is created from. Required on create.
    pub license_template_number: Option<String>,
    /// Read-only: product module of the template.
    #[serde(skip_serializing)]
    pub product_module_number: Option<String>,
    /// Links the license to an existing transaction.
    pub transaction_number: Option<String>,
    /// `TIMEVOLUME`: start (ISO 8601).
    pub start_date: Option<String>,
    /// `TIMEVOLUME`: length.
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub time_volume: Option<i64>,
    /// See [`crate::constants::time_volume_period`].
    pub time_volume_period: Option<String>,
    /// `FLOATING`: concurrent sessions.
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub max_sessions: Option<i64>,
    /// `QUANTITY`: uses, quota or nodes.
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub quantity: Option<i64>,
    /// `PayPerUse`: uses so far.
    #[serde(deserialize_with = "deserialize_opt_i64")]
    pub used_quantity: Option<i64>,
    /// `Rental`: number of the feature license this time volume extends.
    pub parent_feature: Option<String>,
    /// `Rental`, `Subscription`: a grace period license.
    pub grace_period: Option<bool>,
    /// Custom properties.
    #[serde(flatten, serialize_with = "serialize_license_extra")]
    pub extra: Extra,
}

/// A token: an API key, a NetLicensing Shop link or an action link. Endpoint `token`.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Token {
    /// The token itself; for an API key this is the key. It is masked in `Debug` output, as are
    /// the links that contain it.
    pub number: Option<String>,
    /// Inactive tokens are refused.
    pub active: Option<bool>,
    /// Expiry (ISO 8601); the token type's default lifetime when empty.
    pub expiration_time: Option<String>,
    /// See [`crate::constants::token_type`]; `DEFAULT` when empty.
    pub token_type: Option<String>,
    /// `APIKEY`: see [`crate::constants::api_key_role`].
    pub api_key_role: Option<String>,
    /// `APIKEY`: PEM private key that signs validation responses made with this key. Keep it
    /// secret: it is masked in `Debug` output.
    pub private_key: Option<String>,
    /// `SHOP`, `ACTION`: the licensee.
    pub licensee_number: Option<String>,
    /// `SHOP`: the product, when it cannot be taken from the licensee.
    pub product_number: Option<String>,
    /// `SHOP`: return page after checkout.
    #[serde(rename = "successURL")]
    pub success_url: Option<String>,
    /// `SHOP`: title of the return link after checkout.
    #[serde(rename = "successURLTitle")]
    pub success_url_title: Option<String>,
    /// `SHOP`: return page when checkout is cancelled.
    #[serde(rename = "cancelURL")]
    pub cancel_url: Option<String>,
    /// `SHOP`: title of the return link when checkout is cancelled.
    #[serde(rename = "cancelURLTitle")]
    pub cancel_url_title: Option<String>,
    /// `SHOP`: sell this bundle.
    pub bundle_number: Option<String>,
    /// `SHOP`: bundle price, for example `9.90`.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub bundle_price: Option<String>,
    /// `SHOP`: name of the shopping item shown to the customer.
    pub predefined_shopping_item: Option<String>,
    /// `ACTION`: see [`crate::constants::token_action`].
    pub action: Option<String>,
    /// Read-only, `SHOP`: the checkout link to give the customer.
    #[serde(rename = "shopURL", skip_serializing)]
    pub shop_url: Option<String>,
    /// Read-only, `ACTION` with `licenseeLogin`: the customer portal link.
    #[serde(rename = "customerPortalURL", skip_serializing)]
    pub customer_portal_url: Option<String>,
    /// Read-only: your vendor number.
    #[serde(skip_serializing)]
    pub vendor_number: Option<String>,
    /// Custom properties.
    #[serde(flatten, serialize_with = "serialize_token_extra")]
    pub extra: Extra,
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Token")
            .field("number", &self.number.as_ref().map(|_| "***"))
            .field("active", &self.active)
            .field("expiration_time", &self.expiration_time)
            .field("token_type", &self.token_type)
            .field("api_key_role", &self.api_key_role)
            .field("private_key", &self.private_key.as_ref().map(|_| "***"))
            .field("licensee_number", &self.licensee_number)
            .field("product_number", &self.product_number)
            .field("success_url", &self.success_url)
            .field("success_url_title", &self.success_url_title)
            .field("cancel_url", &self.cancel_url)
            .field("cancel_url_title", &self.cancel_url_title)
            .field("bundle_number", &self.bundle_number)
            .field("bundle_price", &self.bundle_price)
            .field("predefined_shopping_item", &self.predefined_shopping_item)
            .field("action", &self.action)
            .field("shop_url", &self.shop_url.as_ref().map(|_| "***"))
            .field(
                "customer_portal_url",
                &self.customer_portal_url.as_ref().map(|_| "***"),
            )
            .field("vendor_number", &self.vendor_number)
            .field("extra", &self.extra)
            .finish()
    }
}

/// A transaction: a purchase or an automatic change of licenses. Endpoint `transaction`.
/// Transactions cannot be deleted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Transaction {
    /// Unique number; generated when empty on create.
    pub number: Option<String>,
    /// Active flag.
    pub active: Option<bool>,
    /// See [`crate::constants::transaction_status`].
    pub status: Option<String>,
    /// See [`crate::constants::transaction_source`]; use `SHOP` for transactions you create.
    pub source: Option<String>,
    /// Grand total as a decimal string.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub grand_total: Option<String>,
    /// Discount as a decimal string.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub discount: Option<String>,
    /// `EUR` or `USD`.
    pub currency: Option<String>,
    /// Read-only: creation time (ISO 8601).
    #[serde(rename = "datecreated", skip_serializing)]
    pub date_created: Option<String>,
    /// Read-only: closing time (ISO 8601).
    #[serde(rename = "dateclosed", skip_serializing)]
    pub date_closed: Option<String>,
    /// Read-only: the licenses the transaction covers.
    #[serde(
        rename = "licenseTransactionJoin",
        skip_serializing,
        deserialize_with = "deserialize_license_transaction_joins"
    )]
    pub license_transaction_joins: Option<Vec<LicenseTransactionJoin>>,
    /// Read-only: true when licenses refer to the transaction.
    #[serde(skip_serializing)]
    pub in_use: Option<bool>,
    /// Custom properties.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A license covered by a [`Transaction`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LicenseTransactionJoin {
    /// The license.
    pub license_number: Option<String>,
    /// The transaction.
    pub transaction_number: Option<String>,
}

/// A payment method of the NetLicensing Shop. Endpoint `paymentmethod`; it can only be read and
/// switched on or off.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PaymentMethod {
    /// Name of the method, for example `PAYPAL`.
    pub number: Option<String>,
    /// Offered in the shop.
    pub active: Option<bool>,
    /// Custom properties.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A bundle: several license templates sold together. Endpoint `bundle`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Bundle {
    /// Unique number; generated when empty on create.
    pub number: Option<String>,
    /// Active flag.
    pub active: Option<bool>,
    /// Name shown to the end customer. Required on create.
    pub name: Option<String>,
    /// Price as a decimal string.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub price: Option<String>,
    /// `EUR` or `USD`; required when the price is above 0.
    pub currency: Option<String>,
    /// Description.
    pub description: Option<String>,
    /// The license templates of the bundle.
    #[serde(
        deserialize_with = "deserialize_opt_string_list",
        serialize_with = "serialize_opt_comma"
    )]
    pub license_template_numbers: Option<Vec<String>>,
    /// Read-only: product of the license templates.
    #[serde(skip_serializing)]
    pub product_number: Option<String>,
    /// Read-only: license templates of the bundle that no longer exist or are inactive.
    #[serde(skip_serializing, deserialize_with = "deserialize_opt_string_list")]
    pub stale_license_template_numbers: Option<Vec<String>>,
    /// Custom properties.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A notification: a webhook NetLicensing calls on events. Endpoint `notification`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Notification {
    /// Unique number; generated when empty on create.
    pub number: Option<String>,
    /// Active flag.
    pub active: Option<bool>,
    /// Name. Required on create.
    pub name: Option<String>,
    /// See [`crate::constants::notification_protocol`]. Required on create.
    pub protocol: Option<String>,
    /// See [`crate::constants::notification_event`]. Required on create.
    #[serde(
        deserialize_with = "deserialize_opt_string_list",
        serialize_with = "serialize_opt_comma"
    )]
    pub events: Option<Vec<String>>,
    /// Custom payload sent with the webhook.
    pub payload: Option<String>,
    /// Webhook URL. Required on create.
    pub endpoint: Option<String>,
    /// Custom properties.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A country with its VAT rate, from [`crate::Utility::list_countries`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Country {
    /// ISO 3166-1 alpha-2 code.
    pub code: Option<String>,
    /// English name.
    pub name: Option<String>,
    /// VAT rate in percent.
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub vat_percent: Option<String>,
    /// Member of the EU.
    pub is_eu: Option<bool>,
    /// Other properties.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A report from [`crate::Reporting::get`]: its settings and one or more data series.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chart {
    /// Settings of the report, such as `unit`, `start` and `end` (epoch milliseconds).
    pub properties: BTreeMap<String, String>,
    /// The data series, for example `RequestsPerDay` and `ValidationsPerDay`.
    pub series: Vec<ChartSeries>,
}

/// One data series of a [`Chart`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChartSeries {
    /// Name of the series.
    pub name: String,
    /// The points, each an array such as `[timestamp, value]` or `[label, value]`.
    pub data: Vec<Value>,
}

impl Chart {
    /// The series with this name.
    pub fn series(&self, name: &str) -> Option<&ChartSeries> {
        self.series.iter().find(|series| series.name == name)
    }
}

impl<'de> Deserialize<'de> for Chart {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let lists = BTreeMap::<String, Value>::deserialize(deserializer)?;
        let mut chart = Chart::default();
        for (name, value) in lists {
            let objects = objects(Some(value));
            if name == "Properties" {
                for object in objects {
                    for (key, value) in object {
                        if let Some(text) = scalar_text(&value) {
                            chart.properties.insert(key, text);
                        }
                    }
                }
                continue;
            }
            for object in objects {
                let data = match object.get("data") {
                    Some(Value::Array(points)) => points.clone(),
                    Some(Value::String(text)) => serde_json::from_str(text).unwrap_or_default(),
                    _ => continue,
                };
                chart.series.push(ChartSeries {
                    name: name.clone(),
                    data,
                });
            }
        }
        Ok(chart)
    }
}

/// The result for one product module inside a [`ValidationResult`].
///
/// Which other properties appear depends on the licensing model (for example `expires` for
/// `Subscription`, nested lists for `Floating` sessions); they are in `extra`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProductModuleValidation {
    /// The product module.
    pub product_module_number: Option<String>,
    /// Name of the product module.
    pub product_module_name: Option<String>,
    /// True when the licensee may use the module.
    #[serde(deserialize_with = "deserialize_opt_bool")]
    pub valid: Option<bool>,
    /// Licensing model of the module.
    pub licensing_model: Option<String>,
    /// License type, where the model has one.
    pub license_type: Option<String>,
    /// `GREEN`, `YELLOW` or `RED`.
    pub warning_level: Option<String>,
    /// Other properties of the result.
    #[serde(flatten)]
    pub extra: Extra,
}

impl ProductModuleValidation {
    /// True when the module is valid for the licensee.
    pub fn is_valid(&self) -> bool {
        self.valid == Some(true)
    }
}

/// Result of a licensee validation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValidationResult {
    /// The licensee, when the response contains it (for example with `for_offline_use`).
    pub licensee: Option<Licensee>,
    /// One result per product module.
    pub validations: Vec<ProductModuleValidation>,
    /// Time until which the result may be used (ISO 8601, UTC). Validate again after it,
    /// and check it yourself when you validate offline.
    pub ttl: Option<String>,
    /// The signed XML response, when the signature was checked. Store it and pass it to
    /// [`crate::validate_offline`] to validate without a connection.
    pub signed_xml: Option<String>,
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

    /// The result of one product module.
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
            signed_xml: None,
        })
    }
}

/// Parameters of a licensee validation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValidationParameters {
    /// Product of the licensee; required when the licensee is created on this call.
    pub product_number: Option<String>,
    /// Name of a licensee created on this call.
    pub licensee_name: Option<String>,
    /// Deprecated by NetLicensing; stored as a licensee property.
    pub licensee_secret: Option<String>,
    /// Prepare the response for offline validation (it then contains the licensee).
    pub for_offline_use: Option<bool>,
    /// Validate without saving anything.
    pub dry_run: Option<bool>,
    /// Licensee properties, sent as extra form fields.
    pub licensee_properties: BTreeMap<String, String>,
    /// Product module number to the module's parameters, such as `sessionId` and `action` for
    /// `Floating` or `nodeSecret` for `NodeLocked`.
    pub product_module_parameters: BTreeMap<String, BTreeMap<String, String>>,
}

impl ValidationParameters {
    /// Empty parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the product number.
    pub fn product_number(mut self, product_number: impl Into<String>) -> Self {
        self.product_number = Some(product_number.into());
        self
    }

    /// Add a licensee property.
    pub fn property(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.licensee_properties.insert(key.into(), value.into());
        self
    }

    /// Add a parameter for one product module.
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

fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

/// Nested `list` elements arrive as an array of objects (one object for a single element).
fn objects(value: Option<Value>) -> Vec<serde_json::Map<String, Value>> {
    match value {
        Some(Value::Array(items)) => items
            .into_iter()
            .filter_map(|item| match item {
                Value::Object(object) => Some(object),
                _ => None,
            })
            .collect(),
        Some(Value::Object(object)) => vec![object],
        _ => Vec::new(),
    }
}

fn deserialize_discounts<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Vec<ProductDiscount>>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    if value.is_none() || value == Some(Value::Null) {
        return Ok(None);
    }
    Ok(Some(
        objects(value)
            .into_iter()
            .filter_map(|object| {
                let text = |key: &str| object.get(key).and_then(scalar_text);
                let amount = match (text("amountPercent"), text("amountFix")) {
                    (Some(percent), _) => DiscountAmount::Percent(percent),
                    (None, Some(fix)) => DiscountAmount::Fix(fix),
                    (None, None) => return None,
                };
                Some(ProductDiscount {
                    total_price: text("totalPrice")?,
                    currency: text("currency")?,
                    amount,
                })
            })
            .collect(),
    ))
}

fn serialize_discounts<S>(
    value: &Option<Vec<ProductDiscount>>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        Some(discounts) => {
            serializer.collect_seq(discounts.iter().map(ProductDiscount::to_form_value))
        }
        None => serializer.serialize_none(),
    }
}

fn deserialize_license_transaction_joins<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Vec<LicenseTransactionJoin>>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    if value.is_none() || value == Some(Value::Null) {
        return Ok(None);
    }
    Ok(Some(
        objects(value)
            .into_iter()
            .map(|object| LicenseTransactionJoin {
                license_number: object.get("licenseNumber").and_then(scalar_text),
                transaction_number: object.get("transactionNumber").and_then(scalar_text),
            })
            .collect(),
    ))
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
        let notification: Notification = serde_json::from_value(
            serde_json::json!({"events": "LICENSE_CREATED,LICENSEE_CREATED"}),
        )
        .unwrap();
        assert_eq!(
            notification.events,
            Some(vec!["LICENSE_CREATED".into(), "LICENSEE_CREATED".into()])
        );
        assert_eq!(
            serde_json::to_value(&notification).unwrap()["events"],
            serde_json::json!("LICENSE_CREATED,LICENSEE_CREATED")
        );
        let bundle: Bundle = serde_json::from_value(
            serde_json::json!({"licenseTemplateNumbers": "T1,T2", "staleLicenseTemplateNumbers": "T2"}),
        )
        .unwrap();
        assert_eq!(
            bundle.stale_license_template_numbers,
            Some(vec!["T2".into()])
        );
        assert!(serde_json::to_value(&bundle)
            .unwrap()
            .get("staleLicenseTemplateNumbers")
            .is_none());
    }

    #[test]
    fn product_discounts_read_lists_and_write_form_values() {
        let product: Product = serde_json::from_value(serde_json::json!({
            "number": "P-1",
            "discount": [
                {"totalPrice": "100.00", "currency": "EUR", "amountPercent": "10"},
                {"totalPrice": "50.00", "currency": "EUR", "amountFix": "5.00"}
            ]
        }))
        .unwrap();
        let discounts = product.discounts.clone().unwrap();
        assert_eq!(discounts[0].amount, DiscountAmount::Percent("10".into()));
        assert_eq!(discounts[1].amount, DiscountAmount::Fix("5.00".into()));
        assert!(product.extra.get("discount").is_none());
        assert_eq!(
            crate::form::serialize(&product).unwrap(),
            vec![
                ("discount".to_string(), "100.00;EUR;10%".to_string()),
                ("discount".to_string(), "50.00;EUR;5.00".to_string()),
                ("number".to_string(), "P-1".to_string()),
            ]
        );
    }

    #[test]
    fn empty_discount_list_clears_and_none_keeps() {
        let clear = Product {
            discounts: Some(Vec::new()),
            ..Product::default()
        };
        assert_eq!(
            crate::form::serialize(&clear).unwrap(),
            vec![("discount".to_string(), String::new())]
        );
        assert!(crate::form::serialize(&Product::default())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn transaction_reads_lowercase_dates_and_license_joins() {
        let transaction: Transaction = serde_json::from_value(serde_json::json!({
            "number": "T-1",
            "datecreated": "2026-12-10T12:40:09.817Z",
            "dateclosed": "2026-12-10T12:40:10.000Z",
            "licenseTransactionJoin": [{"licenseNumber": "L-1", "transactionNumber": "T-1"}]
        }))
        .unwrap();
        assert_eq!(
            transaction.date_created.as_deref(),
            Some("2026-12-10T12:40:09.817Z")
        );
        assert_eq!(
            transaction.date_closed.as_deref(),
            Some("2026-12-10T12:40:10.000Z")
        );
        assert_eq!(
            transaction.license_transaction_joins.unwrap()[0]
                .license_number
                .as_deref(),
            Some("L-1")
        );
        assert!(transaction.extra.is_empty());
    }

    #[test]
    fn read_only_fields_are_not_serialized() {
        let license: License = serde_json::from_value(
            serde_json::json!({"number": "L-1", "price": "10.00", "productModuleNumber": "M-1"}),
        )
        .unwrap();
        let json = serde_json::to_value(&license).unwrap();
        assert!(json.get("price").is_none());
        assert!(json.get("productModuleNumber").is_none());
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
            "customList": [{"key": "value"}],
            "customObject": {"key": "value"}
        }))
        .unwrap();
        assert!(product.extra.get("customList").is_some());
        let json = serde_json::to_value(&product).unwrap();
        assert_eq!(json["customTag"], "crm");
        assert!(json.get("customList").is_none());
        assert!(json.get("customObject").is_none());
    }

    #[test]
    fn lenient_fields_accept_every_shape_the_api_sends() {
        let template: LicenseTemplate = serde_json::from_value(serde_json::json!({
            "price": 9.9, "quantity": 5, "timeVolume": "null", "maxSessions": " ", "hidden": true,
            "discountAmount": true, "minCartTotal": {"x": 1}
        }))
        .unwrap();
        assert_eq!(template.price.as_deref(), Some("9.9"));
        assert_eq!(template.quantity, Some(5));
        assert_eq!(template.time_volume, None);
        assert_eq!(template.max_sessions, None);
        assert_eq!(template.discount_amount.as_deref(), Some("true"));
        assert_eq!(template.min_cart_total, None);

        for (value, expected) in [
            (serde_json::json!("yes"), Some(true)),
            (serde_json::json!("0"), Some(false)),
            (serde_json::json!(1), Some(true)),
            (serde_json::json!("maybe"), None),
            (serde_json::json!(null), None),
        ] {
            let validation: ProductModuleValidation =
                serde_json::from_value(serde_json::json!({ "valid": value })).unwrap();
            assert_eq!(validation.valid, expected);
        }

        let bundle: Bundle = serde_json::from_value(
            serde_json::json!({"licenseTemplateNumbers": ["T1", 2, true, null], "staleLicenseTemplateNumbers": 7}),
        )
        .unwrap();
        assert_eq!(
            bundle.license_template_numbers,
            Some(vec!["T1".into(), "2".into(), "true".into()])
        );
        assert_eq!(
            bundle.stale_license_template_numbers,
            Some(vec!["7".into()])
        );
    }

    #[test]
    fn single_nested_lists_and_incomplete_discounts_are_read() {
        let product: Product = serde_json::from_value(serde_json::json!({
            "discount": {"totalPrice": "10.00", "currency": "EUR", "amountFix": "1.00"}
        }))
        .unwrap();
        assert_eq!(product.discounts.unwrap().len(), 1);
        let product: Product = serde_json::from_value(serde_json::json!({
            "discount": [{"totalPrice": "10.00", "currency": "EUR"}, "x"]
        }))
        .unwrap();
        assert_eq!(product.discounts, Some(Vec::new()));
        let product: Product =
            serde_json::from_value(serde_json::json!({"discount": null})).unwrap();
        assert_eq!(product.discounts, None);
        let transaction: Transaction =
            serde_json::from_value(serde_json::json!({"licenseTransactionJoin": null})).unwrap();
        assert_eq!(transaction.license_transaction_joins, None);
    }

    #[test]
    fn pages_iterate_and_extra_reads_text() {
        let page = Page {
            items: vec![1, 2],
            ..Page::default()
        };
        assert_eq!(page.len(), 2);
        assert!(!page.is_empty());
        assert_eq!(page.iter().sum::<i32>(), 3);
        assert_eq!((&page).into_iter().count(), 2);
        assert_eq!(page.into_iter().collect::<Vec<_>>(), vec![1, 2]);

        let mut extra = Extra::default();
        assert!(extra.is_empty());
        extra.insert("n", 5);
        extra.insert("b", true);
        extra.insert("o", serde_json::json!({}));
        assert_eq!(extra.get_str("n").as_deref(), Some("5"));
        assert_eq!(extra.get_str("b").as_deref(), Some("true"));
        assert_eq!(extra.get_str("o"), None);
    }

    #[test]
    fn charts_read_properties_and_series() {
        let chart: Chart = serde_json::from_value(serde_json::json!({
            "Properties": [{"unit": "day", "start": 1}],
            "RequestsPerDay": [{"data": "[[1, 2]]"}],
            "Other": [{"data": [[3, 4]]}, {"no": "data"}]
        }))
        .unwrap();
        assert_eq!(chart.properties["start"], "1");
        assert_eq!(chart.series("RequestsPerDay").unwrap().data[0][1], 2);
        assert_eq!(chart.series("Other").unwrap().data[0][0], 3);
        assert!(chart.series("Missing").is_none());
    }

    #[test]
    fn token_debug_masks_the_private_key() {
        let token = Token {
            number: Some("the-api-key".into()),
            private_key: Some("top-secret".into()),
            shop_url: Some("https://shop.test/?shoptoken=the-api-key".into()),
            customer_portal_url: Some("https://portal.test/?token=the-api-key".into()),
            ..Token::default()
        };
        let debug = format!("{token:?}");
        assert!(!debug.contains("top-secret"));
        assert!(!debug.contains("the-api-key"), "{debug}");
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
