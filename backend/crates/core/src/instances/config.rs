// SPDX-License-Identifier: MIT

//! The configuration pipeline (concept doc `module-config`, rules C1, C4, C7, C8):
//!
//! ```text
//! stored JSON + version ─► migrate_config ─► typed config for the module
//! submitted JSON ─► structural (schema walk: paths) ─► deserialize ─► Module::validate
//! ```
//!
//! The structural step walks the module's JSON Schema and reports **precise
//! paths** (`tasks[3].every`, not just the top-level field) for unknown
//! fields, missing required fields, wrong types and values outside an enum.
//! Deserialization into the typed config and the module's semantic validation
//! follow only for a structurally sound document, so one submission reports all
//! structural problems at once.

use flur_module_api::{ApiError, JsonPath, ModuleDescriptor, ValidationCtx, ValidationErrors};
use serde_json::Value;

/// Migrates a stored config to the module's current version (rule C7).
///
/// # Errors
/// Internal error if the stored version is newer than the module or the
/// module's migration fails.
pub fn migrate(
    descriptor: &ModuleDescriptor,
    stored_version: i32,
    config: Value,
) -> Result<Value, ApiError> {
    let stored = u32::try_from(stored_version).unwrap_or(0);
    let current = descriptor.config_version();
    if stored == current {
        return Ok(config);
    }
    if stored > current || stored == 0 {
        return Err(ApiError::internal(&format!(
            "instance of `{}` has config version {stored}, the module is at {current}",
            descriptor.module_type()
        )));
    }
    descriptor
        .migrate_config(stored, config)
        .map_err(|e| ApiError::internal(&format!("config migration failed: {e:#}")))
}

/// Structural, then semantic validation of a submitted config.
///
/// # Errors
/// `422 validation_failed` with the paths of all problems; internal errors
/// from the semantic step (database).
pub async fn validate(
    descriptor: &ModuleDescriptor,
    config: &Value,
    ctx: &ValidationCtx,
) -> Result<(), ApiError> {
    let structural = structural_errors(descriptor.config_schema(), config);
    if !structural.is_empty() {
        return Err(ApiError::from(structural));
    }
    descriptor
        .validate(config, ctx)
        .await
        .map_err(ApiError::from)
}

/// Walks `config` against the draft-07 `schema` of a module config.
#[must_use]
pub fn structural_errors(schema: &Value, config: &Value) -> ValidationErrors {
    let mut errors = ValidationErrors::new();
    Walker { root: schema }.walk(schema, config, &JsonPath::root(), &mut errors, 0);
    errors
}

struct Walker<'a> {
    root: &'a Value,
}

const MAX_DEPTH: usize = 32;

impl Walker<'_> {
    fn resolve<'s>(&'s self, schema: &'s Value) -> &'s Value {
        let mut current = schema;
        for _ in 0..MAX_DEPTH {
            let Some(target) = current.get("$ref").and_then(Value::as_str) else {
                return current;
            };
            let Some(pointer) = target.strip_prefix('#') else {
                return current;
            };
            match self.root.pointer(pointer) {
                Some(next) => current = next,
                None => return current,
            }
        }
        current
    }

    fn walk(
        &self,
        schema: &Value,
        value: &Value,
        path: &JsonPath,
        errors: &mut ValidationErrors,
        depth: usize,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        let schema = self.resolve(schema);
        let before = errors.len();

        // Combinators: `allOf` (schemars wraps a `$ref` that carries a description)
        // always applies; `anyOf`/`oneOf` is followed only for `Option<T>`
        // (one non-null branch) because the branch is otherwise ambiguous.
        if let Some(all) = schema.get("allOf").and_then(Value::as_array) {
            for branch in all {
                self.walk(branch, value, path, errors, depth + 1);
            }
        }
        for key in ["anyOf", "oneOf"] {
            if let Some(branches) = schema.get(key).and_then(Value::as_array) {
                let non_null: Vec<&Value> = branches
                    .iter()
                    .filter(|b| self.resolve(b).get("type") != Some(&Value::String("null".into())))
                    .collect();
                if value.is_null() {
                    return;
                }
                if let [only] = non_null.as_slice() {
                    self.walk(only, value, path, errors, depth + 1);
                }
                return;
            }
        }
        if errors.len() > before {
            return;
        }

        if let Some(allowed) = schema.get("enum").and_then(Value::as_array)
            && !allowed.contains(value)
        {
            errors.push(path.as_str(), "invalid_value");
            return;
        }
        if let Some(expected) = schema.get("const")
            && expected != value
        {
            errors.push(path.as_str(), "invalid_value");
            return;
        }

        if let Some(kinds) = type_names(schema)
            && !kinds.iter().any(|kind| matches_type(kind, value))
        {
            errors.push(path.as_str(), "invalid_type");
            return;
        }

        match value {
            Value::Object(map) => self.walk_object(schema, map, path, errors, depth),
            Value::Array(items) => {
                if let Some(item_schema) = schema.get("items").filter(|s| s.is_object()) {
                    for (index, item) in items.iter().enumerate() {
                        self.walk(
                            item_schema,
                            item,
                            &path.clone().index(index),
                            errors,
                            depth + 1,
                        );
                    }
                }
            }
            _ => {}
        }
    }

    fn walk_object(
        &self,
        schema: &Value,
        map: &serde_json::Map<String, Value>,
        path: &JsonPath,
        errors: &mut ValidationErrors,
        depth: usize,
    ) {
        let properties = schema.get("properties").and_then(Value::as_object);
        let closed = schema.get("additionalProperties") == Some(&Value::Bool(false));
        let additional = schema.get("additionalProperties").filter(|s| s.is_object());

        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for name in required.iter().filter_map(Value::as_str) {
                if !map.contains_key(name) {
                    errors.push(path.clone().key(name).as_str(), "required");
                }
            }
        }
        for (key, inner) in map {
            let inner_path = path.clone().key(key);
            match properties.and_then(|p| p.get(key)) {
                Some(property) => self.walk(property, inner, &inner_path, errors, depth + 1),
                None if closed => errors.push(inner_path.as_str(), "unknown_field"),
                None => {
                    if let Some(additional) = additional {
                        self.walk(additional, inner, &inner_path, errors, depth + 1);
                    }
                }
            }
        }
    }
}

fn type_names(schema: &Value) -> Option<Vec<&str>> {
    match schema.get("type")? {
        Value::String(kind) => Some(vec![kind.as_str()]),
        Value::Array(kinds) => Some(kinds.iter().filter_map(Value::as_str).collect()),
        _ => None,
    }
}

fn matches_type(kind: &str, value: &Value) -> bool {
    match kind {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use serde_json::json;

    use super::*;

    fn schema() -> Value {
        json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "type": "object",
            "additionalProperties": false,
            "required": ["station"],
            "properties": {
                "station": { "$ref": "#/definitions/Station" },
                "max_departures": { "type": "integer" },
                "kind": { "type": "string", "enum": ["a", "b"] },
                "note": { "type": ["string", "null"] },
                "tasks": { "type": "array", "items": { "$ref": "#/definitions/Task" } },
                "wrapped": { "description": "x", "allOf": [{ "$ref": "#/definitions/Station" }] },
                "maybe": { "anyOf": [{ "$ref": "#/definitions/Station" }, { "type": "null" }] }
            },
            "definitions": {
                "Station": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["global_id"],
                    "properties": { "global_id": { "type": "string" } }
                },
                "Task": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["key"],
                    "properties": { "key": { "type": "string" } }
                }
            }
        })
    }

    fn errors(config: &Value) -> Vec<(String, String)> {
        structural_errors(&schema(), config)
            .errors()
            .iter()
            .map(|e| (e.path.clone(), e.code.clone()))
            .collect()
    }

    fn pair(path: &str, code: &str) -> Vec<(String, String)> {
        vec![(path.to_owned(), code.to_owned())]
    }

    #[test]
    fn a_valid_document_has_no_errors() {
        let config = json!({
            "station": { "global_id": "x" }, "max_departures": 4, "kind": "a",
            "note": null, "tasks": [{ "key": "a" }], "maybe": null,
            "wrapped": { "global_id": "y" }
        });
        assert!(errors(&config).is_empty());
    }

    #[rstest]
    #[case(json!({ "station": { "global_id": "x" }, "taks": [] }), "taks", "unknown_field")]
    #[case(json!({}), "station", "required")]
    #[case(json!({ "station": {} }), "station.global_id", "required")]
    #[case(json!({ "station": { "global_id": "x", "nam": 1 } }), "station.nam", "unknown_field")]
    #[case(json!({ "station": { "global_id": 5 } }), "station.global_id", "invalid_type")]
    #[case(json!({ "station": { "global_id": "x" }, "tasks": [{ "key": "a" }, { "kee": "b" }] }), "tasks[1].kee", "unknown_field")]
    #[case(json!({ "station": { "global_id": "x" }, "tasks": [{}] }), "tasks[0].key", "required")]
    #[case(json!({ "station": { "global_id": "x" }, "kind": "c" }), "kind", "invalid_value")]
    #[case(json!({ "station": { "global_id": "x" }, "max_departures": 1.5 }), "max_departures", "invalid_type")]
    #[case(json!({ "station": { "global_id": "x" }, "wrapped": { "global_id": 1 } }), "wrapped.global_id", "invalid_type")]
    #[case(json!({ "station": { "global_id": "x" }, "maybe": { "bad": 1 } }), "maybe.bad", "unknown_field")]
    #[case(json!([]), "", "invalid_type")]
    fn reports_precise_paths(#[case] config: Value, #[case] path: &str, #[case] code: &str) {
        let found = errors(&config);
        assert!(
            found.contains(&(path.to_owned(), code.to_owned())),
            "{found:?}"
        );
    }

    #[test]
    fn collects_all_problems_at_once() {
        let found = errors(&json!({ "a": 1, "b": 2 }));
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(pair("station", "required").len(), 1);
    }
}
