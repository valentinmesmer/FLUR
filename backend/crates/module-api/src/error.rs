// SPDX-License-Identifier: MIT

//! API errors as RFC 7807 problem documents (concept doc `api-conventions`).
//!
//! Handlers return `Result<T, ApiError>`. An [`ApiError`] renders as
//! `application/problem+json`:
//!
//! ```json
//! {
//!   "type": "about:blank",
//!   "title": "Conflict",
//!   "status": 409,
//!   "code": "room_occupied",
//!   "detail": "Room is occupied until 2026-12-31.",
//!   "meta": { "room_id": "…" }
//! }
//! ```
//!
//! * `code` is stable and documented by the owner of the error; the frontend
//!   translates it. `detail` is an English developer message, never shown to users.
//! * Core codes are listed in [`codes`]. Module codes are prefixed with the
//!   module type (`mvg_stop_locked`); modules define them through
//!   [`ModuleError`].
//! * Optional members are always present and `null` when absent.

use std::borrow::Cow;

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::authz::AuthzError;
use crate::validation::ValidationErrors;

/// Content type of problem documents.
pub const PROBLEM_CONTENT_TYPE: &str = "application/problem+json";

/// Stable core error codes.
pub mod codes {
    /// 401 – no or invalid credentials.
    pub const UNAUTHENTICATED: &str = "unauthenticated";
    /// 403 – authenticated but not allowed.
    pub const FORBIDDEN: &str = "forbidden";
    /// 404 – unknown or foreign (other tenant) object.
    pub const NOT_FOUND: &str = "not_found";
    /// 422 – request failed validation; see `meta.errors`.
    pub const VALIDATION_FAILED: &str = "validation_failed";
    /// 409 – state conflict.
    pub const CONFLICT: &str = "conflict";
    /// 429 – rate limit exceeded.
    pub const RATE_LIMITED: &str = "rate_limited";
    /// 502 – an external service is unavailable and no cached value exists.
    pub const INTEGRATION_UNAVAILABLE: &str = "integration_unavailable";
    /// 404 – the module instance is disabled.
    pub const INSTANCE_DISABLED: &str = "instance_disabled";
    /// 404 – the module type is disabled platform-wide.
    pub const MODULE_TYPE_DISABLED: &str = "module_type_disabled";
    /// 500 – unexpected server error (details are only logged).
    pub const INTERNAL_ERROR: &str = "internal_error";
}

/// The JSON body of a problem response. Also the OpenAPI schema of every error.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct Problem {
    /// Always `about:blank`.
    #[serde(rename = "type")]
    #[schema(rename = "type", example = "about:blank")]
    pub type_: String,
    /// HTTP reason phrase of `status`.
    pub title: String,
    /// HTTP status code.
    pub status: u16,
    /// Stable machine-readable error code.
    pub code: String,
    /// English developer message; never shown to end users.
    pub detail: Option<String>,
    /// Structured extra data for the client (shape depends on `code`).
    #[schema(value_type = Option<Object>)]
    pub meta: Option<Value>,
}

/// An error that renders as an RFC 7807 problem response.
///
/// Create it with the constructors for core codes ([`ApiError::forbidden`], …)
/// or convert a module error via [`ModuleError`]. Unexpected failures go
/// through [`ApiError::internal`], which logs the cause and returns a generic
/// 500 without leaking it.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{status} {code}")]
pub struct ApiError {
    status: StatusCode,
    code: Cow<'static, str>,
    detail: Option<String>,
    meta: Option<Value>,
}

impl ApiError {
    /// Builds an error from its parts. Prefer the specific constructors.
    #[must_use]
    pub fn new(status: StatusCode, code: impl Into<Cow<'static, str>>) -> Self {
        Self {
            status,
            code: code.into(),
            detail: None,
            meta: None,
        }
    }

    /// Adds the English developer message.
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Adds structured data for the client.
    #[must_use]
    pub fn with_meta(mut self, meta: Value) -> Self {
        self.meta = Some(meta);
        self
    }

    /// 401 `unauthenticated`.
    #[must_use]
    pub fn unauthenticated() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, codes::UNAUTHENTICATED)
    }

    /// 403 `forbidden`.
    #[must_use]
    pub fn forbidden() -> Self {
        Self::new(StatusCode::FORBIDDEN, codes::FORBIDDEN)
    }

    /// 404 `not_found`.
    #[must_use]
    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, codes::NOT_FOUND)
    }

    /// 422 `validation_failed` with `meta.errors = [{path, code}]`.
    #[must_use]
    pub fn validation_failed(errors: &ValidationErrors) -> Self {
        let list: Vec<Value> = errors
            .errors()
            .iter()
            .map(|e| json!({ "path": e.path, "code": e.code }))
            .collect();
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, codes::VALIDATION_FAILED)
            .with_meta(json!({ "errors": list }))
    }

    /// 409 with a specific code (`room_occupied`, …) – a state conflict.
    #[must_use]
    pub fn conflict(code: impl Into<Cow<'static, str>>) -> Self {
        Self::new(StatusCode::CONFLICT, code)
    }

    /// 429 `rate_limited`.
    #[must_use]
    pub fn rate_limited() -> Self {
        Self::new(StatusCode::TOO_MANY_REQUESTS, codes::RATE_LIMITED)
    }

    /// 502 `integration_unavailable`.
    #[must_use]
    pub fn integration_unavailable() -> Self {
        Self::new(StatusCode::BAD_GATEWAY, codes::INTEGRATION_UNAVAILABLE)
    }

    /// 404 `instance_disabled`.
    #[must_use]
    pub fn instance_disabled() -> Self {
        Self::new(StatusCode::NOT_FOUND, codes::INSTANCE_DISABLED)
    }

    /// 404 `module_type_disabled`.
    #[must_use]
    pub fn module_type_disabled() -> Self {
        Self::new(StatusCode::NOT_FOUND, codes::MODULE_TYPE_DISABLED)
    }

    /// 500 `internal_error`. The `cause` is logged at `error` level and never
    /// sent to the client.
    #[must_use]
    pub fn internal(cause: &(impl std::fmt::Display + ?Sized)) -> Self {
        tracing::error!(error = %cause, "internal error");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, codes::INTERNAL_ERROR)
    }

    /// HTTP status.
    #[must_use]
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// Stable error code.
    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Developer message, if any.
    #[must_use]
    pub fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }

    /// Structured client data, if any.
    #[must_use]
    pub fn meta(&self) -> Option<&Value> {
        self.meta.as_ref()
    }

    /// The problem document of this error.
    #[must_use]
    pub fn problem(&self) -> Problem {
        Problem {
            type_: "about:blank".to_owned(),
            title: self.status.canonical_reason().unwrap_or("Error").to_owned(),
            status: self.status.as_u16(),
            code: self.code.clone().into_owned(),
            detail: self.detail.clone(),
            meta: self.meta.clone(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = serde_json::to_vec(&self.problem())
            .unwrap_or_else(|_| br#"{"type":"about:blank","title":"Internal Server Error","status":500,"code":"internal_error","detail":null,"meta":null}"#.to_vec());
        let mut response = (self.status, body).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(PROBLEM_CONTENT_TYPE),
        );
        response
    }
}

impl From<ValidationErrors> for ApiError {
    fn from(errors: ValidationErrors) -> Self {
        Self::validation_failed(&errors)
    }
}

impl From<AuthzError> for ApiError {
    fn from(_: AuthzError) -> Self {
        Self::forbidden()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::RowNotFound => Self::not_found(),
            other => Self::internal(&other),
        }
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        Self::internal(&format!("{error:#}"))
    }
}

/// Error type of a module: maps to a problem with a module-prefixed code.
///
/// Every module defines one error enum and implements this trait. The code
/// must start with `"<MODULE_TYPE>_"` (checked in debug builds and by
/// [`ModuleError::assert_code_prefix`] in the module's tests).
///
/// ```
/// use axum::http::StatusCode;
/// use flur_module_api::{ApiError, ModuleError};
///
/// #[derive(Debug, thiserror::Error)]
/// enum MvgError {
///     #[error("period is locked")]
///     StopLocked,
/// }
///
/// impl ModuleError for MvgError {
///     const MODULE_TYPE: &'static str = "mvg";
///     fn code(&self) -> &'static str { "mvg_stop_locked" }
///     fn status(&self) -> StatusCode { StatusCode::CONFLICT }
/// }
///
/// let api: ApiError = MvgError::StopLocked.into();
/// assert_eq!(api.code(), "mvg_stop_locked");
/// assert_eq!(api.status(), StatusCode::CONFLICT);
/// ```
pub trait ModuleError: std::error::Error + Send + Sync + 'static {
    /// The module type this error belongs to (`"mvg"`).
    const MODULE_TYPE: &'static str;

    /// Stable error code, prefixed with the module type.
    fn code(&self) -> &'static str;

    /// HTTP status of the problem.
    fn status(&self) -> StatusCode;

    /// Optional structured data for the client.
    fn meta(&self) -> Option<Value> {
        None
    }

    /// Panics unless [`code`](Self::code) starts with `"<MODULE_TYPE>_"`.
    /// Call it for every variant in the module's tests.
    fn assert_code_prefix(&self) {
        let prefix = format!("{}_", Self::MODULE_TYPE);
        assert!(
            self.code().starts_with(&prefix),
            "module error code `{}` must start with `{prefix}`",
            self.code()
        );
    }
}

impl<E: ModuleError> From<E> for ApiError {
    fn from(error: E) -> Self {
        debug_assert!(
            error.code().starts_with(&format!("{}_", E::MODULE_TYPE)),
            "module error code `{}` must start with `{}_`",
            error.code(),
            E::MODULE_TYPE
        );
        let mut api = ApiError::new(error.status(), error.code()).with_detail(error.to_string());
        if let Some(meta) = error.meta() {
            api = api.with_meta(meta);
        }
        api
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use rstest::rstest;

    use super::*;

    async fn render(error: ApiError) -> (StatusCode, String, Value) {
        let response = error.into_response();
        let status = response.status();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            content_type,
            serde_json::from_slice(&bytes).unwrap(),
        )
    }

    #[tokio::test]
    async fn renders_the_documented_example() {
        let error = ApiError::conflict("room_occupied")
            .with_detail("Room is occupied until 2026-12-31.")
            .with_meta(json!({ "room_id": "r1" }));
        let (status, content_type, body) = render(error).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(content_type, "application/problem+json");
        assert_eq!(
            body,
            json!({
                "type": "about:blank",
                "title": "Conflict",
                "status": 409,
                "code": "room_occupied",
                "detail": "Room is occupied until 2026-12-31.",
                "meta": { "room_id": "r1" }
            })
        );
    }

    #[tokio::test]
    async fn absent_members_are_null_not_omitted() {
        let (_, _, body) = render(ApiError::forbidden()).await;
        assert_eq!(body["detail"], Value::Null);
        assert_eq!(body["meta"], Value::Null);
        assert!(body.as_object().unwrap().contains_key("detail"));
    }

    #[rstest]
    #[case(ApiError::unauthenticated(), 401, "unauthenticated")]
    #[case(ApiError::forbidden(), 403, "forbidden")]
    #[case(ApiError::not_found(), 404, "not_found")]
    #[case(ApiError::conflict("conflict"), 409, "conflict")]
    #[case(ApiError::rate_limited(), 429, "rate_limited")]
    #[case(ApiError::integration_unavailable(), 502, "integration_unavailable")]
    #[case(ApiError::instance_disabled(), 404, "instance_disabled")]
    #[case(ApiError::module_type_disabled(), 404, "module_type_disabled")]
    #[case(ApiError::internal("boom"), 500, "internal_error")]
    fn core_codes_map_to_documented_statuses(
        #[case] error: ApiError,
        #[case] status: u16,
        #[case] code: &str,
    ) {
        assert_eq!(error.status().as_u16(), status);
        assert_eq!(error.code(), code);
    }

    #[tokio::test]
    async fn validation_errors_become_422_with_paths() {
        let mut errors = ValidationErrors::new();
        errors.push("tasks[2].key", "duplicate");
        errors.push("taks", "unknown_field");
        let (status, _, body) = render(errors.into()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["code"], "validation_failed");
        assert_eq!(body["title"], "Unprocessable Entity");
        assert_eq!(
            body["meta"]["errors"],
            json!([
                { "path": "tasks[2].key", "code": "duplicate" },
                { "path": "taks", "code": "unknown_field" }
            ])
        );
    }

    #[tokio::test]
    async fn internal_errors_do_not_leak_the_cause() {
        let (status, _, body) = render(ApiError::internal("password=hunter2")).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!body.to_string().contains("hunter2"));
    }

    #[test]
    fn authz_error_is_forbidden() {
        let api: ApiError = AuthzError::Forbidden.into();
        assert_eq!(api.code(), "forbidden");
    }

    #[derive(Debug, thiserror::Error)]
    enum DemoError {
        #[error("locked")]
        Locked,
        #[error("bad prefix")]
        BadPrefix,
    }

    impl ModuleError for DemoError {
        const MODULE_TYPE: &'static str = "demo";
        fn code(&self) -> &'static str {
            match self {
                Self::Locked => "demo_locked",
                Self::BadPrefix => "other_locked",
            }
        }
        fn status(&self) -> StatusCode {
            StatusCode::CONFLICT
        }
        fn meta(&self) -> Option<Value> {
            Some(json!({ "k": 1 }))
        }
    }

    #[test]
    fn module_errors_convert_with_code_detail_and_meta() {
        let api: ApiError = DemoError::Locked.into();
        assert_eq!(api.code(), "demo_locked");
        assert_eq!(api.detail(), Some("locked"));
        assert_eq!(api.meta(), Some(&json!({ "k": 1 })));
        DemoError::Locked.assert_code_prefix();
    }

    #[test]
    #[should_panic(expected = "must start with `demo_`")]
    fn module_error_prefix_is_enforced() {
        DemoError::BadPrefix.assert_code_prefix();
    }
}
