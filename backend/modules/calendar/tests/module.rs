// SPDX-License-Identifier: MIT

//! Contract tests of the calendar module through the erased `ModuleDescriptor`, the way the core
//! sees it: schema, defaults, validation and the route inventory.

#![allow(missing_docs)]

mod support;

use axum::http::Method;
use flur_module_api::{Action, ModuleRegistry, ValidationErrors};
use flur_module_calendar::{CalendarModule, Config};
use serde_json::{Value, json};

fn registry() -> ModuleRegistry {
    ModuleRegistry::new().register::<CalendarModule>()
}

async fn validate(config: Value) -> Result<(), ValidationErrors> {
    registry()
        .get("calendar")
        .unwrap()
        .validate(&config, &support::validation_ctx())
        .await
}

#[test]
fn descriptor_exposes_type_version_and_defaults() {
    let registry = registry();
    let descriptor = registry.get("calendar").unwrap();
    assert_eq!(descriptor.module_type(), "calendar");
    assert_eq!(descriptor.config_version(), 1);
    assert_eq!(
        descriptor.default_config(),
        &json!({ "kinds": ["todo", "birthday", "absence"] })
    );
}

#[test]
fn the_module_has_its_tables_and_no_jobs_or_hooks() {
    let registry = registry();
    let descriptor = registry.get("calendar").unwrap();
    assert_eq!(descriptor.migrator().migrations.len(), 1);
    assert!(descriptor.jobs().is_empty());
    assert!(!descriptor.has_hooks());
    assert!(descriptor.helpers_router().is_none());
}

/// Every route declares its action (rule P1): reading is `Read`, creating is shared (the handler
/// authorizes the resident), changing and deleting are person-related.
#[test]
fn routes_declare_their_actions() {
    let registry = registry();
    let inventory: Vec<_> = registry
        .get("calendar")
        .unwrap()
        .route_inventory()
        .iter()
        .map(|route| (route.method.clone(), route.path.clone(), route.action))
        .collect();
    let route = |method: Method, path: &str, action| (method, path.to_owned(), action);
    assert_eq!(
        inventory,
        [
            route(Method::GET, "/entries", Action::Read),
            route(Method::POST, "/entries", Action::Act),
            route(Method::PATCH, "/entries/{id}", Action::Act),
            route(Method::DELETE, "/entries/{id}", Action::Act),
        ]
    );
}

#[test]
fn schema_documents_the_kinds_as_a_set_and_forbids_extras() {
    let registry = registry();
    let schema = registry.get("calendar").unwrap().config_schema();
    assert_eq!(schema["additionalProperties"], false);
    let kinds = &schema["properties"]["kinds"];
    assert!(
        kinds["description"].as_str().is_some_and(|d| !d.is_empty()),
        "kinds lacks a description"
    );
    // The generic form shows an array of unique choices as a group of checkboxes.
    assert_eq!(kinds["uniqueItems"], true);
}

#[tokio::test]
async fn default_empty_and_example_configs_are_valid() {
    assert!(validate(json!({})).await.is_ok());
    assert!(validate(json!({ "kinds": [] })).await.is_ok());
    let default = serde_json::to_value(Config::default()).unwrap();
    assert!(validate(default).await.is_ok());
    let example: Value = serde_norway::from_str(include_str!("../examples/config.yaml")).unwrap();
    validate(example).await.unwrap();
}

#[tokio::test]
async fn unknown_fields_and_kinds_are_rejected() {
    let errors = validate(json!({ "kind": [] })).await.unwrap_err();
    assert_eq!(errors.errors()[0].path, "kind");
    assert_eq!(errors.errors()[0].code, "unknown_field");
    assert!(validate(json!({ "kinds": ["party"] })).await.is_err());
}
