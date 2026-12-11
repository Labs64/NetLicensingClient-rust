//! Generic CRUD resource bound to one API endpoint.

use std::marker::PhantomData;
use std::sync::Arc;

use crate::client::Inner;
use crate::entity::{CascadeDelete, Create, Delete, Entity, Update};
use crate::envelope;
use crate::error::{Error, Result};
use crate::filter::{Filter, ListOptions};
use crate::form::{self, Form};
use crate::models::Page;
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};

/// Everything outside the unreserved characters is percent-encoded.
const PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// The operations of one entity endpoint (`client.products`, `client.licensees`, ...).
///
/// Which operations exist depends on the entity; see [`crate::entity`]. A `Resource` shares the
/// client's connection and is cheap to clone.
pub struct Resource<T> {
    pub(crate) client: Arc<Inner>,
    _model: PhantomData<fn() -> T>,
}

impl<T> Clone for Resource<T> {
    fn clone(&self) -> Self {
        Self {
            client: Arc::clone(&self.client),
            _model: PhantomData,
        }
    }
}

impl<T> std::fmt::Debug for Resource<T>
where
    T: Entity,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resource")
            .field("endpoint", &T::ENDPOINT)
            .finish()
    }
}

impl<T: Entity> Resource<T> {
    pub(crate) fn new(client: Arc<Inner>) -> Self {
        Self {
            client,
            _model: PhantomData,
        }
    }

    pub(crate) fn item_path(&self, number: &str) -> Result<String> {
        Ok(format!("{}/{}", T::ENDPOINT, quote_segment(number)?))
    }

    /// Get one entity by its number.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] (HTTP 400, `NotFoundException`) when it does not exist.
    pub fn get(&self, number: &str) -> Result<T> {
        let path = self.item_path(number)?;
        let body = self.client.send("GET", &path, &[], None, None, true)?;
        envelope::parse(&body)?.model(T::ITEM_TYPE)
    }

    /// One page of entities; without a `page` key in the filter, the first page.
    ///
    /// # Errors
    ///
    /// See [`Resource::list_with`].
    pub fn list(&self, filter: Option<&Filter>) -> Result<Page<T>> {
        self.list_with(filter, &ListOptions::default())
    }

    /// One page of entities, with paging and sorting.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for a `sort_direction` other than `ASC` or `DESC`.
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn list_with(&self, filter: Option<&Filter>, options: &ListOptions) -> Result<Page<T>> {
        let filter = options.merge_into(filter)?;
        let query = match &filter {
            Some(filter) => vec![("filter".to_string(), filter.to_query())],
            None => Vec::new(),
        };
        let body = self
            .client
            .send("GET", T::ENDPOINT, &query, None, None, true)?;
        envelope::parse(&body)?.page(T::ITEM_TYPE)
    }

    /// Every entity on every page, 100 per request.
    ///
    /// # Errors
    ///
    /// As [`Resource::list_with`]; also [`Error::InvalidResponse`] when the paging does not end.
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

impl<T: Create> Resource<T> {
    /// Create an entity from the fields that are set, and return it as stored.
    ///
    /// # Errors
    ///
    /// As [`Resource::create_form`]; also [`Error::Validation`] when the entity cannot be encoded
    /// as a form.
    pub fn create(&self, entity: &T) -> Result<T> {
        self.create_form(&form::serialize(entity)?)
    }

    /// Create an entity from raw form fields.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when the API refuses the fields.
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn create_form(&self, form: &Form) -> Result<T> {
        let body = self
            .client
            .send("POST", T::ENDPOINT, &[], Some(form), None, true)?;
        envelope::parse(&body)?.model(T::ITEM_TYPE)
    }
}

impl<T: Update> Resource<T> {
    /// Update an entity: only the fields that are set are sent, the others keep their value.
    ///
    /// # Errors
    ///
    /// As [`Resource::update_form`]; also [`Error::Validation`] when the entity cannot be encoded
    /// as a form.
    pub fn update(&self, number: &str, entity: &T) -> Result<T> {
        self.update_form(number, &form::serialize(entity)?)
    }

    /// Update an entity from raw form fields.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for an empty number, [`Error::NotFound`] when the entity does not exist.
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn update_form(&self, number: &str, form: &Form) -> Result<T> {
        let path = self.item_path(number)?;
        let body = self
            .client
            .send("POST", &path, &[], Some(form), None, true)?;
        envelope::parse(&body)?.model(T::ITEM_TYPE)
    }
}

impl<T: Delete> Resource<T> {
    /// Delete an entity. It fails while other entities refer to it; see `delete_cascade`.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for an empty number, [`Error::NotFound`] when the entity does not exist,
    /// [`Error::Api`] while other entities refer to it.
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn delete(&self, number: &str) -> Result<()> {
        self.delete_with(number, false)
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
}

impl<T: CascadeDelete> Resource<T> {
    /// Delete an entity together with everything below it (`forceCascade=true`).
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for an empty number, [`Error::NotFound`] when the entity does not exist.
    /// [`Error::Auth`], [`Error::RateLimited`], [`Error::Api`], [`Error::Network`] or [`Error::Timeout`]
    /// when the request fails, [`Error::InvalidResponse`] when the answer cannot be read.
    pub fn delete_cascade(&self, number: &str) -> Result<()> {
        self.delete_with(number, true)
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
