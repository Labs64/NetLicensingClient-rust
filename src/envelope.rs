//! Parsing of the NetLicensing JSON envelope and of the property lists inside it.

use serde::de::DeserializeOwned;
use serde_json::map::Entry;
use serde_json::{Map, Value};

use crate::error::{Error, Info, Result};

/// Deepest nesting accepted for `<list>`-style items; deeper responses are refused.
const MAX_LIST_DEPTH: usize = 64;

#[derive(Debug, Default)]
pub(crate) struct Envelope {
    pub(crate) infos: Vec<Info>,
    pub(crate) items: Vec<Item>,
    pub(crate) page: PageMeta,
    pub(crate) ttl: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub(crate) kind: Option<String>,
    pub(crate) properties: Map<String, Value>,
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PageMeta {
    pub(crate) page_number: Option<i64>,
    pub(crate) items_number: Option<i64>,
    pub(crate) total_pages: Option<i64>,
    pub(crate) total_items: Option<i64>,
    pub(crate) has_next: bool,
}

pub(crate) fn parse(body: &str) -> Result<Envelope> {
    if body.trim().is_empty() {
        return Ok(Envelope::default());
    }
    let root: Value = serde_json::from_str(body)
        .map_err(|error| Error::InvalidResponse(format!("invalid JSON: {error}")))?;
    let object = root
        .as_object()
        .ok_or_else(|| Error::InvalidResponse("expected a JSON object".into()))?;
    if !object.contains_key("infos") && !object.contains_key("items") {
        return Err(Error::InvalidResponse(
            "not a NetLicensing response envelope".into(),
        ));
    }

    let infos = members(object.get("infos").and_then(|infos| infos.get("info")))
        .into_iter()
        .filter_map(|info| info.as_object())
        .map(|info| Info {
            id: text(info.get("id")),
            kind: text(info.get("type")).map(|kind| kind.to_ascii_uppercase()),
            value: text(info.get("value")),
        })
        .collect();

    let mut page = PageMeta::default();
    let mut items = Vec::new();
    if let Some(list) = object.get("items").and_then(Value::as_object) {
        page = PageMeta {
            page_number: integer(list.get("pagenumber")),
            items_number: integer(list.get("itemsnumber")),
            total_pages: integer(list.get("totalpages")),
            total_items: integer(list.get("totalitems")),
            has_next: boolean(list.get("hasnext")).unwrap_or(false),
        };
        for item in members(list.get("item")) {
            items.push(parse_item(item)?);
        }
    }

    Ok(Envelope {
        infos,
        items,
        page,
        ttl: text(object.get("ttl")),
    })
}

fn parse_item(value: &Value) -> Result<Item> {
    let object = value
        .as_object()
        .ok_or_else(|| Error::InvalidResponse("item is not a JSON object".into()))?;
    Ok(Item {
        kind: text(object.get("type")),
        properties: flatten(object, 0)?,
    })
}

fn flatten(object: &Map<String, Value>, depth: usize) -> Result<Map<String, Value>> {
    if depth > MAX_LIST_DEPTH {
        return Err(Error::InvalidResponse(format!(
            "list elements nested deeper than {MAX_LIST_DEPTH} levels"
        )));
    }
    let mut result = Map::new();
    for property in members(object.get("property")) {
        let Some(property) = property.as_object() else {
            continue;
        };
        let Some(name) = property.get("name").and_then(Value::as_str) else {
            continue;
        };
        result.insert(name.to_string(), cast(property.get("value")));
    }
    for list in members(object.get("list")) {
        let Some(list) = list.as_object() else {
            continue;
        };
        let Some(name) = list.get("name").and_then(Value::as_str) else {
            continue;
        };
        push_list(&mut result, name, flatten(list, depth + 1)?);
    }
    Ok(result)
}

/// Repeated `list` elements of one name become an array of objects.
fn push_list(result: &mut Map<String, Value>, name: &str, child: Map<String, Value>) {
    let child = Value::Object(child);
    match result.entry(name.to_string()) {
        Entry::Occupied(mut entry) => match entry.get_mut() {
            Value::Array(items) => items.push(child),
            value => *value = Value::Array(vec![child]),
        },
        Entry::Vacant(entry) => {
            entry.insert(Value::Array(vec![child]));
        }
    }
}

/// Read an XML envelope (`<netlicensing>` with `infos`, `items` and the `ttl` attribute) into the
/// same shape as a JSON one. Used for signed validation responses.
#[cfg(feature = "signature")]
pub(crate) fn parse_xml(body: &str) -> Result<Envelope> {
    use roxmltree::{Document, ParsingOptions};

    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: 100_000,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(body, options)
        .map_err(|error| Error::InvalidResponse(format!("invalid XML: {error}")))?;
    let root = document.root_element();
    if root.tag_name().name() != "netlicensing" {
        return Err(Error::InvalidResponse(
            "not a NetLicensing response envelope".into(),
        ));
    }

    let mut envelope = Envelope {
        ttl: root.attribute("ttl").map(str::to_string),
        ..Envelope::default()
    };
    for section in root.children().filter(|node| node.is_element()) {
        match section.tag_name().name() {
            "infos" => {
                for info in xml_children(section, "info") {
                    envelope.infos.push(Info {
                        id: info.attribute("id").map(str::to_string),
                        kind: info.attribute("type").map(str::to_ascii_uppercase),
                        value: Some(xml_text(info)),
                    });
                }
            }
            "items" => {
                let attribute = |name| {
                    section
                        .attribute(name)
                        .map(|value| Value::String(value.into()))
                };
                envelope.page = PageMeta {
                    page_number: integer(attribute("pagenumber").as_ref()),
                    items_number: integer(attribute("itemsnumber").as_ref()),
                    total_pages: integer(attribute("totalpages").as_ref()),
                    total_items: integer(attribute("totalitems").as_ref()),
                    has_next: boolean(attribute("hasnext").as_ref()).unwrap_or(false),
                };
                for item in xml_children(section, "item") {
                    envelope.items.push(Item {
                        kind: item.attribute("type").map(str::to_string),
                        properties: flatten_xml(item, 0)?,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(envelope)
}

#[cfg(feature = "signature")]
fn xml_children<'a, 'input: 'a>(
    node: roxmltree::Node<'a, 'input>,
    name: &'a str,
) -> impl Iterator<Item = roxmltree::Node<'a, 'input>> + 'a {
    node.children()
        .filter(move |child| child.is_element() && child.tag_name().name() == name)
}

#[cfg(feature = "signature")]
fn xml_text(node: roxmltree::Node<'_, '_>) -> String {
    node.children().filter_map(|child| child.text()).collect()
}

#[cfg(feature = "signature")]
fn flatten_xml(node: roxmltree::Node<'_, '_>, depth: usize) -> Result<Map<String, Value>> {
    if depth > MAX_LIST_DEPTH {
        return Err(Error::InvalidResponse(format!(
            "list elements nested deeper than {MAX_LIST_DEPTH} levels"
        )));
    }
    let mut result = Map::new();
    for property in xml_children(node, "property") {
        if let Some(name) = property.attribute("name") {
            let value = Value::String(xml_text(property));
            result.insert(name.to_string(), cast(Some(&value)));
        }
    }
    for list in xml_children(node, "list") {
        let Some(name) = list.attribute("name") else {
            continue;
        };
        push_list(&mut result, name, flatten_xml(list, depth + 1)?);
    }
    Ok(result)
}

/// The API sends every property value as a string; booleans and nulls are restored, and JSON
/// objects/arrays inside a property are decoded like the other NetLicensing clients do.
fn cast(value: Option<&Value>) -> Value {
    match value {
        None | Some(Value::Null) => Value::Null,
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            match trimmed {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                "null" => Value::Null,
                _ if trimmed.starts_with('{') || trimmed.starts_with('[') => {
                    serde_json::from_str(trimmed).unwrap_or_else(|_| Value::String(text.clone()))
                }
                _ => Value::String(text.clone()),
            }
        }
        Some(value) => value.clone(),
    }
}

fn members(value: Option<&Value>) -> Vec<&Value> {
    match value {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Null) | None => Vec::new(),
        Some(value) => vec![value],
    }
}

fn text(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

fn integer(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn boolean(value: Option<&Value>) -> Option<bool> {
    match value? {
        Value::Bool(value) => Some(*value),
        Value::String(text) => match text.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" => Some(true),
            "false" | "no" | "0" => Some(false),
            _ => None,
        },
        Value::Number(number) => number.as_i64().map(|value| value != 0),
        _ => None,
    }
}

impl Envelope {
    pub(crate) fn errors(&self) -> impl Iterator<Item = &Info> {
        self.infos.iter().filter(|info| info.is_error())
    }

    pub(crate) fn models<T: DeserializeOwned>(&self, item_type: &str) -> Result<Vec<T>> {
        self.items
            .iter()
            .filter(|item| item.kind.as_deref() == Some(item_type))
            .map(|item| {
                serde_json::from_value(Value::Object(item.properties.clone())).map_err(|error| {
                    Error::InvalidResponse(format!("cannot parse {item_type} item: {error}"))
                })
            })
            .collect()
    }

    pub(crate) fn model<T: DeserializeOwned>(&self, item_type: &str) -> Result<T> {
        self.models(item_type)?.into_iter().next().ok_or_else(|| {
            Error::InvalidResponse(format!(
                "response did not contain an item of type {item_type}"
            ))
        })
    }

    pub(crate) fn first_item(&self, item_type: &str) -> Option<&Item> {
        self.items
            .iter()
            .find(|item| item.kind.as_deref() == Some(item_type))
    }

    pub(crate) fn page<T: DeserializeOwned>(
        &self,
        item_type: &str,
    ) -> Result<crate::models::Page<T>> {
        Ok(crate::models::Page {
            items: self.models(item_type)?,
            page_number: self.page.page_number,
            items_number: self.page.items_number,
            total_pages: self.page.total_pages,
            total_items: self.page.total_items,
            has_next: self.page.has_next,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Default, Deserialize, PartialEq)]
    #[serde(default, rename_all = "camelCase")]
    struct Entity {
        number: Option<String>,
        active: Option<bool>,
        quantity: Option<String>,
    }

    const BODY: &str = r#"{
        "infos": {"info": {"id": "methodIsDeprecated", "type": "warning", "value": "deprecated"}},
        "items": {
            "pagenumber": "1", "itemsnumber": "2", "totalpages": "3", "totalitems": "5", "hasnext": "true",
            "item": [
                {"type": "Entity", "property": [
                    {"name": "number", "value": "E-1"},
                    {"name": "active", "value": "true"},
                    {"name": "quantity", "value": "7"},
                    {"name": "custom", "value": "{\"a\":1}"}
                ], "list": [{"name": "children", "property": [{"name": "number", "value": "C-1"}]}]},
                {"type": "Other", "property": []}
            ]
        },
        "ttl": 3600
    }"#;

    #[test]
    fn parses_infos_items_and_paging() {
        let envelope = parse(BODY).unwrap();
        assert_eq!(envelope.infos.len(), 1);
        assert_eq!(envelope.infos[0].kind.as_deref(), Some("WARNING"));
        assert_eq!(envelope.page.page_number, Some(1));
        assert_eq!(envelope.page.total_items, Some(5));
        assert!(envelope.page.has_next);
        assert_eq!(envelope.ttl.as_deref(), Some("3600"));

        let items: Vec<Entity> = envelope.models("Entity").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0],
            Entity {
                number: Some("E-1".into()),
                active: Some(true),
                quantity: Some("7".into())
            }
        );

        let raw = &envelope.first_item("Entity").unwrap().properties;
        assert_eq!(raw.get("custom"), Some(&serde_json::json!({"a": 1})));
        assert_eq!(
            raw.get("children"),
            Some(&serde_json::json!([{"number": "C-1"}]))
        );
    }

    #[test]
    fn missing_item_is_an_error() {
        let envelope = parse(BODY).unwrap();
        assert!(matches!(
            envelope.model::<Entity>("Missing"),
            Err(Error::InvalidResponse(_))
        ));
    }

    #[cfg(feature = "signature")]
    #[test]
    fn parses_xml_envelopes() {
        let xml = r#"<?xml version="1.0"?><ns2:netlicensing xmlns:ns2="http://netlicensing.labs64.com/schema/context" ttl="2026-12-10T13:05:09.219Z"><ns2:infos><ns2:info id="Note" type="info">hello</ns2:info></ns2:infos><ns2:items pagenumber="0" itemsnumber="1" totalpages="2" totalitems="3" hasnext="true"><ns2:item type="Entity"><ns2:property name="number">E-1</ns2:property><ns2:property name="active">true</ns2:property><ns2:list name="children"><ns2:property name="number">C-1</ns2:property><ns2:list name="grandchildren"><ns2:property name="number">G-1</ns2:property></ns2:list></ns2:list><ns2:list name="children"><ns2:property name="number">C-2</ns2:property></ns2:list></ns2:item></ns2:items></ns2:netlicensing>"#;
        let envelope = parse_xml(xml).unwrap();
        assert_eq!(envelope.ttl.as_deref(), Some("2026-12-10T13:05:09.219Z"));
        assert_eq!(envelope.infos[0].kind.as_deref(), Some("INFO"));
        assert_eq!(envelope.infos[0].value.as_deref(), Some("hello"));
        assert_eq!(envelope.page.total_items, Some(3));
        assert!(envelope.page.has_next);
        let properties = &envelope.first_item("Entity").unwrap().properties;
        assert_eq!(properties["active"], Value::Bool(true));
        assert_eq!(
            properties["children"],
            serde_json::json!([
                {"number": "C-1", "grandchildren": [{"number": "G-1"}]},
                {"number": "C-2"}
            ])
        );
        assert!(parse_xml("<other/>").is_err());
        assert!(parse_xml("<netlicensing").is_err());
    }

    #[test]
    fn deep_nesting_is_refused() {
        let mut item = serde_json::json!({"type": "Entity", "property": []});
        for _ in 0..70 {
            item = serde_json::json!({"name": "l", "list": [item]});
        }
        let body = serde_json::json!({"items": {"item": [{"type": "Entity", "list": [item]}]}});
        assert!(parse(&body.to_string()).is_err());
    }

    #[test]
    fn non_envelope_is_refused() {
        assert!(matches!(
            parse(r#"{"foo": 1}"#),
            Err(Error::InvalidResponse(_))
        ));
        assert!(matches!(parse("not json"), Err(Error::InvalidResponse(_))));
        assert!(parse("").is_ok());
        assert!(parse("[1]").is_err());
        assert!(parse(r#"{"items": {"item": [1]}}"#).is_err());
    }
}
