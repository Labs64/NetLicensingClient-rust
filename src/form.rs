//! `application/x-www-form-urlencoded` serialization of entity structs.

use serde::Serialize;
use serde_json::Value;

use crate::error::{Error, Result};

/// Ordered form fields. Repeated keys are allowed (the API reads some fields as lists).
pub type Form = Vec<(String, String)>;

/// Serialize an entity for a create/update request.
///
/// `None` fields are skipped, booleans become `true`/`false`, numbers their decimal text, arrays
/// become repeated keys (an empty array one empty value) and nested objects are sent as JSON.
pub(crate) fn serialize<T: Serialize>(value: &T) -> Result<Form> {
    let value = serde_json::to_value(value)
        .map_err(|error| Error::Validation(format!("cannot serialize entity: {error}")))?;
    let object = value
        .as_object()
        .ok_or_else(|| Error::Validation("entity must serialize to a JSON object".into()))?;

    let mut form = Form::new();
    for (key, value) in object {
        match value {
            Value::Null => {}
            // An empty list is sent as one empty value: NetLicensing reads it as "remove all".
            Value::Array(items) if items.is_empty() => form.push((key.clone(), String::new())),
            Value::Array(items) => {
                for item in items {
                    form.push((key.clone(), scalar(item)));
                }
            }
            value => form.push((key.clone(), scalar(value))),
        }
    }
    Ok(form)
}

fn scalar(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        Value::Array(items) => items.iter().map(scalar).collect::<Vec<_>>().join(","),
        Value::Object(_) => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Sample {
        active: Option<bool>,
        name: Option<String>,
        aliases: Option<Vec<String>>,
        missing: Option<String>,
        quantity: Option<i64>,
    }

    #[test]
    fn serializes_typed_values_and_skips_none() {
        let sample = Sample {
            active: Some(true),
            name: Some("P-1".into()),
            aliases: None,
            missing: None,
            quantity: Some(3),
        };
        assert_eq!(
            serialize(&sample).unwrap(),
            vec![
                ("active".to_string(), "true".to_string()),
                ("name".to_string(), "P-1".to_string()),
                ("quantity".to_string(), "3".to_string()),
            ]
        );
    }

    #[test]
    fn arrays_become_repeated_keys() {
        let sample = Sample {
            active: None,
            name: None,
            aliases: Some(vec!["a".into(), "b".into()]),
            missing: None,
            quantity: None,
        };
        assert_eq!(
            serialize(&sample).unwrap(),
            vec![
                ("aliases".to_string(), "a".to_string()),
                ("aliases".to_string(), "b".to_string())
            ]
        );
    }
}
