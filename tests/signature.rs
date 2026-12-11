//! Signed and offline validation, checked against responses signed by NetLicensing.
//!
//! `validation-2020.xml` is the signed file of the Java and Kotlin clients' tests;
//! `validation-2026.xml` was returned by the live API for an API key with a private key that was
//! generated for the test and deleted afterwards. Only the public keys are kept.
#![cfg(feature = "signature")]

use httpmock::prelude::*;
use netlicensing::{
    validate_offline, Config, Error, NetLicensingClient, PublicKey, ValidationParameters,
};

const XML_2020: &str = include_str!("fixtures/validation-2020.xml");
const KEY_2020: &str = include_str!("fixtures/validation-2020.pem");
const XML_2026: &str = include_str!("fixtures/validation-2026.xml");
const KEY_2026: &str = include_str!("fixtures/validation-2026.pem");
const OTHER_KEY: &str = include_str!("fixtures/other-key.pem");

fn signature_error(result: netlicensing::Result<netlicensing::ValidationResult>) -> String {
    match result {
        Err(Error::Signature(message)) => message,
        other => panic!("expected a signature error, got {other:?}"),
    }
}

#[test]
fn netlicensing_signatures_verify() {
    let result = validate_offline(XML_2020, KEY_2020).unwrap();
    assert!(result.is_valid());
    assert_eq!(result.ttl.as_deref(), Some("2020-12-28T22:53:06.681Z"));
    let module = result.by_product_module("Msb-DEMO").unwrap();
    assert_eq!(module.licensing_model.as_deref(), Some("Subscription"));
    assert_eq!(
        module.extra.get_str("expires").as_deref(),
        Some("2021-04-21T20:15:45.694Z")
    );
    assert_eq!(result.signed_xml.as_deref(), Some(XML_2020));

    let result = validate_offline(XML_2026, KEY_2026).unwrap();
    assert!(result.is_valid());
    assert_eq!(
        result
            .licensee
            .and_then(|licensee| licensee.number)
            .as_deref(),
        Some("RS-CHECK-9A0CF1-L")
    );
}

#[test]
fn another_key_is_refused() {
    let message = signature_error(validate_offline(XML_2020, OTHER_KEY));
    assert!(message.contains("does not match"), "{message}");
    signature_error(validate_offline(XML_2026, KEY_2020));
}

#[test]
fn changed_content_is_refused() {
    let changed = XML_2020.replace(
        r#"<ns2:property name="valid">true</ns2:property>"#,
        r#"<ns2:property name="valid">false</ns2:property>"#,
    );
    assert_ne!(changed, XML_2020);
    let message = signature_error(validate_offline(&changed, KEY_2020));
    assert!(message.contains("digest mismatch"), "{message}");

    let changed_ttl = XML_2020.replace("2020-12-28T22:53:06.681Z", "2099-12-28T22:53:06.681Z");
    signature_error(validate_offline(&changed_ttl, KEY_2020));
}

#[test]
fn changed_signed_info_is_refused() {
    let changed = XML_2020.replace(
        "ICC1F7ZKeQoayrzn1iGtw7Zt96s=",
        "AAC1F7ZKeQoayrzn1iGtw7Zt96s=",
    );
    let message = signature_error(validate_offline(&changed, KEY_2020));
    assert!(message.contains("does not match"), "{message}");
}

#[test]
fn unsigned_responses_are_refused() {
    let start = XML_2020.find("<Signature>").unwrap();
    let end = XML_2020.find("</Signature>").unwrap() + "</Signature>".len();
    let unsigned = format!("{}{}", &XML_2020[..start], &XML_2020[end..]);
    let message = signature_error(validate_offline(&unsigned, KEY_2020));
    assert!(message.contains("not signed"), "{message}");
}

#[test]
fn comments_are_not_signed_and_never_reach_the_result() {
    // Comments are outside the signed data (URI=""), so adding one keeps the signature valid; the
    // result is read from the canonical signed bytes, where the comment does not exist.
    let commented = XML_2020.replace(
        r#"<ns2:property name="valid">true</ns2:property>"#,
        r#"<ns2:property name="valid">tr<!-- injected -->ue</ns2:property>"#,
    );
    let result = validate_offline(&commented, KEY_2020).unwrap();
    assert!(result.is_valid());
}

#[test]
fn wrapped_and_moved_signatures_are_refused() {
    let signature_start = XML_2020.find("<Signature>").unwrap();
    let signature_end = XML_2020.find("</Signature>").unwrap() + "</Signature>".len();
    let signature = &XML_2020[signature_start..signature_end];

    let twice = XML_2020.replace("<ns2:infos/>", &format!("<ns2:infos/>{signature}"));
    assert!(signature_error(validate_offline(&twice, KEY_2020)).contains("more than one"));

    let without = format!(
        "{}{}",
        &XML_2020[..signature_start],
        &XML_2020[signature_end..]
    );
    let moved = without.replace(
        "<ns2:infos/>",
        &format!("<ns2:infos>{signature}</ns2:infos>"),
    );
    assert!(signature_error(validate_offline(&moved, KEY_2020)).contains("direct child"));
}

#[test]
fn unsupported_algorithms_are_refused() {
    let hmac = XML_2020.replace(
        "http://www.w3.org/2000/09/xmldsig#rsa-sha1",
        "http://www.w3.org/2000/09/xmldsig#hmac-sha1",
    );
    assert!(signature_error(validate_offline(&hmac, KEY_2020)).contains("unsupported signature"));

    let xpath = XML_2020.replace(
        r#"<Transform Algorithm="http://www.w3.org/2000/09/xmldsig#enveloped-signature"/>"#,
        r#"<Transform Algorithm="http://www.w3.org/TR/1999/REC-xpath-19991116"/>"#,
    );
    assert!(signature_error(validate_offline(&xpath, KEY_2020)).contains("unsupported transforms"));

    let other_uri = XML_2020.replace(r#"<Reference URI="">"#, r##"<Reference URI="#x">"##);
    assert!(signature_error(validate_offline(&other_uri, KEY_2020)).contains("URI"));
}

#[test]
fn doctypes_are_refused() {
    let with_doctype = XML_2020.replace(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<?xml version="1.0"?><!DOCTYPE x [<!ENTITY e SYSTEM "file:///etc/passwd">]>"#,
    );
    assert!(signature_error(validate_offline(&with_doctype, KEY_2020)).contains("cannot read"));
}

#[test]
fn bad_public_keys_are_refused() {
    assert!(matches!(
        validate_offline(XML_2020, "not a key"),
        Err(Error::Validation(_))
    ));
    assert!(PublicKey::from_pem(KEY_2020).is_ok());
    // The base64 body alone is accepted too.
    let body: String = KEY_2020
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect();
    assert!(PublicKey::from_pem(&body).is_ok());
}

fn signing_client(server: &MockServer, public_key: &str) -> NetLicensingClient {
    NetLicensingClient::with_config(Config {
        base_url: server.base_url(),
        api_key: Some("key".into()),
        public_key: Some(public_key.into()),
        retries: 0,
        ..Config::default()
    })
    .unwrap()
}

#[test]
fn online_validation_checks_the_signature() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/licensee/RS-CHECK-9A0CF1-L/validate")
            .header("accept", "application/xml")
            .body_includes("forOfflineUse=true");
        then.status(200)
            .header("content-type", "application/xml")
            .body(XML_2026);
    });

    let result = signing_client(&server, KEY_2026)
        .validate(
            "RS-CHECK-9A0CF1-L",
            &ValidationParameters {
                for_offline_use: Some(true),
                ..ValidationParameters::new()
            },
        )
        .unwrap();

    mock.assert();
    assert!(result.is_valid());
    // The stored response validates offline later.
    let stored = result.signed_xml.unwrap();
    assert!(validate_offline(&stored, KEY_2026).unwrap().is_valid());
}

#[test]
fn online_validation_fails_closed_without_a_signature() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(POST).path("/licensee/C-1/validate");
        then.status(200)
            .header("content-type", "application/xml")
            .body(r#"<?xml version="1.0"?><ns2:netlicensing xmlns:ns2="http://netlicensing.labs64.com/schema/context"><ns2:infos/><ns2:items><ns2:item type="ProductModuleValidation"><ns2:property name="valid">true</ns2:property></ns2:item></ns2:items></ns2:netlicensing>"#);
    });

    let error = signing_client(&server, KEY_2026)
        .validate("C-1", &ValidationParameters::new())
        .unwrap_err();
    assert!(matches!(error, Error::Signature(_)), "{error:?}");
}

#[test]
fn xml_errors_are_api_errors() {
    let server = MockServer::start();
    server.mock(|when, then| {
        when.method(POST).path("/licensee/C-1/validate");
        then.status(400)
            .header("content-type", "application/xml")
            .body(r#"<?xml version="1.0"?><ns2:netlicensing xmlns:ns2="http://netlicensing.labs64.com/schema/context"><ns2:infos><ns2:info id="NotFoundException" type="error">Requested licensee does not exist.</ns2:info></ns2:infos></ns2:netlicensing>"#);
    });

    let error = signing_client(&server, KEY_2026)
        .validate("C-1", &ValidationParameters::new())
        .unwrap_err();
    assert!(error.is_not_found());
    assert_eq!(
        error.api_error().unwrap().message,
        "Requested licensee does not exist."
    );
}

#[test]
fn public_key_needs_an_api_key() {
    let error = NetLicensingClient::with_config(Config {
        username: Some("demo".into()),
        password: Some("demo".into()),
        public_key: Some(KEY_2026.into()),
        ..Config::default()
    })
    .unwrap_err();
    assert!(matches!(error, Error::Validation(_)));

    let error = NetLicensingClient::with_config(Config {
        api_key: Some("key".into()),
        public_key: Some("-----BEGIN PRIVATE KEY-----\nMIIE\n-----END PRIVATE KEY-----".into()),
        ..Config::default()
    })
    .unwrap_err();
    assert!(matches!(error, Error::Validation(_)));
}

#[test]
fn deeply_nested_input_is_refused_without_overflowing_the_stack() {
    let nested = format!("{}{}", "<a>".repeat(30_000), "</a>".repeat(30_000));
    let xml = format!(
        r#"<r><Signature xmlns="http://www.w3.org/2000/09/xmldsig#"><SignedInfo><CanonicalizationMethod Algorithm="http://www.w3.org/TR/2001/REC-xml-c14n-20010315"/>{nested}</SignedInfo><SignatureValue>AA==</SignatureValue></Signature></r>"#
    );
    let message = signature_error(validate_offline(&xml, KEY_2020));
    assert!(message.contains("nested deeper"), "{message}");
}
