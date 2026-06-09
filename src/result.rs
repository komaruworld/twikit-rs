//! Paginated timeline results.

use std::fmt;
use std::sync::Arc;

use futures_util::future::BoxFuture;

type PageFetcher<T> =
    Arc<dyn Fn(String) -> BoxFuture<'static, crate::Result<Timeline<T>>> + Send + Sync>;

/// A page of results with cursor metadata.
pub struct Timeline<T> {
    /// Current page items.
    pub items: Vec<T>,
    /// Cursor for the next page.
    pub next_cursor: Option<String>,
    /// Cursor for the previous page.
    pub previous_cursor: Option<String>,
    /// Raw response JSON.
    pub raw: serde_json::Value,
    fetch_next: Option<PageFetcher<T>>,
    fetch_previous: Option<PageFetcher<T>>,
}

impl<T> Timeline<T> {
    /// Create a new page.
    pub fn new(
        items: Vec<T>,
        next_cursor: Option<String>,
        previous_cursor: Option<String>,
        raw: serde_json::Value,
    ) -> Self {
        Self {
            items,
            next_cursor,
            previous_cursor,
            raw,
            fetch_next: None,
            fetch_previous: None,
        }
    }

    /// Attach callbacks used by `next` and `previous`.
    pub(crate) fn with_page_fetchers(
        mut self,
        fetch_next: Option<PageFetcher<T>>,
        fetch_previous: Option<PageFetcher<T>>,
    ) -> Self {
        self.fetch_next = fetch_next;
        self.fetch_previous = fetch_previous;
        self
    }

    /// Returns true when there are no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Number of items in the page.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Python parity empty constructor.
    pub fn empty(raw: serde_json::Value) -> Self {
        Self::new(Vec::new(), None, None, raw)
    }

    /// Fetch the next page if a next cursor and page callback are available.
    pub async fn next(&self) -> crate::Result<Self> {
        let Some(cursor) = self.next_cursor.clone() else {
            return Ok(Self::empty(serde_json::Value::Null));
        };
        let Some(fetch) = self.fetch_next.clone() else {
            return Ok(Self::empty(serde_json::Value::Null));
        };
        fetch(cursor).await
    }

    /// Fetch the previous page if a previous cursor and page callback are available.
    pub async fn previous(&self) -> crate::Result<Self> {
        let Some(cursor) = self.previous_cursor.clone() else {
            return Ok(Self::empty(serde_json::Value::Null));
        };
        let Some(fetch) = self.fetch_previous.clone() else {
            return Ok(Self::empty(serde_json::Value::Null));
        };
        fetch(cursor).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::FutureExt;
    use httpmock::prelude::*;
    use serde_json::json;

    #[tokio::test]
    async fn next_and_previous_fetch_pages_by_cursor() {
        let server = MockServer::start();
        let next = server.mock(|when, then| {
            when.method(GET)
                .path("/timeline")
                .query_param("cursor", "next-1");
            then.status(200)
                .json_body(json!({"items": [2], "next": "next-2", "previous": "prev-2"}));
        });
        let previous = server.mock(|when, then| {
            when.method(GET)
                .path("/timeline")
                .query_param("cursor", "prev-1");
            then.status(200)
                .json_body(json!({"items": [0], "next": "next-0", "previous": "prev-0"}));
        });

        let fetch = {
            let url = format!("{}/timeline", server.base_url());
            Arc::new(move |cursor: String| {
                let url = url.clone();
                async move {
                    let raw: serde_json::Value = reqwest::get(format!("{url}?cursor={cursor}"))
                        .await
                        .map_err(|e| crate::Error::Cookie(e.to_string()))?
                        .json()
                        .await
                        .map_err(|e| crate::Error::Cookie(e.to_string()))?;
                    let items = raw
                        .get("items")
                        .and_then(serde_json::Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(serde_json::Value::as_i64)
                        .collect();
                    Ok(Timeline::new(
                        items,
                        raw.get("next")
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned),
                        raw.get("previous")
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned),
                        raw,
                    ))
                }
                .boxed()
            })
        };
        let timeline = Timeline::new(
            vec![1],
            Some("next-1".into()),
            Some("prev-1".into()),
            serde_json::Value::Null,
        )
        .with_page_fetchers(Some(fetch.clone()), Some(fetch));

        let next_page = timeline.next().await.unwrap();
        let previous_page = timeline.previous().await.unwrap();

        assert_eq!(next_page.items, vec![2]);
        assert_eq!(next_page.next_cursor.as_deref(), Some("next-2"));
        assert_eq!(previous_page.items, vec![0]);
        assert_eq!(previous_page.previous_cursor.as_deref(), Some("prev-0"));
        next.assert();
        previous.assert();
    }
}

impl<T: fmt::Debug> fmt::Debug for Timeline<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Timeline")
            .field("items", &self.items)
            .field("next_cursor", &self.next_cursor)
            .field("previous_cursor", &self.previous_cursor)
            .field("raw", &self.raw)
            .finish_non_exhaustive()
    }
}

impl<T: Clone> Clone for Timeline<T> {
    fn clone(&self) -> Self {
        Self {
            items: self.items.clone(),
            next_cursor: self.next_cursor.clone(),
            previous_cursor: self.previous_cursor.clone(),
            raw: self.raw.clone(),
            fetch_next: self.fetch_next.clone(),
            fetch_previous: self.fetch_previous.clone(),
        }
    }
}

impl<T> IntoIterator for Timeline<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}

/// Python parity `Result` page type.
#[derive(Debug, Clone)]
pub struct Result<T>(pub Timeline<T>);

impl<T> Result<T> {
    /// Empty result.
    pub fn empty() -> Self {
        Self(Timeline::new(
            Vec::new(),
            None,
            None,
            serde_json::Value::Null,
        ))
    }

    /// Next page.
    pub async fn next(&self) -> crate::Result<Self> {
        self.0.next().await.map(Self)
    }

    /// Previous page.
    pub async fn previous(&self) -> crate::Result<Self> {
        self.0.previous().await.map(Self)
    }
}
