//! Every endpoint of the OpenAPI spec, called through its service against a local mock server.

use std::time::Duration;

use httpmock::prelude::*;
use netlicensing::constants::{report, token_type};
use netlicensing::{
    Bundle, Config, DiscountAmount, Error, Filter, License, NetLicensingClient, Notification,
    PaymentMethod, Product, ProductDiscount, Transaction,
};
use serde_json::{json, Value};

fn client(server: &MockServer) -> NetLicensingClient {
    NetLicensingClient::with_config(Config {
        base_url: server.base_url(),
        api_key: Some("key".into()),
        retries: 0,
        ..Config::default()
    })
    .unwrap()
}

/// A response envelope with one item of `item_type` and the given properties.
fn item(item_type: &str, properties: &[(&str, &str)]) -> Value {
    let properties: Vec<Value> = properties
        .iter()
        .map(|(name, value)| json!({"name": name, "value": value}))
        .collect();
    json!({"infos": {"info": []}, "items": {"item": [{"type": item_type, "property": properties}]}})
}

#[test]
fn entity_endpoints_follow_the_spec() {
    let server = MockServer::start();
    let cases = [
        ("/productmodule/PM-1", "ProductModule"),
        ("/licensetemplate/LT-1", "LicenseTemplate"),
        ("/license/L-1", "License"),
        ("/transaction/T-1", "Transaction"),
        ("/paymentmethod/PAYPAL", "PaymentMethod"),
        ("/bundle/B-1", "Bundle"),
        ("/notification/N-1", "Notification"),
    ];
    for (path, item_type) in cases {
        let number = path.rsplit('/').next().unwrap();
        server.mock(|when, then| {
            when.method(GET).path(path);
            then.status(200)
                .json_body(item(item_type, &[("number", number)]));
        });
    }

    let client = client(&server);
    assert_eq!(
        client
            .product_modules
            .get("PM-1")
            .unwrap()
            .number
            .as_deref(),
        Some("PM-1")
    );
    assert_eq!(
        client
            .license_templates
            .get("LT-1")
            .unwrap()
            .number
            .as_deref(),
        Some("LT-1")
    );
    assert_eq!(
        client.licenses.get("L-1").unwrap().number.as_deref(),
        Some("L-1")
    );
    assert_eq!(
        client.transactions.get("T-1").unwrap().number.as_deref(),
        Some("T-1")
    );
    assert_eq!(
        client
            .payment_methods
            .get("PAYPAL")
            .unwrap()
            .number
            .as_deref(),
        Some("PAYPAL")
    );
    assert_eq!(
        client.bundles.get("B-1").unwrap().number.as_deref(),
        Some("B-1")
    );
    assert_eq!(
        client.notifications.get("N-1").unwrap().number.as_deref(),
        Some("N-1")
    );
}

#[test]
fn update_sends_only_the_fields_that_are_set() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST).path("/product/P-1").body("name=Renamed");
        then.status(200)
            .json_body(item("Product", &[("number", "P-1"), ("name", "Renamed")]));
    });

    let product = client(&server)
        .products
        .update(
            "P-1",
            &Product {
                name: Some("Renamed".into()),
                ..Product::default()
            },
        )
        .unwrap();

    mock.assert();
    assert_eq!(product.name.as_deref(), Some("Renamed"));
}

#[test]
fn product_discounts_are_sent_as_repeated_fields() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/product")
            .body_includes("discount=100.00%3BEUR%3B10%25")
            .body_includes("discount=50.00%3BEUR%3B5.00");
        then.status(200)
            .json_body(json!({"infos": {}, "items": {"item": [{
                "type": "Product",
                "property": [{"name": "number", "value": "P-1"}],
                "list": [
                    {"name": "discount", "property": [
                        {"name": "totalPrice", "value": "100.00"},
                        {"name": "currency", "value": "EUR"},
                        {"name": "amountPercent", "value": "10"}]},
                    {"name": "discount", "property": [
                        {"name": "totalPrice", "value": "50.00"},
                        {"name": "currency", "value": "EUR"},
                        {"name": "amountFix", "value": "5.00"}]}
                ]
            }]}}));
    });

    let product = client(&server)
        .products
        .create(&Product {
            discounts: Some(vec![
                ProductDiscount {
                    total_price: "100.00".into(),
                    currency: "EUR".into(),
                    amount: DiscountAmount::Percent("10".into()),
                },
                ProductDiscount {
                    total_price: "50.00".into(),
                    currency: "EUR".into(),
                    amount: DiscountAmount::Fix("5.00".into()),
                },
            ]),
            ..Product::default()
        })
        .unwrap();

    mock.assert();
    assert_eq!(product.discounts.unwrap().len(), 2);
}

#[test]
fn deletes_without_cascade() {
    let server = MockServer::start();
    let bundle = server.mock(|when, then| {
        when.method(DELETE)
            .path("/bundle/B-1")
            .query_param_missing("forceCascade");
        then.status(204);
    });
    let token = server.mock(|when, then| {
        when.method(DELETE).path("/token/T-1");
        then.status(204);
    });

    let client = client(&server);
    client.bundles.delete("B-1").unwrap();
    client.tokens.delete("T-1").unwrap();

    bundle.assert();
    token.assert();
}

#[test]
fn creates_and_updates_the_other_entities() {
    let server = MockServer::start();
    let notification = server.mock(|when, then| {
        when.method(POST)
            .path("/notification")
            .body_includes("events=LICENSE_CREATED%2CLICENSEE_CREATED")
            .body_includes("protocol=WEBHOOK");
        then.status(200).json_body(item(
            "Notification",
            &[
                ("number", "N-1"),
                ("events", "LICENSE_CREATED,LICENSEE_CREATED"),
            ],
        ));
    });
    let bundle = server.mock(|when, then| {
        when.method(POST)
            .path("/bundle/B-1")
            .body_includes("licenseTemplateNumbers=T1%2CT2");
        then.status(200).json_body(item(
            "Bundle",
            &[("number", "B-1"), ("licenseTemplateNumbers", "T1,T2")],
        ));
    });
    let transaction = server.mock(|when, then| {
        when.method(POST)
            .path("/transaction")
            .body_includes("source=SHOP")
            .body_includes("status=CLOSED");
        then.status(200).json_body(item(
            "Transaction",
            &[
                ("number", "TR-1"),
                ("datecreated", "2026-12-10T12:00:00.000Z"),
            ],
        ));
    });
    let payment_method = server.mock(|when, then| {
        when.method(POST)
            .path("/paymentmethod/PAYPAL")
            .body("active=false");
        then.status(200).json_body(item(
            "PaymentMethod",
            &[("number", "PAYPAL"), ("active", "false")],
        ));
    });
    let license = server.mock(|when, then| {
        when.method(POST)
            .path("/license")
            .body_includes("licenseeNumber=C-1")
            .body_includes("licenseTemplateNumber=LT-1");
        then.status(200)
            .json_body(item("License", &[("number", "L-1"), ("price", "9.90")]));
    });

    let client = client(&server);
    let created = client
        .notifications
        .create(&Notification {
            name: Some("Hook".into()),
            protocol: Some("WEBHOOK".into()),
            events: Some(vec!["LICENSE_CREATED".into(), "LICENSEE_CREATED".into()]),
            endpoint: Some("https://example.test/hook".into()),
            ..Notification::default()
        })
        .unwrap();
    assert_eq!(created.events.unwrap().len(), 2);
    let updated = client
        .bundles
        .update(
            "B-1",
            &Bundle {
                license_template_numbers: Some(vec!["T1".into(), "T2".into()]),
                ..Bundle::default()
            },
        )
        .unwrap();
    assert_eq!(updated.license_template_numbers.unwrap(), vec!["T1", "T2"]);
    let created = client
        .transactions
        .create(&Transaction {
            source: Some("SHOP".into()),
            status: Some("CLOSED".into()),
            ..Transaction::default()
        })
        .unwrap();
    assert_eq!(
        created.date_created.as_deref(),
        Some("2026-12-10T12:00:00.000Z")
    );
    let updated = client
        .payment_methods
        .update(
            "PAYPAL",
            &PaymentMethod {
                active: Some(false),
                ..PaymentMethod::default()
            },
        )
        .unwrap();
    assert_eq!(updated.active, Some(false));
    let created = client
        .licenses
        .create(&License {
            licensee_number: Some("C-1".into()),
            license_template_number: Some("LT-1".into()),
            ..License::default()
        })
        .unwrap();
    assert_eq!(created.price.as_deref(), Some("9.90"));

    for mock in [notification, bundle, transaction, payment_method, license] {
        mock.assert();
    }
}

#[test]
fn obtains_a_bundle() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/bundle/B-1/obtain")
            .body("licenseeNumber=C-1&transactionNumber=TR-1");
        then.status(200)
            .json_body(json!({"infos": {}, "items": {"item": [
                {"type": "License", "property": [{"name": "number", "value": "L-1"}]},
                {"type": "License", "property": [{"name": "number", "value": "L-2"}]}
            ]}}));
    });

    let licenses = client(&server)
        .bundles
        .obtain("B-1", "C-1", Some("TR-1"))
        .unwrap();

    mock.assert();
    assert_eq!(licenses.len(), 2);
}

#[test]
fn resolves_a_promo_code() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/product/P%201/discount/aaa/resolve")
            .body("cartTotal=100.00");
        then.status(200).json_body(item(
            "LicenseTemplate",
            &[("number", "LT-D"), ("promoCode", "aaa")],
        ));
    });

    let template = client(&server)
        .products
        .resolve_discount("P 1", "aaa", Some("100.00"))
        .unwrap();

    mock.assert();
    assert_eq!(template.promo_code.as_deref(), Some("aaa"));
}

#[test]
fn order_confirmation_is_never_retried() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET)
            .path("/transaction/TR-1/sendorderconfirmation");
        then.status(503);
    });
    let client = NetLicensingClient::with_config(Config {
        base_url: server.base_url(),
        api_key: Some("key".into()),
        retries: 3,
        retry_backoff: Duration::ZERO,
        ..Config::default()
    })
    .unwrap();

    assert!(client.transactions.send_order_confirmation("TR-1").is_err());
    assert_eq!(mock.calls(), 1);
}

#[test]
fn creates_api_key_and_action_tokens() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/token")
            .body_includes("tokenType=ACTION")
            .body_includes("action=licenseeLogin");
        then.status(200).json_body(item(
            "Token",
            &[
                ("number", "T-1"),
                ("customerPortalURL", "https://my.netlicensing.io/#/do/T-1/l"),
                ("vendorNumber", "VDEMO"),
            ],
        ));
    });

    let token = client(&server)
        .tokens
        .create(&netlicensing::Token {
            token_type: Some(token_type::ACTION.into()),
            action: Some("licenseeLogin".into()),
            licensee_number: Some("C-1".into()),
            ..Default::default()
        })
        .unwrap();

    mock.assert();
    assert!(token.customer_portal_url.unwrap().contains("T-1"));
    assert_eq!(token.vendor_number.as_deref(), Some("VDEMO"));
}

#[test]
fn reads_reference_data() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/utility/countries");
        then.status(200)
            .json_body(json!({"infos": {}, "items": {"item": [
                {"type": "Country", "property": [
                    {"name": "code", "value": "DE"}, {"name": "name", "value": "Germany"},
                    {"name": "vatPercent", "value": "19"}, {"name": "isEu", "value": "true"}]}
            ]}}));
    });
    server.mock(|when, then| {
        when.method(GET).path("/utility/licenseTypes");
        then.status(200)
            .json_body(item("LicenseType", &[("name", "FEATURE")]));
    });
    server.mock(|when, then| {
        when.method(GET).path("/utility/licensingModels");
        then.status(200).json_body(item(
            "LicensingModelProperties",
            &[("name", "Subscription")],
        ));
    });

    let client = client(&server);
    let countries = client.utility.list_countries().unwrap();
    assert_eq!(countries[0].code.as_deref(), Some("DE"));
    assert_eq!(countries[0].is_eu, Some(true));
    assert_eq!(
        client.utility.list_license_types().unwrap(),
        vec!["FEATURE"]
    );
    assert_eq!(
        client.utility.list_licensing_models().unwrap(),
        vec!["Subscription"]
    );
}

#[test]
fn renders_the_pricing_table_as_html() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET)
            .path("/licensingmodel/PricingTable/render")
            .query_param("productModuleNumber", "PM-1")
            .header("accept", "text/html");
        then.status(200)
            .header("content-type", "text/html")
            .body("<table></table>");
    });

    let html = client(&server)
        .licensing_models
        .render_pricing_table("PM-1")
        .unwrap();

    mock.assert();
    assert_eq!(html, "<table></table>");
}

#[test]
fn html_errors_have_no_error_id() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/licensingmodel/PricingTable/render");
        then.status(400)
            .header("content-type", "text/html")
            .body("<html>wrong licensing model</html>");
    });

    let error = client(&server)
        .licensing_models
        .render_pricing_table("PM-1")
        .unwrap_err();
    assert_eq!(error.status_code(), Some(400));
    assert_eq!(error.error_id(), None);
}

#[test]
fn reads_a_report() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET)
            .path("/reporting/requests-day")
            .query_param("filter", "start=2026-12-01;end=2026-12-10");
        then.status(200).json_body(json!({"infos": {}, "items": {"item": [{
            "type": "Chart",
            "property": [],
            "list": [
                {"name": "Properties", "property": [{"name": "unit", "value": "day"}]},
                {"name": "RequestsPerDay", "property": [{"name": "data", "value": "[[1764547200000,3]]"}]},
                {"name": "ValidationsPerDay", "property": [{"name": "data", "value": "[]"}]}
            ]
        }]}}));
    });

    let chart = client(&server)
        .reporting
        .get(
            report::REQUESTS_DAY,
            Some(
                &Filter::new()
                    .with("start", "2026-12-01")
                    .with("end", "2026-12-10"),
            ),
        )
        .unwrap();

    mock.assert();
    assert_eq!(chart.properties["unit"], "day");
    assert_eq!(chart.series.len(), 2);
    assert_eq!(chart.series("RequestsPerDay").unwrap().data[0][1], 3);
    assert!(chart.series("ValidationsPerDay").unwrap().data.is_empty());
}

#[test]
fn list_all_walks_every_page() {
    let server = MockServer::start();
    let first = server.mock(|when, then| {
        when.method(GET)
            .path("/licensee")
            .query_param("filter", "page=0;items=100");
        then.status(200).json_body(json!({"infos": {}, "items": {
            "pagenumber": "0", "hasnext": "true",
            "item": [{"type": "Licensee", "property": [{"name": "number", "value": "C-1"}]}]}}));
    });
    let second = server.mock(|when, then| {
        when.method(GET)
            .path("/licensee")
            .query_param("filter", "page=1;items=100");
        then.status(200).json_body(json!({"infos": {}, "items": {
            "pagenumber": "1", "hasnext": "false",
            "item": [{"type": "Licensee", "property": [{"name": "number", "value": "C-2"}]}]}}));
    });

    let all = client(&server).licensees.list_all(None).unwrap();

    first.assert();
    second.assert();
    assert_eq!(all.len(), 2);
}

#[test]
fn errors_are_typed_by_status() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/product/AUTH");
        then.status(401).json_body(json!({"infos": {"info": [
            {"id": "AuthenticationException", "type": "ERROR", "value": "Bad credentials"}]}}));
    });
    server.mock(|when, then| {
        when.method(GET).path("/product/PAY");
        then.status(402).json_body(json!({"infos": {"info": []}}));
    });

    let client = client(&server);
    let error = client.products.get("AUTH").unwrap_err();
    assert!(matches!(error, Error::Auth(_)));
    assert_eq!(error.infos()[0].value.as_deref(), Some("Bad credentials"));
    let error = client.products.get("PAY").unwrap_err();
    assert!(matches!(error, Error::PaymentRequired(_)));
    assert_eq!(error.api_error().unwrap().message, "Payment Required");
}

#[test]
fn network_failures_and_timeouts_are_reported() {
    // Nothing listens on this port.
    let client = NetLicensingClient::with_config(Config {
        base_url: "http://127.0.0.1:9".into(),
        api_key: Some("key".into()),
        retries: 0,
        ..Config::default()
    })
    .unwrap();
    assert!(matches!(client.products.list(None), Err(Error::Network(_))));

    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/product");
        then.status(200)
            .delay(Duration::from_millis(500))
            .json_body(json!({}));
    });
    let client = NetLicensingClient::with_config(Config {
        base_url: server.base_url(),
        api_key: Some("key".into()),
        timeout: Duration::from_millis(100),
        retries: 0,
        ..Config::default()
    })
    .unwrap();
    assert!(matches!(client.products.list(None), Err(Error::Timeout(_))));
}

#[test]
fn unreadable_success_responses_are_invalid() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET).path("/product/P-1");
        then.status(200).body("not json");
    });
    server.mock(|when, then| {
        when.method(GET).path("/product/P-2");
        then.status(200)
            .json_body(json!({"infos": {}, "items": {"item": []}}));
    });

    let client = client(&server);
    assert!(matches!(
        client.products.get("P-1"),
        Err(Error::InvalidResponse(_))
    ));
    assert!(matches!(
        client.products.get("P-2"),
        Err(Error::InvalidResponse(_))
    ));
}

#[test]
fn vendor_credentials_and_extra_headers_are_sent() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(GET)
            .path("/product")
            .header("authorization", "Basic ZGVtbzpkZW1v")
            .header("x-trace", "1")
            .header_matches("user-agent", "^NetLicensing/Rust ");
        then.status(200)
            .json_body(json!({"infos": {}, "items": {}}));
    });
    let client = NetLicensingClient::with_config(Config {
        base_url: server.base_url(),
        username: Some("demo".into()),
        password: Some("demo".into()),
        headers: vec![("x-trace".into(), "1".into())],
        ..Config::default()
    })
    .unwrap();

    client.products.list(None).unwrap();
    mock.assert();
    let debug = format!("{client:?}");
    assert!(debug.contains(r#"password: Some("***")"#), "{debug}");
}

#[test]
fn writes_are_retried_only_when_the_connection_failed() {
    // Nothing listens on this port: the request never reached a server, so even a write retries.
    let client = NetLicensingClient::with_config(Config {
        base_url: "http://127.0.0.1:9".into(),
        api_key: Some("key".into()),
        retries: 2,
        retry_backoff: Duration::from_millis(1),
        ..Config::default()
    })
    .unwrap();
    let error = client.products.create(&Product::default()).unwrap_err();
    assert!(matches!(error, Error::Network(_)), "{error:?}");

    let server = MockServer::start();
    let write = server.mock(|when, then| {
        when.method(POST).path("/product");
        then.status(503);
    });
    let client = NetLicensingClient::with_config(Config {
        base_url: server.base_url(),
        api_key: Some("key".into()),
        retries: 2,
        retry_backoff: Duration::ZERO,
        ..Config::default()
    })
    .unwrap();
    assert_eq!(
        client
            .products
            .create(&Product::default())
            .unwrap_err()
            .status_code(),
        Some(503)
    );
    assert_eq!(write.calls(), 1);
}
