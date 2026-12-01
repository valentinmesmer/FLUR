// SPDX-License-Identifier: MIT

//! Validation errors with JSON paths (concept docs `api-conventions` and
//! `module-config`, rule C4).
//!
//! Validation never produces display text. Each problem is a `(path, code)`
//! pair: `path` locates the offending value in the submitted JSON
//! (`tasks[2].key`), `code` is a stable machine-readable reason (`duplicate`).
//! The frontend maps the path to a form field or YAML line and translates the
//! code.

use std::borrow::Cow;
use std::fmt;

use serde::Serialize;
use utoipa::ToSchema;

/// A location inside a JSON document, rendered like `tasks[2].key`.
///
/// Built fluently; the root path renders as the empty string.
///
/// ```
/// use flur_module_api::validation::JsonPath;
///
/// let path = JsonPath::root().key("tasks").index(2).key("key");
/// assert_eq!(path.to_string(), "tasks[2].key");
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct JsonPath(String);

impl JsonPath {
    /// The document root (renders as the empty string).
    #[must_use]
    pub fn root() -> Self {
        Self(String::new())
    }

    /// Appends an object key (`.key`, or just `key` at the root).
    #[must_use]
    pub fn key(mut self, key: &str) -> Self {
        if !self.0.is_empty() {
            self.0.push('.');
        }
        self.0.push_str(key);
        self
    }

    /// Appends an array index (`[2]`).
    #[must_use]
    pub fn index(mut self, index: usize) -> Self {
        self.0.push('[');
        self.0.push_str(&index.to_string());
        self.0.push(']');
        self
    }

    /// The rendered path.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for JsonPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<JsonPath> for String {
    fn from(path: JsonPath) -> Self {
        path.0
    }
}

/// One validation problem: where (`path`) and why (`code`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct FieldError {
    /// JSON path of the offending value, e.g. `tasks[2].key`. Empty for the document root.
    pub path: String,
    /// Stable machine-readable reason, e.g. `duplicate`, `unknown_field`, `secret_missing`.
    pub code: String,
}

/// A collection of [`FieldError`]s; converts into a `422 validation_failed` problem.
///
/// ```
/// use flur_module_api::validation::{JsonPath, ValidationErrors};
///
/// let mut errors = ValidationErrors::new();
/// errors.push(JsonPath::root().key("tasks").index(3).key("key"), "duplicate");
/// assert!(errors.clone().into_result().is_err());
/// assert_eq!(errors.errors()[0].path, "tasks[3].key");
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, thiserror::Error)]
#[error("validation failed with {} error(s)", .0.len())]
pub struct ValidationErrors(Vec<FieldError>);

impl ValidationErrors {
    /// An empty collection.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A collection with exactly one error.
    #[must_use]
    pub fn single(path: impl Into<String>, code: impl Into<Cow<'static, str>>) -> Self {
        let mut errors = Self::new();
        errors.push(path, code);
        errors
    }

    /// Adds an error.
    pub fn push(&mut self, path: impl Into<String>, code: impl Into<Cow<'static, str>>) {
        self.0.push(FieldError {
            path: path.into(),
            code: code.into().into_owned(),
        });
    }

    /// Moves all errors of `other` into `self`, prefixing their paths with `prefix`.
    pub fn extend_at(&mut self, prefix: &JsonPath, other: ValidationErrors) {
        for error in other.0 {
            let path = if prefix.as_str().is_empty() {
                error.path
            } else if error.path.is_empty() {
                prefix.to_string()
            } else if error.path.starts_with('[') {
                format!("{prefix}{}", error.path)
            } else {
                format!("{prefix}.{}", error.path)
            };
            self.0.push(FieldError {
                path,
                code: error.code,
            });
        }
    }

    /// `true` when no error has been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Number of recorded errors.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// The recorded errors in insertion order.
    #[must_use]
    pub fn errors(&self) -> &[FieldError] {
        &self.0
    }

    /// `Ok(())` when empty, otherwise `Err(self)`; use at the end of a validation function.
    ///
    /// # Errors
    /// Returns `self` when at least one error was recorded.
    pub fn into_result(self) -> Result<(), Self> {
        if self.is_empty() { Ok(()) } else { Err(self) }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case(JsonPath::root(), "")]
    #[case(JsonPath::root().key("station"), "station")]
    #[case(JsonPath::root().key("station").key("global_id"), "station.global_id")]
    #[case(JsonPath::root().key("tasks").index(2).key("key"), "tasks[2].key")]
    #[case(JsonPath::root().index(0), "[0]")]
    #[case(JsonPath::root().key("a").index(1).index(2), "a[1][2]")]
    fn renders_json_paths(#[case] path: JsonPath, #[case] expected: &str) {
        assert_eq!(path.to_string(), expected);
    }

    #[test]
    fn empty_is_ok_and_non_empty_is_err() {
        assert!(ValidationErrors::new().into_result().is_ok());
        let err = ValidationErrors::single("a", "required")
            .into_result()
            .unwrap_err();
        assert_eq!(err.len(), 1);
    }

    #[test]
    fn extend_at_prefixes_paths() {
        let mut inner = ValidationErrors::new();
        inner.push("key", "duplicate");
        inner.push("", "invalid");
        inner.push("[1]", "bad");
        let mut outer = ValidationErrors::new();
        outer.extend_at(&JsonPath::root().key("tasks").index(3), inner);
        let paths: Vec<_> = outer.errors().iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["tasks[3].key", "tasks[3]", "tasks[3][1]"]);
    }
}
