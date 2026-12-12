//! Run the main features against the public NetLicensing demo account, then delete everything
//! the run created.
//!
//! ```bash
//! cargo run --example demo
//! ```
//!
//! It creates a product with a module and a license template, a licensee, a shop token and an
//! API key, validates the licensee online, signed and offline, and deletes the product (with
//! everything below it) and the tokens at the end, also after a failure. The API key's key pair
//! is generated for the run; no private key is stored anywhere.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aws_lc_rs::encoding::{AsDer, Pkcs8V1Der, PublicKeyX509Der};
use aws_lc_rs::rsa::KeySize;
use aws_lc_rs::signature::{KeyPair, RsaKeyPair};
use base64::Engine;
use netlicensing::constants::{api_key_role, license_type, licensing_model, token_type};
use netlicensing::{
    validate_offline, Config, Error, LicenseTemplate, Licensee, NetLicensingClient, Product,
    ProductModule, Token, ValidationParameters,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let vendor = NetLicensingClient::with_config(Config {
        base_url: setting("NETLICENSING_BASE_URL", &Config::default().base_url),
        username: Some(setting("NETLICENSING_USERNAME", "demo")),
        password: Some(setting("NETLICENSING_PASSWORD", "demo")),
        ..Config::default()
    })?;
    let suffix = format!(
        "{:X}",
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() % 0xFF_FFFF
    );
    let product_number = format!("RS-DEMO-{suffix}");
    let mut tokens = Vec::new();

    let result = run(&vendor, &product_number, &mut tokens);

    println!("Cleanup");
    for token in &tokens {
        report(
            "  delete token",
            retry_throttled(|| vendor.tokens.delete(token)),
        );
    }
    report(
        &format!("  delete product {product_number} with everything below it"),
        retry_throttled(|| vendor.products.delete_cascade(&product_number)),
    );
    result
}

// A 403 without a NetLicensing message is taken to come from the gateway in front of NetLicensing, which
// throttles frequent writes to the shared demo account. The assumption, not verified, is that the gateway
// rejects such a request before NetLicensing handles it, so that repeating it duplicates nothing.
// A permission error carries a message and is not retried. The waits add up to eleven and a half minutes.
fn retry_throttled<T>(
    mut call: impl FnMut() -> netlicensing::Result<T>,
) -> netlicensing::Result<T> {
    for seconds in [30, 60, 120, 240, 240] {
        match call() {
            Err(error @ Error::Auth(_))
                if error.status_code() == Some(403) && error.infos().is_empty() =>
            {
                println!("  throttled by the gateway, retrying in {seconds} s");
                std::thread::sleep(Duration::from_secs(seconds));
            }
            result => return result,
        }
    }
    call()
}

// your own vendor account from the environment, or the public demo account
fn setting(name: &str, fallback: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| fallback.into())
}

fn run(
    vendor: &NetLicensingClient,
    product_number: &str,
    tokens: &mut Vec<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    println!("Setup");
    let product = retry_throttled(|| {
        vendor.products.create(&Product {
            number: Some(product_number.into()),
            name: Some("Rust client demo".into()),
            version: Some("1.0".into()),
            active: Some(true),
            licensee_auto_create: Some(true),
            ..Product::default()
        })
    })?;
    println!(
        "  product {}",
        product.number.as_deref().unwrap_or_default()
    );

    let module_number = format!("{product_number}-M");
    retry_throttled(|| {
        vendor.product_modules.create(&ProductModule {
            number: Some(module_number.clone()),
            product_number: Some(product_number.into()),
            name: Some("Main feature".into()),
            licensing_model: Some(licensing_model::TRY_AND_BUY.into()),
            active: Some(true),
            ..ProductModule::default()
        })
    })?;
    retry_throttled(|| {
        vendor.license_templates.create(&LicenseTemplate {
            number: Some(format!("{product_number}-T")),
            product_module_number: Some(module_number.clone()),
            name: Some("Full version".into()),
            license_type: Some(license_type::FEATURE.into()),
            price: Some("0".into()),
            currency: Some("EUR".into()),
            automatic: Some(true),
            active: Some(true),
            ..LicenseTemplate::default()
        })
    })?;
    let licensee_number = format!("{product_number}-L");
    retry_throttled(|| {
        vendor.licensees.create(&Licensee {
            number: Some(licensee_number.clone()),
            product_number: Some(product_number.into()),
            name: Some("Demo customer".into()),
            active: Some(true),
            ..Licensee::default()
        })
    })?;
    println!("  module {module_number}, licensee {licensee_number}");

    println!("Validation");
    let parameters = ValidationParameters::new().product_number(product_number);
    let result = retry_throttled(|| vendor.validate(&licensee_number, &parameters))?;
    println!("  online: valid = {}", result.is_valid());
    if !result.is_valid() {
        return Err("the licensee should be valid".into());
    }

    // An API key whose private key signs validation responses; the client checks them with the
    // public key, here and offline.
    let key_pair = RsaKeyPair::generate(KeySize::Rsa2048)?;
    let private_der: Pkcs8V1Der<'_> = key_pair.as_der()?;
    let public_der: PublicKeyX509Der<'_> = key_pair.public_key().as_der()?;
    let api_key = retry_throttled(|| {
        vendor.tokens.create(&Token {
            token_type: Some(token_type::API_KEY.into()),
            api_key_role: Some(api_key_role::LICENSEE.into()),
            private_key: Some(pem("PRIVATE KEY", private_der.as_ref())),
            ..Token::default()
        })
    })?;
    let api_key = api_key.number.ok_or("the API key has no number")?;
    tokens.push(api_key.clone());
    let public_key = pem("PUBLIC KEY", public_der.as_ref());

    let shipped = NetLicensingClient::with_config(Config {
        base_url: setting("NETLICENSING_BASE_URL", &Config::default().base_url),
        api_key: Some(api_key),
        public_key: Some(public_key.clone()),
        ..Config::default()
    })?;
    let offline_use = ValidationParameters {
        for_offline_use: Some(true),
        ..parameters
    };
    let signed = retry_throttled(|| shipped.validate(&licensee_number, &offline_use))?;
    println!(
        "  signed: valid = {}, signature checked, ttl {}",
        signed.is_valid(),
        signed.ttl.as_deref().unwrap_or("-")
    );
    let stored = signed.signed_xml.ok_or("no signed response")?;
    let offline = validate_offline(&stored, &public_key)?;
    println!("  offline: valid = {}", offline.is_valid());

    println!("Shop");
    let shop = retry_throttled(|| vendor.tokens.create_shop_token(&licensee_number))?;
    tokens.push(shop.number.clone().unwrap_or_default());
    println!(
        "  checkout link: {}",
        shop.shop_url.as_deref().unwrap_or("-")
    );

    println!("Reference data");
    println!(
        "  {} licensing models, {} countries",
        retry_throttled(|| vendor.utility.list_licensing_models())?.len(),
        retry_throttled(|| vendor.utility.list_countries())?.len()
    );
    Ok(())
}

fn pem(label: &str, der: &[u8]) -> String {
    let body = base64::engine::general_purpose::STANDARD.encode(der);
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .map(|chunk| std::str::from_utf8(chunk).unwrap_or_default())
        .collect();
    format!(
        "-----BEGIN {label}-----\n{}\n-----END {label}-----\n",
        lines.join("\n")
    )
}

fn report(step: &str, result: netlicensing::Result<()>) {
    match result {
        Ok(()) => println!("{step}: done"),
        Err(error) => println!("{step}: {error}"),
    }
}
