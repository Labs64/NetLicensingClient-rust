//! List the active products of the account in `NETLICENSING_API_KEY`.
//!
//! ```bash
//! NETLICENSING_API_KEY=... cargo run --example quickstart
//! ```

use netlicensing::{Filter, NetLicensingClient};

fn main() -> netlicensing::Result<()> {
    let api_key = std::env::var("NETLICENSING_API_KEY")
        .map_err(|_| netlicensing::Error::Validation("set NETLICENSING_API_KEY".into()))?;
    let client = NetLicensingClient::new(api_key)?;

    let page = client
        .products
        .list(Some(&Filter::new().with("active", true)))?;
    let total = page.total_items.unwrap_or_default();
    for product in page {
        println!(
            "{} {}",
            product.number.unwrap_or_default(),
            product.name.unwrap_or_default()
        );
    }
    println!("{total} product(s)");
    Ok(())
}
