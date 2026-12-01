// SPDX-License-Identifier: MIT

//! Contract tests of the clock module through the erased `ModuleDescriptor`,
//! the same way the core sees it. Golden case CL3 of concept doc `module-clock`.

#![allow(missing_docs)]

mod support;

use flur_module_api::{ModuleRegistry, ValidationErrors};
use flur_module_clock::{ClockModule, Config};
use serde_json::{Value, json};

fn registry() -> ModuleRegistry {
    ModuleRegistry::new().register::<ClockModule>()
}

async fn validate(config: Value) -> Result<(), ValidationErrors> {
    registry()
        .get("clock")
        .unwrap()
        .validate(&config, &support::validation_ctx())
        .await
}

#[test]
fn descriptor_exposes_type_version_and_defaults() {
    let registry = registry();
    let descriptor = registry.get("clock").unwrap();
    assert_eq!(descriptor.module_type(), "clock");
    assert_eq!(descriptor.config_version(), 1);
    assert_eq!(
        descriptor.default_config(),
        &json!({ "show_seconds": true })
    );
}

#[test]
fn the_module_has_no_routes_helpers_jobs_or_hooks() {
    let registry = registry();
    let descriptor = registry.get("clock").unwrap();
    assert!(descriptor.route_inventory().is_empty());
    assert!(descriptor.helpers_router().is_none());
    assert!(descriptor.jobs().is_empty());
    assert!(!descriptor.has_hooks());
    assert!(descriptor.migrator().migrations.is_empty());
}

#[test]
fn schema_documents_every_field_and_forbids_extras() {
    let registry = registry();
    let schema = registry.get("clock").unwrap().config_schema();
    assert_eq!(schema["additionalProperties"], false);
    let description = schema["properties"]["show_seconds"]["description"].as_str();
    assert!(
        description.is_some_and(|d| !d.is_empty()),
        "show_seconds lacks a description"
    );
}

#[tokio::test]
async fn default_and_partial_configs_are_valid() {
    assert!(validate(json!({})).await.is_ok());
    assert!(validate(json!({ "show_seconds": false })).await.is_ok());
    let default = serde_json::to_value(Config::default()).unwrap();
    assert!(validate(default).await.is_ok());
}

/// CL3: unknown field in config → 422 (`unknown_field` at the field).
#[tokio::test]
async fn cl3_unknown_field_is_rejected() {
    let errors = validate(json!({ "show_secs": true })).await.unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors.errors()[0].path, "show_secs");
    assert_eq!(errors.errors()[0].code, "unknown_field");
}

#[tokio::test]
async fn wrong_type_is_rejected() {
    assert!(validate(json!({ "show_seconds": "yes" })).await.is_err());
}

#[test]
fn migrate_config_is_the_identity_at_version_one() {
    let registry = registry();
    let config = json!({ "show_seconds": false });
    assert_eq!(
        registry
            .get("clock")
            .unwrap()
            .migrate_config(1, config.clone())
            .unwrap(),
        config
    );
}

#[tokio::test]
async fn the_example_config_deserializes_and_validates() {
    let config: Config = serde_norway::from_str(include_str!("../examples/config.yaml")).unwrap();
    let value = serde_json::to_value(config).unwrap();
    assert!(validate(value).await.is_ok());
}
