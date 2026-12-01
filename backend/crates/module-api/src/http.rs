// SPDX-License-Identifier: MIT

//! HTTP helpers shared by core and modules: JSON and query extractors whose
//! rejections are problem documents, and pagination (concept doc
//! `api-conventions`).

use axum::Json;
use axum::extract::{FromRequest, FromRequestParts, Query, Request};
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::ApiError;
use crate::validation::ValidationErrors;

/// Default page size.
pub const DEFAULT_PAGE_SIZE: u32 = 50;
/// Largest allowed page size.
pub const MAX_PAGE_SIZE: u32 = 200;

/// JSON body extractor/responder. Malformed bodies become
/// `422 validation_failed` with `{ "path": "", "code": "invalid_json" }`
/// instead of axum's plain-text rejection.
#[derive(Clone, Copy, Debug, Default)]
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        Json::<T>::from_request(request, state)
            .await
            .map(|Json(value)| Self(value))
            .map_err(|_| ApiError::from(ValidationErrors::single("", "invalid_json")))
    }
}

impl<T: Serialize> IntoResponse for ApiJson<T> {
    fn into_response(self) -> Response {
        Json(self.0).into_response()
    }
}

/// Query string extractor. Malformed queries become
/// `422 validation_failed` with `{ "path": "", "code": "invalid_query" }`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ApiQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| Self(value))
            .map_err(|_| ApiError::from(ValidationErrors::single("", "invalid_query")))
    }
}

/// Pagination query parameters: `?page=1&page_size=50` (`page_size` ≤ 200).
///
/// Usable directly as an extractor; out-of-range values yield
/// `422 validation_failed` with path `page` / `page_size` and code `out_of_range`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageParams {
    /// 1-based page number.
    #[serde(default = "default_page")]
    pub page: u32,
    /// Items per page (1–200).
    #[serde(default = "default_page_size")]
    pub page_size: u32,
}

fn default_page() -> u32 {
    1
}

fn default_page_size() -> u32 {
    DEFAULT_PAGE_SIZE
}

impl Default for PageParams {
    fn default() -> Self {
        Self {
            page: 1,
            page_size: DEFAULT_PAGE_SIZE,
        }
    }
}

impl PageParams {
    /// Checks the ranges.
    ///
    /// # Errors
    /// Validation errors for `page` and/or `page_size`.
    pub fn validated(self) -> Result<Self, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        if self.page < 1 {
            errors.push("page", "out_of_range");
        }
        if !(1..=MAX_PAGE_SIZE).contains(&self.page_size) {
            errors.push("page_size", "out_of_range");
        }
        errors.into_result().map(|()| self)
    }

    /// SQL `OFFSET` for this page.
    #[must_use]
    pub fn offset(&self) -> i64 {
        i64::from(self.page.saturating_sub(1)) * i64::from(self.page_size)
    }

    /// SQL `LIMIT` for this page.
    #[must_use]
    pub fn limit(&self) -> i64 {
        i64::from(self.page_size)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for PageParams {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let ApiQuery(params) = ApiQuery::<PageParams>::from_request_parts(parts, state).await?;
        params.validated().map_err(ApiError::from)
    }
}

/// A page of an unbounded collection: `{ items, page, page_size, total }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct Page<T> {
    /// The items of this page.
    pub items: Vec<T>,
    /// 1-based page number.
    pub page: u32,
    /// Requested page size.
    pub page_size: u32,
    /// Total number of items across all pages.
    pub total: u64,
}

impl<T> Page<T> {
    /// Wraps the items of the page described by `params`.
    #[must_use]
    pub fn new(items: Vec<T>, params: PageParams, total: u64) -> Self {
        Self {
            items,
            page: params.page,
            page_size: params.page_size,
            total,
        }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use serde_json::json;

    use super::*;

    #[rstest]
    #[case(1, 50, true)]
    #[case(1, 200, true)]
    #[case(1, 201, false)]
    #[case(1, 0, false)]
    #[case(0, 50, false)]
    fn page_params_ranges(#[case] page: u32, #[case] page_size: u32, #[case] ok: bool) {
        assert_eq!(PageParams { page, page_size }.validated().is_ok(), ok);
    }

    #[test]
    fn offset_and_limit() {
        let params = PageParams {
            page: 3,
            page_size: 50,
        };
        assert_eq!((params.offset(), params.limit()), (100, 50));
    }

    #[test]
    fn page_serializes_as_documented() {
        let page = Page::new(vec![1, 2], PageParams::default(), 123);
        assert_eq!(
            serde_json::to_value(page).unwrap(),
            json!({ "items": [1, 2], "page": 1, "page_size": 50, "total": 123 })
        );
    }
}
