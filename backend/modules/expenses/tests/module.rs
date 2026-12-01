// SPDX-License-Identifier: MIT

//! Contract tests of the expenses module through the erased `ModuleDescriptor`, the way the core
//! sees it: schema, defaults, validation and the route inventory.

#![allow(missing_docs)]

mod support;

use axum::http::Method;
use flur_module_api::{Action, ModuleRegistry, ValidationErrors};
use flur_module_expenses::{Config, ExpensesModule};
use serde_json::{Value, json};

fn registry() -> ModuleRegistry {
    ModuleRegistry::new().register::<ExpensesModule>()
}

async fn validate(config: Value) -> Result<(), ValidationErrors> {
    registry()
        .get("expenses")
        .unwrap()
        .validate(&config, &support::validation_ctx())
        .await
}

#[test]
fn descriptor_exposes_type_version_and_defaults() {
    let registry = registry();
    let descriptor = registry.get("expenses").unwrap();
    assert_eq!(descriptor.module_type(), "expenses");
    assert_eq!(descriptor.config_version(), 1);
    assert_eq!(descriptor.default_config(), &json!({ "currency": "EUR" }));
}

#[test]
fn the_module_has_its_tables_and_no_jobs_or_hooks() {
    let registry = registry();
    let descriptor = registry.get("expenses").unwrap();
    assert_eq!(descriptor.migrator().migrations.len(), 1);
    assert!(descriptor.jobs().is_empty());
    assert!(!descriptor.has_hooks());
    assert!(descriptor.helpers_router().is_none());
}

/// Every route declares its action (rule P1): reading is `Read`, every write is `Act` and open to
/// every actor (rule EX9).
#[test]
fn routes_declare_their_actions() {
    let registry = registry();
    let inventory: Vec<_> = registry
        .get("expenses")
        .unwrap()
        .route_inventory()
        .iter()
        .map(|route| (route.method.clone(), route.path.clone(), route.action))
        .collect();
    let route = |method: Method, path: &str, action| (method, path.to_owned(), action);
    assert_eq!(
        inventory,
        [
            route(Method::GET, "/expenses/overview", Action::Read),
            route(Method::GET, "/expenses/entries", Action::Read),
            route(Method::POST, "/expenses/entries", Action::Act),
            route(Method::PUT, "/expenses/entries/{id}", Action::Act),
            route(Method::DELETE, "/expenses/entries/{id}", Action::Act),
        ]
    );
}

#[test]
fn schema_documents_the_currencies_and_forbids_extras() {
    let registry = registry();
    let schema = registry.get("expenses").unwrap().config_schema();
    assert_eq!(schema["additionalProperties"], false);
    let currency = &schema["properties"]["currency"];
    assert!(
        currency["description"]
            .as_str()
            .is_some_and(|d| !d.is_empty()),
        "currency lacks a description"
    );
    // The generic form shows a list of choices as a select.
    assert_eq!(
        currency["enum"],
        json!([
            "EUR", "CHF", "GBP", "USD", "PLN", "CZK", "SEK", "NOK", "DKK"
        ])
    );
}

#[tokio::test]
async fn default_empty_and_example_configs_are_valid() {
    assert!(validate(json!({})).await.is_ok());
    let default = serde_json::to_value(Config::default()).unwrap();
    assert!(validate(default).await.is_ok());
    let example: Value = serde_norway::from_str(include_str!("../examples/config.yaml")).unwrap();
    validate(example).await.unwrap();
}

#[tokio::test]
async fn unsupported_currencies_and_unknown_fields_are_rejected() {
    let errors = validate(json!({ "currency": "JPY" })).await.unwrap_err();
    assert_eq!(errors.errors()[0].path, "currency");
    assert_eq!(errors.errors()[0].code, "invalid_format");
    let errors = validate(json!({ "currenc": "EUR" })).await.unwrap_err();
    assert_eq!(errors.errors()[0].path, "currenc");
    assert_eq!(errors.errors()[0].code, "unknown_field");
}
