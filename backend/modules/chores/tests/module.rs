// SPDX-License-Identifier: MIT

//! Contract tests of the chores module through the erased `ModuleDescriptor`, the way the core
//! sees it: schema, defaults, validation and the route inventory.

#![allow(missing_docs)]

mod support;

use axum::http::Method;
use flur_module_api::{Action, ModuleRegistry, ValidationErrors};
use flur_module_chores::{ChoresModule, Config};
use serde_json::{Value, json};

fn registry() -> ModuleRegistry {
    ModuleRegistry::new().register::<ChoresModule>()
}

async fn validate(config: Value) -> Result<(), ValidationErrors> {
    registry()
        .get("chores")
        .unwrap()
        .validate(&config, &support::validation_ctx())
        .await
}

#[test]
fn descriptor_exposes_type_version_and_defaults() {
    let registry = registry();
    let descriptor = registry.get("chores").unwrap();
    assert_eq!(descriptor.module_type(), "chores");
    assert_eq!(descriptor.config_version(), 1);
    assert_eq!(
        descriptor.default_config(),
        &json!({ "start_weekday": "monday", "length_days": 7, "catch_up_days": 2,
            "tasks_per_person": 1, "tasks": [] })
    );
}

#[test]
fn the_module_has_its_tables_and_no_jobs_or_hooks() {
    let registry = registry();
    let descriptor = registry.get("chores").unwrap();
    assert_eq!(descriptor.migrator().migrations.len(), 2);
    assert!(descriptor.jobs().is_empty());
    assert!(!descriptor.has_hooks());
    assert!(descriptor.helpers_router().is_none());
}

/// Every route declares its action (rule P1): reading is `Read`, ticking is person-related.
#[test]
fn routes_declare_their_actions() {
    let registry = registry();
    let inventory: Vec<_> = registry
        .get("chores")
        .unwrap()
        .route_inventory()
        .iter()
        .map(|route| (route.method.clone(), route.path.clone(), route.action))
        .collect();
    let route = |method: Method, path: &str, action| (method, path.to_owned(), action);
    assert_eq!(
        inventory,
        [
            route(Method::GET, "/overview", Action::Read),
            route(Method::GET, "/history", Action::Read),
            route(Method::POST, "/assignments/{id}/complete", Action::Act),
            route(Method::POST, "/assignments/{id}/reopen", Action::Act),
        ]
    );
}

#[test]
fn schema_documents_every_field_and_forbids_extras() {
    let registry = registry();
    let schema = registry.get("chores").unwrap().config_schema();
    assert_eq!(schema["additionalProperties"], false);
    for field in [
        "start_weekday",
        "length_days",
        "catch_up_days",
        "tasks_per_person",
        "tasks",
    ] {
        let description = schema["properties"][field]["description"].as_str();
        assert!(
            description.is_some_and(|d| !d.is_empty()),
            "{field} lacks a description"
        );
    }
}

#[tokio::test]
async fn default_empty_and_example_configs_are_valid() {
    assert!(validate(json!({})).await.is_ok());
    let default = serde_json::to_value(Config::default()).unwrap();
    assert!(validate(default).await.is_ok());
    let example: Value = serde_norway::from_str(include_str!("../examples/config.yaml")).unwrap();
    validate(example).await.unwrap();
}

/// Shape problems come back together, each at its path.
#[tokio::test]
async fn shape_errors_are_reported_with_paths() {
    let errors = validate(json!({
        "length_days": 0,
        "tasks_per_person": 0,
        "tasks": [
            { "key": "a", "name": "A" },
            { "key": "a", "name": "B", "every_periods": 0 }
        ]
    }))
    .await
    .unwrap_err();
    let found: Vec<(&str, &str)> = errors
        .errors()
        .iter()
        .map(|e| (e.path.as_str(), e.code.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("length_days", "out_of_range"),
            ("tasks_per_person", "out_of_range"),
            ("tasks[1].every_periods", "out_of_range"),
            ("tasks[1].key", "duplicate"),
        ]
    );
}

#[tokio::test]
async fn unknown_fields_are_rejected() {
    let errors = validate(json!({ "task": [] })).await.unwrap_err();
    assert_eq!(errors.errors()[0].path, "task");
    assert_eq!(errors.errors()[0].code, "unknown_field");
}
