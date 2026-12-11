//! Client behaviour against a local mock server: requests, parsing, errors and retries.

use std::time::Duration;

use httpmock::prelude::*;
use netlicensing::{
    Config, Error, Filter, LicenseTemplate, Licensee, ListOptions, NetLicensingClient, Product,
    Token, ValidationParameters,
};
use serde_json::json;

fn client(server: &MockServer) -> NetLicensingClient {
    NetLicensingClient::with_config(Config {
        base_url: server.base_url(),
        api_key: Some("key".into()),
        retries: 0,
        ..Config::default()
    })
    .unwrap()
}

#[test]
fn lists_products_with_filter_and_basic_auth() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET)
            .path("/product")
            .query_param("filter", "active=true")
            .header("authorization", "Basic YXBpS2V5OmtleQ==");
        then.status(200).header("content-type", "application/json").json_body(json!({
            "infos": {"info": []},
            "items": {
                "pagenumber": "0", "itemsnumber": "1", "totalpages": "1", "totalitems": "1", "hasnext": "false",
                "item": [{
                    "type": "Product",
                    "property": [
                        {"name": "number", "value": "P-1"},
                        {"name": "name", "value": "Demo"},
                        {"name": "active", "value": "true"}
                    ]
                }]
            }
        }));
    });

    let page = client(&server)
        .products
        .list(Some(&Filter::new().with("active", true)))
        .unwrap();

    mock.assert();
    assert_eq!(page.len(), 1);
    assert_eq!(page.items[0].number.as_deref(), Some("P-1"));
    assert_eq!(page.items[0].active, Some(true));
    assert_eq!(page.total_items, Some(1));
    assert!(!page.has_next);
}

#[test]
fn list_options_are_merged_into_the_filter() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET).path("/product").query_param(
            "filter",
            "active=true;page=2;items=10;sortorder=number;sortdirection=DESC",
        );
        then.status(200)
            .json_body(json!({"infos": {}, "items": {}}));
    });

    let options = ListOptions {
        page: Some(2),
        items: Some(10),
        sort_order: Some("number".into()),
        sort_direction: Some("desc".into()),
    };
    let page = client(&server)
        .products
        .list_with(Some(&Filter::new().with("active", true)), &options)
        .unwrap();

    mock.assert();
    assert!(page.is_empty());
}

#[test]
fn not_found_is_a_typed_error() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/licensee/C-1");
        then.status(400).json_body(json!({
            "infos": {"info": [{"id": "NotFoundException", "type": "ERROR", "value": "Licensee not found"}]}
        }));
    });

    let error = client(&server).licensees.get("C-1").unwrap_err();
    match &error {
        Error::NotFound(api) => {
            assert_eq!(api.status_code, 400);
            assert_eq!(api.error_id.as_deref(), Some("NotFoundException"));
            assert_eq!(api.message, "Licensee not found");
            assert!(api.netlicensing_response);
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert_eq!(error.error_id(), Some("NotFoundException"));
}

#[test]
fn creates_a_product_from_a_model() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/product")
            .header("content-type", "application/x-www-form-urlencoded")
            .body_includes("name=Demo+Product");
        then.status(200).json_body(json!({
            "infos": {},
            "items": {"item": [{"type": "Product", "property": [
                {"name": "number", "value": "P-1"},
                {"name": "name", "value": "Demo Product"}
            ]}]}
        }));
    });

    let product = client(&server)
        .products
        .create(&Product {
            name: Some("Demo Product".into()),
            ..Product::default()
        })
        .unwrap();

    mock.assert();
    assert_eq!(product.number.as_deref(), Some("P-1"));
    assert_eq!(product.name.as_deref(), Some("Demo Product"));
}

#[test]
fn validates_a_licensee() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/licensee/C-1/validate")
            .body_includes("productNumber=P-1")
            .body_includes("dryRun=true");
        then.status(200).json_body(json!({
            "infos": {},
            "items": {"item": [
                {"type": "Licensee", "property": [{"name": "number", "value": "C-1"}]},
                {"type": "ProductModuleValidation", "property": [
                    {"name": "productModuleNumber", "value": "PM-1"},
                    {"name": "valid", "value": "true"},
                    {"name": "licensingModel", "value": "Subscription"}
                ]}
            ]},
            "ttl": 1700000000
        }));
    });

    let parameters = ValidationParameters {
        product_number: Some("P-1".into()),
        dry_run: Some(true),
        ..ValidationParameters::default()
    };
    let result = client(&server)
        .licensees
        .validate("C-1", &parameters)
        .unwrap();

    mock.assert();
    assert!(result.is_valid());
    assert_eq!(
        result
            .licensee
            .as_ref()
            .and_then(|licensee| licensee.number.as_deref()),
        Some("C-1")
    );
    assert_eq!(
        result
            .by_product_module("PM-1")
            .unwrap()
            .licensing_model
            .as_deref(),
        Some("Subscription")
    );
    assert!(result.by_product_module("PM-2").is_none());
}

#[test]
fn creates_a_shop_token() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/token")
            .body_includes("tokenType=SHOP")
            .body_includes("licenseeNumber=C-1");
        then.status(200).json_body(json!({
            "infos": {},
            "items": {"item": [{"type": "Token", "property": [
                {"name": "number", "value": "T-1"},
                {"name": "shopURL", "value": "https://shop.example/T-1"}
            ]}]}
        }));
    });

    let token = client(&server).tokens.create_shop_token("C-1").unwrap();

    mock.assert();
    assert_eq!(token.number.as_deref(), Some("T-1"));
    assert_eq!(token.shop_url.as_deref(), Some("https://shop.example/T-1"));
}

#[test]
fn error_infos_turn_a_success_status_into_an_error() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/license");
        then.status(200).json_body(json!({
            "infos": {"info": [{"id": "IllegalOperationException", "type": "ERROR", "value": "Not allowed"}]},
            "items": {}
        }));
    });

    let error = client(&server).licenses.list(None).unwrap_err();
    assert!(matches!(error, Error::Api(_)));
    assert_eq!(error.status_code(), Some(200));
    assert_eq!(error.error_id(), Some("IllegalOperationException"));
}

#[test]
fn retries_idempotent_requests() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET).path("/product");
        then.status(503).body("unavailable");
    });
    let client = NetLicensingClient::with_config(Config {
        base_url: server.base_url(),
        api_key: Some("key".into()),
        retries: 1,
        retry_backoff: Duration::ZERO,
        ..Config::default()
    })
    .unwrap();

    let error = client.products.list(None).unwrap_err();

    assert_eq!(mock.calls(), 2);
    assert_eq!(error.status_code(), Some(503));
}

#[test]
fn long_retry_after_is_not_waited_out() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET).path("/product");
        then.status(429).header("retry-after", "300").json_body(json!({
            "infos": {"info": [{"id": "RateLimitException", "type": "ERROR", "value": "Too many requests"}]}
        }));
    });
    let client = NetLicensingClient::with_config(Config {
        base_url: server.base_url(),
        api_key: Some("key".into()),
        retries: 3,
        retry_backoff: Duration::ZERO,
        max_retry_after: Duration::from_secs(5),
        ..Config::default()
    })
    .unwrap();

    let error = client.products.list(None).unwrap_err();

    assert_eq!(mock.calls(), 1);
    assert!(matches!(error, Error::RateLimited(_)));
    assert_eq!(error.retry_after(), Some(300.0));
}

#[test]
fn lists_reference_values() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/utility/currencies");
        then.status(200).json_body(json!({
            "infos": {},
            "items": {"item": [
                {"type": "Currency", "property": [{"name": "name", "value": "EUR"}]},
                {"type": "Currency", "property": [{"name": "name", "value": "USD"}]}
            ]}
        }));
    });

    assert_eq!(
        client(&server).utility.list_currencies().unwrap(),
        vec!["EUR", "USD"]
    );
}

#[test]
fn deletes_with_cascade() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(DELETE)
            .path("/product/P-1")
            .query_param("forceCascade", "true");
        then.status(204);
    });

    client(&server).products.delete_cascade("P-1").unwrap();

    mock.assert();
}

#[test]
fn transfers_licenses() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/licensee/C-2/transfer")
            .body_includes("sourceLicenseeNumber=C-1");
        then.status(204);
    });

    client(&server).licensees.transfer("C-2", "C-1").unwrap();

    mock.assert();
}

#[test]
fn unknown_entity_number_is_refused_before_a_request() {
    let server = MockServer::start();
    let error = client(&server).products.get("").unwrap_err();
    assert!(matches!(error, Error::Validation(_)));
}

#[test]
fn entity_extra_properties_survive_parsing() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/licensee/C-1");
        then.status(200).json_body(json!({
            "infos": {},
            "items": {"item": [{"type": "Licensee", "property": [
                {"name": "number", "value": "C-1"},
                {"name": "customProperty", "value": "customValue"}
            ]}]}
        }));
    });

    let licensee: Licensee = client(&server).licensees.get("C-1").unwrap();
    assert_eq!(
        licensee.extra.get("customProperty"),
        Some(&json!("customValue"))
    );
}

#[test]
fn license_template_prices_stay_exact_strings() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/licensetemplate/LT-1");
        then.status(200).json_body(json!({
            "infos": {},
            "items": {"item": [{"type": "LicenseTemplate", "property": [
                {"name": "number", "value": "LT-1"},
                {"name": "price", "value": "9.90"},
                {"name": "quantity", "value": "5"}
            ]}]}
        }));
    });

    let template: LicenseTemplate = client(&server).license_templates.get("LT-1").unwrap();
    assert_eq!(template.price.as_deref(), Some("9.90"));
    assert_eq!(template.quantity, Some(5));
}

#[test]
fn foreign_gateway_response_is_reported_as_such() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/product");
        then.status(502).body("<html>Bad Gateway</html>");
    });

    let error = client(&server).products.list(None).unwrap_err();
    let api = error.api_error().unwrap();
    assert!(!api.netlicensing_response);
    assert_eq!(api.status_code, 502);
}

#[test]
fn token_credentials_are_masked_in_errors() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/token/T-123");
        then.status(400).json_body(json!({
            "infos": {"info": [{"id": "NotFoundException", "type": "ERROR", "value": "Token not found"}]}
        }));
    });

    let error = client(&server).tokens.get("T-123").unwrap_err();
    assert_eq!(error.api_error().unwrap().path, "token/***");
}

#[test]
fn clone_shares_the_connection_and_configuration() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/product");
        then.status(200)
            .json_body(json!({"infos": {}, "items": {}}));
    });

    let client = client(&server);
    let clone = client.clone();
    clone.products.list(None).unwrap();
    assert_eq!(client.config().base_url, server.base_url());
}

#[test]
fn token_list_parsing_keeps_shop_url_read_only() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/token/T-1");
        then.status(200).json_body(json!({
            "infos": {},
            "items": {"item": [{"type": "Token", "property": [{"name": "number", "value": "T-1"}]}]}
        }));
    });

    let token: Token = client(&server).tokens.get("T-1").unwrap();
    assert_eq!(token.shop_url, None);
}

#[test]
fn a_cut_response_body_does_not_leak_the_token_number() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0u8; 4096]);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nshort")
            .unwrap();
    });
    let client = NetLicensingClient::with_config(Config {
        base_url: format!("http://{address}"),
        api_key: Some("key".into()),
        retries: 0,
        ..Config::default()
    })
    .unwrap();

    let message = client.tokens.get("SECRET-TOKEN").unwrap_err().to_string();
    server.join().unwrap();

    assert!(!message.contains("SECRET-TOKEN"), "{message}");
    assert!(message.contains("GET token/***"), "{message}");
}

#[test]
fn invalid_extra_headers_are_refused_when_the_client_is_built() {
    for (name, value) in [("X Trace", "1"), ("X-Trace", "a\nb")] {
        let result = NetLicensingClient::with_config(Config {
            api_key: Some("key".into()),
            headers: vec![(name.into(), value.into())],
            ..Config::default()
        });
        assert!(
            matches!(result, Err(Error::Validation(_))),
            "{name}: {value:?}"
        );
    }
}
