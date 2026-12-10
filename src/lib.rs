//! Rust client for the [Labs64 NetLicensing](https://netlicensing.io) RESTful API.
//!
//! The client is synchronous and built on [`reqwest::blocking`]. It covers every operation of the
//! [NetLicensing API](https://netlicensing.io/wiki/restful-api): products, modules, license
//! templates, licensees, licenses, bundles, tokens, transactions, payment methods, notifications,
//! validation (online, signed and offline), license transfer, discounts, reference data, pricing
//! tables and reports.
//!
//! ```no_run
//! use netlicensing::{NetLicensingClient, ValidationParameters};
//!
//! # fn main() -> netlicensing::Result<()> {
//! let client = NetLicensingClient::new("YOUR_API_KEY")?;
//! let result = client.validate(
//!     "customer-42",
//!     &ValidationParameters::new().product_number("P001"),
//! )?;
//! println!("valid: {}", result.is_valid());
//! # Ok(())
//! # }
//! ```
//!
//! Each entity has a service on the client (`client.products`, `client.licensees`, ...). It offers
//! only the operations the API has for that entity; see [`entity`].
//!
//! Errors are typed by kind (not found, authentication, rate limit, ...) and carry the
//! NetLicensing messages of the response. See [`Error`].
//!
//! # Features
//!
//! - `signature` (default): signed and offline validation, see [`Config::public_key`] and
//!   [`validate_offline`].

#![cfg_attr(docsrs, feature(doc_cfg))]

mod client;
mod config;
pub mod constants;
pub mod entity;
mod envelope;
mod error;
mod filter;
mod form;
mod models;
mod resource;
mod services;
#[cfg(feature = "signature")]
mod signature;

pub use client::NetLicensingClient;
pub use config::{
    Config, DEFAULT_BASE_URL, DEFAULT_CONNECT_TIMEOUT, DEFAULT_MAX_RETRY_AFTER, DEFAULT_RETRIES,
    DEFAULT_RETRY_BACKOFF, DEFAULT_TIMEOUT,
};
pub use error::{ApiError, Error, Info, Result};
pub use filter::{Filter, ListOptions};
pub use form::Form;
pub use models::*;
pub use resource::Resource;
#[cfg(feature = "signature")]
pub use services::validate_offline;
pub use services::{LicensingModels, Reporting, Utility};
#[cfg(feature = "signature")]
pub use signature::PublicKey;

/// Version of this client, sent in the `User-Agent` header.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

// The README examples compile as doctests.
#[cfg(all(doctest, feature = "signature"))]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
