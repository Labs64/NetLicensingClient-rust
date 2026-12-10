//! List filters and paging options.

/// A `filter` query parameter: `;`-separated `key=value` pairs.
///
/// ```
/// use netlicensing::Filter;
/// let filter = Filter::new().with("active", true).with("productNumber", "P-1");
/// assert_eq!(filter.to_query(), "active=true;productNumber=P-1");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pairs: Vec<(String, String)>,
}

impl Filter {
    /// An empty filter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add `key=value`, replacing an earlier value for the same key.
    pub fn with(mut self, key: impl Into<String>, value: impl ToString) -> Self {
        self.set(key, value);
        self
    }

    /// Set `key=value`, replacing an earlier value for the same key.
    pub fn set(&mut self, key: impl Into<String>, value: impl ToString) {
        let key = key.into();
        self.pairs.retain(|(existing, _)| existing != &key);
        self.pairs.push((key, value.to_string()));
    }

    /// The value of the `filter` query parameter.
    pub fn to_query(&self) -> String {
        self.pairs
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(";")
    }
}

impl From<&[(&str, &str)]> for Filter {
    fn from(pairs: &[(&str, &str)]) -> Self {
        pairs.iter().fold(Filter::new(), |filter, (key, value)| {
            filter.with(*key, value)
        })
    }
}

/// Paging and sorting for [`crate::Resource::list_with`]. `page` is 0-based, `items` is the page size.
#[derive(Debug, Clone, Default)]
pub struct ListOptions {
    /// 0-based page index.
    pub page: Option<u32>,
    /// Items per page, at most 100.
    pub items: Option<u32>,
    /// Property to sort by, for example `number`.
    pub sort_order: Option<String>,
    /// `ASC` or `DESC`.
    pub sort_direction: Option<String>,
}

impl ListOptions {
    pub(crate) fn merge_into(
        &self,
        filter: Option<&Filter>,
    ) -> crate::error::Result<Option<Filter>> {
        let mut merged = filter.cloned().unwrap_or_default();
        if let Some(page) = self.page {
            merged.set("page", page);
        }
        if let Some(items) = self.items {
            merged.set("items", items);
        }
        if let Some(sort_order) = &self.sort_order {
            merged.set("sortorder", sort_order);
        }
        if let Some(direction) = &self.sort_direction {
            let direction = direction.to_ascii_uppercase();
            if direction != "ASC" && direction != "DESC" {
                return Err(crate::error::Error::Validation(
                    "sort_direction must be ASC or DESC".into(),
                ));
            }
            merged.set("sortdirection", direction);
        }
        Ok((!merged.pairs.is_empty()).then_some(merged))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_replaces_values() {
        let filter = Filter::new().with("active", true).with("active", false);
        assert_eq!(filter.to_query(), "active=false");
    }

    #[test]
    fn options_override_filter_keys() {
        let filter = Filter::new().with("page", 7).with("active", true);
        let options = ListOptions {
            page: Some(0),
            items: Some(100),
            ..Default::default()
        };
        assert_eq!(
            options
                .merge_into(Some(&filter))
                .unwrap()
                .unwrap()
                .to_query(),
            "active=true;page=0;items=100"
        );
    }

    #[test]
    fn bad_sort_direction_is_refused() {
        let options = ListOptions {
            sort_direction: Some("sideways".into()),
            ..Default::default()
        };
        assert!(options.merge_into(None).is_err());
    }
}
