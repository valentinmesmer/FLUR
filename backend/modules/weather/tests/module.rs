// SPDX-License-Identifier: MIT

//! Contract tests of the weather module through the erased `ModuleDescriptor`, the way the core
//! sees it: schema, defaults, validation and the route inventory.

#![allow(missing_docs)]

mod support;

use axum::http::Method;
use flur_module_api::{Action, ModuleRegistry, ValidationErrors};
use flur_module_weather::{Config, WeatherModule};
use serde_json::{Value, json};

fn registry() -> ModuleRegistry {
    ModuleRegistry::new().register::<WeatherModule>()
}

async fn validate(config: Value) -> Result<(), ValidationErrors> {
    registry()
        .get("weather")
        .unwrap()
        .validate(&config, &support::validation_ctx())
        .await
}

#[test]
fn descriptor_exposes_type_and_version() {
    let registry = registry();
    let descriptor = registry.get("weather").unwrap();
    assert_eq!(descriptor.module_type(), "weather");
    assert_eq!(descriptor.config_version(), 1);
}

#[test]
fn the_module_has_no_tables_jobs_or_hooks() {
    let registry = registry();
    let descriptor = registry.get("weather").unwrap();
    assert!(descriptor.migrator().migrations.is_empty());
    assert!(descriptor.jobs().is_empty());
    assert!(!descriptor.has_hooks());
}

/// The place search is the module's only config helper (rule WE7); helpers need `Manage`.
#[test]
fn the_place_search_is_the_only_helper() {
    let registry = registry();
    let descriptor = registry.get("weather").unwrap();
    assert!(descriptor.helpers_router().is_some());
    let helpers: Vec<_> = descriptor
        .helper_inventory()
        .iter()
        .map(|route| (route.method.clone(), route.path.clone()))
        .collect();
    assert_eq!(helpers, [(Method::GET, "/places".to_owned())]);
}

/// Every route declares its action (rule P1): the one route only reads.
#[test]
fn routes_declare_their_actions() {
    let registry = registry();
    let inventory: Vec<_> = registry
        .get("weather")
        .unwrap()
        .route_inventory()
        .iter()
        .map(|route| (route.method.clone(), route.path.clone(), route.action))
        .collect();
    assert_eq!(
        inventory,
        [(Method::GET, "/weather".to_owned(), Action::Read)]
    );
}

#[test]
fn schema_forbids_extras_and_documents_the_ranges() {
    let registry = registry();
    let schema = registry.get("weather").unwrap().config_schema();
    assert_eq!(schema["additionalProperties"], false);
    let refresh = &schema["properties"]["refresh_seconds"];
    assert_eq!(
        (&refresh["minimum"], &refresh["maximum"]),
        (&json!(300), &json!(1800))
    );
}

#[tokio::test]
async fn default_and_example_configs_are_valid() {
    let default = serde_json::to_value(Config::default()).unwrap();
    validate(default).await.unwrap();
    let example: Value = serde_norway::from_str(include_str!("../examples/config.yaml")).unwrap();
    validate(example).await.unwrap();
}

/// WG2 through the descriptor: out-of-range values come back with their paths.
#[tokio::test]
async fn out_of_range_values_are_rejected_with_paths() {
    let errors = validate(json!({
        "location": { "name": "x", "latitude": 91.0, "longitude": 0.0 },
        "refresh_seconds": 60
    }))
    .await
    .unwrap_err();
    let found: Vec<_> = errors
        .errors()
        .iter()
        .map(|e| (e.path.as_str(), e.code.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("location.latitude", "out_of_range"),
            ("refresh_seconds", "out_of_range")
        ]
    );
}

#[tokio::test]
async fn unknown_fields_are_rejected() {
    let errors = validate(json!({
        "location": { "name": "x", "latitude": 1.0, "longitude": 1.0 },
        "api_key": "secret"
    }))
    .await
    .unwrap_err();
    assert_eq!(errors.errors()[0].code, "unknown_field");
}
