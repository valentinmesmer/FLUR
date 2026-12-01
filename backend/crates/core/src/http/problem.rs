// SPDX-License-Identifier: MIT

//! Problem JSON responses (RFC 7807) for conditions raised by the router itself.
//!
//! [`ApiError`] implements `IntoResponse` (in `flur-module-api`); this module
//! adds the fallbacks so that even unknown routes and wrong methods answer
//! with a problem document instead of an empty body.

use axum::response::{IntoResponse, Response};
use flur_module_api::ApiError;

pub use flur_module_api::{PROBLEM_CONTENT_TYPE, Problem, codes};

/// Fallback for unknown paths: `404 not_found`.
pub async fn not_found() -> Response {
    ApiError::not_found()
        .with_detail("no such route")
        .into_response()
}

/// Fallback for known paths with an unsupported method: `405 method_not_allowed`.
pub async fn method_not_allowed() -> Response {
    ApiError::new(
        axum::http::StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
    )
    .into_response()
}
