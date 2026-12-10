//! Values of the enumerated fields, as the OpenAPI spec lists them.
//!
//! The entity fields are plain strings, so a value NetLicensing adds later still parses. Use these
//! constants to write them without typos.

/// `ProductModule::licensing_model`.
pub mod licensing_model {
    /// Try & Buy.
    pub const TRY_AND_BUY: &str = "TryAndBuy";
    /// Rental.
    pub const RENTAL: &str = "Rental";
    /// Subscription.
    pub const SUBSCRIPTION: &str = "Subscription";
    /// Floating.
    pub const FLOATING: &str = "Floating";
    /// Multi-Feature.
    pub const MULTI_FEATURE: &str = "MultiFeature";
    /// Pay-per-Use.
    pub const PAY_PER_USE: &str = "PayPerUse";
    /// Pricing Table.
    pub const PRICING_TABLE: &str = "PricingTable";
    /// Quota.
    pub const QUOTA: &str = "Quota";
    /// Node-Locked.
    pub const NODE_LOCKED: &str = "NodeLocked";
    /// Discount (promo codes).
    pub const DISCOUNT: &str = "Discount";
}

/// `LicenseTemplate::license_type`. Each licensing model accepts only some of them.
pub mod license_type {
    /// A feature that is on or off.
    pub const FEATURE: &str = "FEATURE";
    /// A period of time.
    pub const TIME_VOLUME: &str = "TIMEVOLUME";
    /// Concurrent sessions.
    pub const FLOATING: &str = "FLOATING";
    /// A number of uses, a quota or a number of nodes.
    pub const QUANTITY: &str = "QUANTITY";
}

/// `time_volume_period` of license templates and licenses.
pub mod time_volume_period {
    /// Days.
    pub const DAY: &str = "DAY";
    /// Weeks.
    pub const WEEK: &str = "WEEK";
    /// Months.
    pub const MONTH: &str = "MONTH";
    /// Years.
    pub const YEAR: &str = "YEAR";
}

/// `Token::token_type`.
pub mod token_type {
    /// The default token.
    pub const DEFAULT: &str = "DEFAULT";
    /// An API key; see [`super::api_key_role`].
    pub const API_KEY: &str = "APIKEY";
    /// A one-time NetLicensing Shop link for a licensee.
    pub const SHOP: &str = "SHOP";
    /// An action link, such as the customer portal login.
    pub const ACTION: &str = "ACTION";
}

/// `Token::api_key_role`, from the narrowest to the widest.
pub mod api_key_role {
    /// Validation and the licensee's own data: the role for software you ship.
    pub const LICENSEE: &str = "ROLE_APIKEY_LICENSEE";
    /// Read access and reports.
    pub const ANALYTICS: &str = "ROLE_APIKEY_ANALYTICS";
    /// Licensees and licenses.
    pub const OPERATION: &str = "ROLE_APIKEY_OPERATION";
    /// Products, modules and templates as well.
    pub const MAINTENANCE: &str = "ROLE_APIKEY_MAINTENANCE";
    /// Everything an API key may do.
    pub const ADMIN: &str = "ROLE_APIKEY_ADMIN";
}

/// `Token::action` of `ACTION` tokens.
pub mod token_action {
    /// Opens the customer portal for the licensee (`Token::customer_portal_url`).
    pub const LICENSEE_LOGIN: &str = "licenseeLogin";
}

/// `Transaction::status`.
pub mod transaction_status {
    /// Not completed yet.
    pub const PENDING: &str = "PENDING";
    /// Completed.
    pub const CLOSED: &str = "CLOSED";
}

/// `Transaction::source`. Use [`SHOP`](transaction_source::SHOP) for transactions you create; NetLicensing
/// sets the others.
pub mod transaction_source {
    /// A purchase, or a transaction created through the API.
    pub const SHOP: &str = "SHOP";
}

/// `Notification::events`.
pub mod notification_event {
    /// A licensee was created.
    pub const LICENSEE_CREATED: &str = "LICENSEE_CREATED";
    /// A license was created.
    pub const LICENSE_CREATED: &str = "LICENSE_CREATED";
    /// The warning level of a licensee changed.
    pub const WARNING_LEVEL_CHANGED: &str = "WARNING_LEVEL_CHANGED";
    /// A payment transaction was processed.
    pub const PAYMENT_TRANSACTION_PROCESSED: &str = "PAYMENT_TRANSACTION_PROCESSED";
}

/// `Notification::protocol`.
pub mod notification_protocol {
    /// An HTTP call to `Notification::endpoint`.
    pub const WEBHOOK: &str = "WEBHOOK";
}

/// Report names for [`crate::Reporting::get`].
pub mod report {
    /// Validation requests per day.
    pub const REQUESTS_DAY: &str = "requests-day";
    /// License revenue per day.
    pub const LICENSES_REVENUE_DAY: &str = "licenses-revenue-day";
    /// Revenue per license type.
    pub const REVENUE_LICENSE_TYPE: &str = "revenue-license-type";
}
