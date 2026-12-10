//! Rust client for the [Labs64 NetLicensing](https://netlicensing.io) RESTful API.
//!
//! The client is synchronous and built on [`reqwest::blocking`]. It covers the CRUD services,
//! licensee validation and transfer, shop tokens, bundle obtain, reference data and reports.
//!
//! ```no_run
//! use netlicensing::{Filter, NetLicensingClient};
//!
//! # fn main() -> netlicensing::Result<()> {
//! let client = NetLicensingClient::new("YOUR_API_KEY")?;
//! let page = client.products.list(Some(&Filter::new().with("active", true)))?;
//! for product in page.items {
//!     println!("{}", product.number.unwrap_or_default());
//! }
//! # Ok(())
//! # }
//! ```
//!
//! Errors are typed by kind (not found, authentication, rate limit, ...) and carry the
//! NetLicensing `infos` of the response. See [`Error`].

mod client;
mod config;
mod envelope;
mod error;
mod filter;
mod form;
mod models;
mod resource;
mod services;

pub use client::NetLicensingClient;
pub use config::{Config, DEFAULT_BASE_URL};
pub use error::{ApiError, Error, Info, Result};
pub use filter::{Filter, ListOptions};
pub use form::Form;
pub use models::*;
pub use resource::Resource;
pub use services::{LicensingModels, Reporting, Utility};

/// Version of this client, sent in the `User-Agent` header.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
