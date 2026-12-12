//! The list of response-only fields shared by all NetLicensing clients
//! (tests/fixtures/read-only-fields.json).

use httpmock::prelude::*;
use netlicensing::{Config, NetLicensingClient};
use serde_json::{json, Value};

/// Reads the entity from a mock server, sends it back and returns the form body.
fn round_trip(entity_type: &str, case: &Value) -> Vec<String> {
    let mut properties = vec![
        json!({"name": "number", "value": "X1"}),
        json!({"name": "myCustom", "value": "keep"}),
    ];
    for part in ["required", "readOnly", "sent"] {
        for (name, value) in case[part].as_object().unwrap() {
            properties.push(json!({"name": name, "value": value}));
        }
    }
    let response = json!({"infos": {"info": []},
        "items": {"item": [{"type": entity_type, "property": properties}]}});

    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(GET);
        then.status(200).json_body(response.clone());
    });
    // the request body is captured by the matcher of the POST mock
    let sent = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let seen = sent.clone();
    server.mock(|when, then| {
        when.method(POST).is_true(move |request| {
            *seen.lock().unwrap() = String::from_utf8_lossy(request.body_ref()).into_owned();
            true
        });
        then.status(200).json_body(response.clone());
    });

    let client = NetLicensingClient::with_config(Config {
        base_url: server.base_url(),
        api_key: Some("key".into()),
        retries: 0,
        ..Config::default()
    })
    .unwrap();

    macro_rules! update {
        ($service:ident) => {{
            let entity = client.$service.get("X1").unwrap();
            client.$service.update("X1", &entity).unwrap();
        }};
    }
    match entity_type {
        "Product" => update!(products),
        "ProductModule" => update!(product_modules),
        "LicenseTemplate" => update!(license_templates),
        "Licensee" => update!(licensees),
        "License" => update!(licenses),
        "Transaction" => update!(transactions),
        "Bundle" => update!(bundles),
        "Token" => {
            let token = client.tokens.get("X1").unwrap();
            client.tokens.create(&token).unwrap();
        }
        other => panic!("unknown type {other}"),
    }

    let body = sent.lock().unwrap().clone();
    body.split('&')
        .map(|pair| pair.split('=').next().unwrap().to_string())
        .collect()
}

#[test]
fn response_only_fields_are_not_sent_back() {
    let fields: Value =
        serde_json::from_str(include_str!("fixtures/read-only-fields.json")).unwrap();
    let mut wrong = Vec::new();
    for (entity_type, case) in fields.as_object().unwrap() {
        if entity_type == "_comment" {
            continue;
        }
        let keys = round_trip(entity_type, case);
        let has = |name: &String| keys.contains(name);
        for name in case["readOnly"].as_object().unwrap().keys() {
            if has(name) {
                wrong.push(format!("{entity_type}: {name} is sent"));
            }
        }
        for name in case["sent"].as_object().unwrap().keys() {
            if !has(name) {
                wrong.push(format!("{entity_type}: {name} is not sent"));
            }
        }
        assert!(has(&"myCustom".to_string()), "{entity_type}: {keys:?}");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
