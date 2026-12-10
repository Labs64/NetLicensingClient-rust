//! Which operations each NetLicensing entity supports.
//!
//! The traits follow the OpenAPI spec: [`crate::Resource`] offers `create` only for entities that
//! implement [`Create`], and so on, so a call the API does not have does not compile.
//!
//! | Entity | list, get | create | update | delete | delete with cascade |
//! |---|---|---|---|---|---|
//! | [`Product`], [`ProductModule`], [`LicenseTemplate`], [`Licensee`], [`License`] | yes | yes | yes | yes | yes |
//! | [`Bundle`], [`Notification`] | yes | yes | yes | yes | |
//! | [`Transaction`] | yes | yes | yes | | |
//! | [`Token`] | yes | yes | | yes | |
//! | [`PaymentMethod`] | yes | | yes | | |

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::models::{
    Bundle, License, LicenseTemplate, Licensee, Notification, PaymentMethod, Product,
    ProductModule, Token, Transaction,
};

mod sealed {
    pub trait Sealed {}
}

/// An entity with its own API endpoint. Implemented by the entity types of this crate only.
pub trait Entity: sealed::Sealed + Serialize + DeserializeOwned {
    /// Path of the endpoint below the base URL, for example `product`.
    const ENDPOINT: &'static str;
    /// The `type` of the entity's items in a response, for example `Product`.
    const ITEM_TYPE: &'static str;
}

/// The entity can be created (`POST /{endpoint}`).
pub trait Create: Entity {}
/// The entity can be updated (`POST /{endpoint}/{number}`).
pub trait Update: Entity {}
/// The entity can be deleted (`DELETE /{endpoint}/{number}`).
pub trait Delete: Entity {}
/// The entity can be deleted together with its children (`forceCascade=true`).
pub trait CascadeDelete: Delete {}

macro_rules! entity {
    ($type:ty, $endpoint:literal, $item_type:literal $(, $capability:ident)*) => {
        impl sealed::Sealed for $type {}
        impl Entity for $type {
            const ENDPOINT: &'static str = $endpoint;
            const ITEM_TYPE: &'static str = $item_type;
        }
        $(impl $capability for $type {})*
    };
}

entity!(
    Product,
    "product",
    "Product",
    Create,
    Update,
    Delete,
    CascadeDelete
);
entity!(
    ProductModule,
    "productmodule",
    "ProductModule",
    Create,
    Update,
    Delete,
    CascadeDelete
);
entity!(
    LicenseTemplate,
    "licensetemplate",
    "LicenseTemplate",
    Create,
    Update,
    Delete,
    CascadeDelete
);
entity!(
    Licensee,
    "licensee",
    "Licensee",
    Create,
    Update,
    Delete,
    CascadeDelete
);
entity!(
    License,
    "license",
    "License",
    Create,
    Update,
    Delete,
    CascadeDelete
);
entity!(Bundle, "bundle", "Bundle", Create, Update, Delete);
entity!(
    Notification,
    "notification",
    "Notification",
    Create,
    Update,
    Delete
);
entity!(Transaction, "transaction", "Transaction", Create, Update);
entity!(Token, "token", "Token", Create, Delete);
entity!(PaymentMethod, "paymentmethod", "PaymentMethod", Update);
