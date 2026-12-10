<a href="https://netlicensing.io"><img src="https://netlicensing.io/img/netlicensing-stage-twitter.jpg" alt="Labs64 NetLicensing"></a>

# NetLicensing Client for Rust

Official Rust client, built for [Labs64 NetLicensing](https://netlicensing.io).

[![CI](https://github.com/Labs64/NetLicensingClient-rust/actions/workflows/netlicensing-rust-ci.yml/badge.svg?branch=master)](https://github.com/Labs64/NetLicensingClient-rust/actions/workflows/netlicensing-rust-ci.yml)
[![Crates.io](https://img.shields.io/crates/v/netlicensing.svg)](https://crates.io/crates/netlicensing)
[![License](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](https://github.com/Labs64/NetLicensingClient-rust/blob/master/LICENSE)
[![Wiki](https://img.shields.io/badge/Documentation-Wiki-AB6543.svg)](https://netlicensing.io/wiki/)

Validate licenses in your application, and manage products, customers and licenses from your backend. A synchronous, typed client for Rust 1.85 or newer.

## Install

```sh
cargo add netlicensing
```

The client is 0.x, so the API may change between minor releases.

## Quickstart

Check whether a customer may use your product:

```rust,no_run
use netlicensing::{NetLicensingClient, ValidationParameters};

fn main() -> netlicensing::Result<()> {
    let client = NetLicensingClient::new("YOUR_API_KEY")?;

    let result = client.validate(
        "customer-42",
        &ValidationParameters::new().product_number("P001"),
    )?;
    let licensed = result.by_product_module("M001").is_some_and(|m| m.is_valid());
    println!("licensed: {licensed}");
    Ok(())
}
```

Replace `YOUR_API_KEY` with an [API key](https://netlicensing.io/wiki/security) (use the role `ROLE_APIKEY_LICENSEE` in software you ship), `P001` with your product number and `M001` with your product module number. `customer-42` is your own ID for the customer.

## Signed and offline validation

Give the API key a private key, and the client a matching public key: every validation response is then signed by NetLicensing and checked by the client. Keep `result.signed_xml` to validate offline later.

```rust,no_run
use netlicensing::{Config, NetLicensingClient, ValidationParameters};

fn main() -> netlicensing::Result<()> {
    let public_key = std::fs::read_to_string("public.pem").expect("public key");
    let client = NetLicensingClient::with_config(Config {
        api_key: Some("YOUR_API_KEY".into()),
        public_key: Some(public_key.clone()),
        ..Config::default()
    })?;
    let parameters = ValidationParameters {
        for_offline_use: Some(true),
        ..ValidationParameters::new().product_number("P001")
    };
    let stored = client.validate("customer-42", &parameters)?.signed_xml.unwrap_or_default();

    // later, without a connection; check result.ttl before trusting it
    let result = netlicensing::validate_offline(&stored, &public_key)?;
    println!("licensed: {}", result.is_valid());
    Ok(())
}
```

## Documentation

| Read | For |
|---|---|
| [Licensing models](https://netlicensing.io/wiki/licensing-models) | Try & Buy, Subscription, Floating, Node-Locked and more |
| [Security](https://netlicensing.io/wiki/security) | API keys and roles |
| [Offline validation](https://netlicensing.io/wiki/offline-license-validation) | keep licensing without a connection |
| [REST API](https://netlicensing.io/wiki/restful-api) | every operation and field |
| [API reference](https://docs.rs/netlicensing) | every type and method of this client |
| [Demo](https://github.com/Labs64/NetLicensingClient-rust/blob/master/examples/demo.rs) | products, licensees, signed and offline validation, shop: `cargo run --example demo` runs it on the public demo account |

Found a bug or missing something? [Open an issue](https://github.com/Labs64/NetLicensingClient-rust/issues). Pull requests are welcome.

## License

[Apache License 2.0](https://github.com/Labs64/NetLicensingClient-rust/blob/master/LICENSE)
