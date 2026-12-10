//! Generic CRUD resource bound to one API endpoint.

use std::marker::PhantomData;
use std::sync::Arc;

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::client::Inner;
use crate::envelope;
use crate::error::{Error, Result};
use crate::filter::{Filter, ListOptions};
use crate::form::{self, Form};
use crate::models::Page;

/// Everything outside the unreserved characters is percent-encoded.
const PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// A NetLicensing resource endpoint (`product`, `licensee`, ...) with typed CRUD operations.
///
/// Instances are available on the client (`client.products`, `client.licensees`, ...) and are
/// cheap clones of it.
pub struct Resource<T> {
    pub(crate) client: Arc<Inner>,
    pub(crate) endpoint: &'static str,
    pub(crate) item_type: &'static str,
    _model: PhantomData<fn() -> T>,
}

impl<T> Clone for Resource<T> {
    fn clone(&self) -> Self {
        Self {
            client: Arc::clone(&self.client),
            endpoint: self.endpoint,
            item_type: self.item_type,
            _model: PhantomData,
        }
    }
}

impl<T> Resource<T> {
    pub(crate) fn new(client: Arc<Inner>, endpoint: &'static str, item_type: &'static str) -> Self {
        Self {
            client,
            endpoint,
            item_type,
            _model: PhantomData,
        }
    }

    pub fn endpoint(&self) -> &'static str {
        self.endpoint
    }

    pub fn item_type(&self) -> &'static str {
        self.item_type
    }

    pub fn delete(&self, number: &str) -> Result<()> {
        self.delete_with(number, false)
    }

    /// Delete together with all child entities (where NetLicensing supports it).
    pub fn delete_cascade(&self, number: &str) -> Result<()> {
        self.delete_with(number, true)
    }

    fn delete_with(&self, number: &str, force_cascade: bool) -> Result<()> {
        let path = self.item_path(number)?;
        let query = if force_cascade {
            vec![("forceCascade".to_string(), "true".to_string())]
        } else {
            Vec::new()
        };
        self.client
            .send("DELETE", &path, &query, None, None, true)?;
        Ok(())
    }

    pub(crate) fn item_path(&self, number: &str) -> Result<String> {
        Ok(format!("{}/{}", self.endpoint, quote_segment(number)?))
    }
}

impl<T: DeserializeOwned> Resource<T> {
    pub fn get(&self, number: &str) -> Result<T> {
        let path = self.item_path(number)?;
        let body = self.client.send("GET", &path, &[], None, None, true)?;
        envelope::parse(&body)?.model(self.item_type)
    }

    /// One page of resources (the first page when the filter has no `page` key).
    pub fn list(&self, filter: Option<&Filter>) -> Result<Page<T>> {
        self.list_with(filter, &ListOptions::default())
    }

    pub fn list_with(&self, filter: Option<&Filter>, options: &ListOptions) -> Result<Page<T>> {
        let filter = options.merge_into(filter)?;
        let query = match &filter {
            Some(filter) => vec![("filter".to_string(), filter.to_query())],
            None => Vec::new(),
        };
        let body = self
            .client
            .send("GET", self.endpoint, &query, None, None, true)?;
        envelope::parse(&body)?.page(self.item_type)
    }

    /// Walk every page (100 items per page) and return all items.
    pub fn list_all(&self, filter: Option<&Filter>) -> Result<Vec<T>> {
        let mut all = Vec::new();
        let mut page = 0u32;
        loop {
            let options = ListOptions {
                page: Some(page),
                items: Some(100),
                ..ListOptions::default()
            };
            let result = self.list_with(filter, &options)?;
            let empty = result.items.is_empty();
            let has_next = result.has_next;
            all.extend(result.items);
            if empty || !has_next {
                return Ok(all);
            }
            page += 1;
            if page > 10_000 {
                return Err(Error::InvalidResponse(
                    "pagination did not terminate".into(),
                ));
            }
        }
    }
}

impl<T: DeserializeOwned + Serialize> Resource<T> {
    pub fn create(&self, entity: &T) -> Result<T> {
        self.create_form(&form::serialize(entity)?)
    }

    pub fn update(&self, number: &str, entity: &T) -> Result<T> {
        self.update_form(number, &form::serialize(entity)?)
    }

    /// Create from raw form fields, for custom (vendor-defined) properties.
    pub fn create_form(&self, form: &Form) -> Result<T> {
        let body = self
            .client
            .send("POST", self.endpoint, &[], Some(form), None, true)?;
        envelope::parse(&body)?.model(self.item_type)
    }

    /// Update from raw form fields; only the fields present are changed.
    pub fn update_form(&self, number: &str, form: &Form) -> Result<T> {
        let path = self.item_path(number)?;
        let body = self
            .client
            .send("POST", &path, &[], Some(form), None, true)?;
        envelope::parse(&body)?.model(self.item_type)
    }
}

pub(crate) fn quote_segment(value: &str) -> Result<String> {
    if value.trim().is_empty() {
        return Err(Error::Validation(
            "an entity number must not be empty".into(),
        ));
    }
    if value == "." || value == ".." {
        return Err(Error::Validation(
            "an entity number must not be a '.' or '..' path segment".into(),
        ));
    }
    Ok(utf8_percent_encode(value, PATH_SEGMENT).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_segments_are_encoded() {
        assert_eq!(quote_segment("A B/c").unwrap(), "A%20B%2Fc");
        assert_eq!(quote_segment("P-1").unwrap(), "P-1");
    }

    #[test]
    fn empty_and_dot_segments_are_refused() {
        assert!(quote_segment("").is_err());
        assert!(quote_segment("..").is_err());
    }
}
