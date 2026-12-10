<a href="https://netlicensing.io"><img src="https://netlicensing.io/img/netlicensing-stage-twitter.jpg" alt="Innovative License Management Solution"></a>

# [Labs64 NetLicensing](https://netlicensing.io) Client (Rust)

[![Crates.io](https://img.shields.io/crates/v/netlicensing.svg)](https://crates.io/crates/netlicensing)
[![Docs.rs](https://img.shields.io/docsrs/netlicensing)](https://docs.rs/netlicensing)
[![Apache License 2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](https://github.com/Labs64/NetLicensingClient-rust/blob/master/LICENSE)
[![📖 Documentation](https://img.shields.io/badge/📖%20Documentation-Wiki-AB6543.svg)](https://netlicensing.io/wiki/restful-api)

Synchronous Rust client for the [Labs64 NetLicensing](https://netlicensing.io) RESTful API, built on
[reqwest](https://docs.rs/reqwest) with typed entity models and spec-accurate errors.

## Installation

```bash
cargo add netlicensing
```

## Quickstart

```rust,no_run
use netlicensing::{Filter, NetLicensingClient};

fn main() -> netlicensing::Result<()> {
    let client = NetLicensingClient::new("YOUR_API_KEY")?; // or NetLicensingClient::from_env()

    for product in client.products.list(Some(&Filter::new().with("active", true)))? {
        println!("{}", product.number.unwrap_or_default());
    }
    Ok(())
}
```

Create, validate and clean up:

```rust,no_run
use netlicensing::{Filter, NetLicensingClient, Licensee, Product, ValidationParameters};

fn main() -> netlicensing::Result<()> {
    let client = NetLicensingClient::from_env()?;

    let product = client.products.create(&Product {
        number: Some("P-1".into()),
        name: Some("My Product".into()),
        ..Product::default()
    })?;
    let licensee = client.licensees.create(&Licensee {
        number: Some("CUSTOMER-1".into()),
        product_number: product.number.clone(),
        ..Licensee::default()
    })?;

    let result = client.validate(
        licensee.number.as_deref().unwrap_or_default(),
        &ValidationParameters {
            product_number: product.number.clone(),
            dry_run: Some(true),
            ..ValidationParameters::default()
        },
    )?;
    println!("valid: {}", result.is_valid());

    client.products.delete("P-1")?;
    Ok(())
}
```

## Features

| Area | Client attribute |
|---|---|
| Products, modules, license templates | `products`, `product_modules`, `license_templates` |
| Licensees and licenses | `licensees` (`validate`, `transfer`), `licenses` |
| Validation | `client.validate(...)`, `client.licensees.validate(...)` |
| Tokens (Shop, API key) | `tokens` (`create_shop_token`) |
| Bundles, transactions, payment methods, notifications | `bundles` (`obtain`), `transactions` (`send_order_confirmation`), `payment_methods`, `notifications` |
| Reference data, pricing table, reports | `utility`, `licensing_models`, `reporting` |

Every resource has `get`, `list`, `list_with`, `list_all`, `create`, `update`, `create_form`, `update_form`,
`delete` and `delete_cascade`. `list` takes a [`Filter`]:

```rust,no_run
use netlicensing::{Filter, ListOptions, NetLicensingClient};

fn main() -> netlicensing::Result<()> {
    let client = NetLicensingClient::new("YOUR_API_KEY")?;
    let filter = Filter::new().with("active", true).with("productNumber", "P-1");
    let options = ListOptions {
        page: Some(0),
        items: Some(50),
        sort_order: Some("number".into()),
        ..ListOptions::default()
    };
    let page = client.licensees.list_with(Some(&filter), &options)?;
    for licensee in page {
        println!("{}", licensee.number.unwrap_or_default());
    }
    Ok(())
}
```

## Configuration

Constructor arguments win over environment variables. `Config` is a plain struct:

```rust,no_run
use std::time::Duration;
use netlicensing::{Config, NetLicensingClient};

let client = NetLicensingClient::with_config(Config {
    api_key: Some("YOUR_API_KEY".into()),
    timeout: Duration::from_secs(30),
    retries: 2,
    ..Config::default()
})?;
```

| Environment variable | Default |
|---|---|
| `NETLICENSING_API_KEY` or `NETLICENSING_USERNAME` + `NETLICENSING_PASSWORD` | none (Basic auth) |
| `NETLICENSING_BASE_URL` | `https://go.netlicensing.io/core/v2/rest` |
| `NETLICENSING_TIMEOUT`, `NETLICENSING_CONNECT_TIMEOUT` | 30, 10 seconds |
| `NETLICENSING_RETRIES`, `NETLICENSING_RETRY_BACKOFF` | 2, 0.25 seconds |
| `NETLICENSING_MAX_RETRY_AFTER` | 60 seconds |
| `NETLICENSING_VERIFY` | `true` (TLS verification) |

Idempotent requests (`GET`) are retried with exponential backoff and `Retry-After`; `POST`/`DELETE` are
retried only when the request certainly never reached the server. A `Retry-After` above
`max_retry_after` fails the call instead of sleeping.

## Error handling

```rust,no_run
use netlicensing::{Error, NetLicensingClient};

fn main() -> netlicensing::Result<()> {
    let client = NetLicensingClient::new("YOUR_API_KEY")?;
    match client.licensees.get("CUSTOMER-1") {
        Ok(licensee) => println!("{:?}", licensee.name),
        Err(Error::NotFound(api)) => println!("missing: {}", api.message),
        Err(Error::RateLimited(api)) => println!("retry after {:?} s", api.retry_after),
        Err(error) => println!("failed: {error}"),
    }
    Ok(())
}
```

`Error` distinguishes `Api`, `NotFound`, `Auth`, `PaymentRequired`, `RateLimited`, `InvalidResponse`,
`Network`, `Timeout` and `Validation`. API errors carry `status_code`, `error_id`, `infos`,
`retry_after` and `netlicensing_response` (false when a gateway answered). Token numbers are masked in
error paths and `Config` hides secrets in its `Debug` output.

## Notes and limitations

- The client is synchronous (`reqwest::blocking`). An async twin is not implemented yet.
- JSON envelopes only: signed (XML-DSig) validation responses are not verified yet. `validate` reads
  the normal JSON result.
- Money and other decimal properties (`price`, `total`, `discount`) are exposed as exact `String`
  values, never as floating point.
- Unknown response properties are kept in the entity's `extra` map; scalar ones are sent back on
  updates. Nested lists and JSON objects are never echoed: use `create_form` / `update_form` to set
  vendor-defined custom properties explicitly.
- `PaymentMethod` supports only `get`, `list` and `update`; `Transaction` cannot be deleted.

## References

- [NetLicensing RESTful API](https://netlicensing.io/wiki/restful-api) (wiki) and the
  [API reference](https://netlicensing.io/NetLicensing-API/)
- [Security / API key identification](https://netlicensing.io/wiki/security),
  [Licensing models](https://netlicensing.io/wiki/licensing-models),
  [Management console](https://ui.netlicensing.io)

## How to Contribute

Everyone is welcome to [contribute](https://github.com/Labs64/NetLicensingClient-rust/issues). Run the
checks before opening a pull request:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## License

Open-source software under the [Apache License Version 2.0](LICENSE).

---

Visit Labs64 NetLicensing at https://netlicensing.io
