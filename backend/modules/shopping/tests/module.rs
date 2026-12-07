// SPDX-License-Identifier: MIT

//! Contract tests of the shopping module through the erased `ModuleDescriptor`, the way the core
//! sees it: schema, defaults, validation and the route inventory.

#![allow(missing_docs)]

mod support;

use axum::http::Method;
use flur_module_api::{Action, ModuleRegistry, ValidationErrors};
use flur_module_shopping::ShoppingModule;
use serde_json::{Value, json};

fn registry() -> ModuleRegistry {
    ModuleRegistry::new().register::<ShoppingModule>()
}

async fn validate(config: Value) -> Result<(), ValidationErrors> {
    registry()
        .get("shopping")
        .unwrap()
        .validate(&config, &support::validation_ctx())
        .await
}

#[test]
fn descriptor_exposes_type_version_and_defaults() {
    let registry = registry();
    let descriptor = registry.get("shopping").unwrap();
    assert_eq!(descriptor.module_type(), "shopping");
    assert_eq!(descriptor.config_version(), 1);
    assert_eq!(descriptor.default_config(), &json!({}));
}

#[test]
fn the_module_has_its_table_and_no_secrets_jobs_or_hooks() {
    let registry = registry();
    let descriptor = registry.get("shopping").unwrap();
    assert_eq!(descriptor.migrator().migrations.len(), 1);
    assert!(descriptor.secrets().is_empty());
    assert!(descriptor.jobs().is_empty());
    assert!(!descriptor.has_hooks());
    assert!(descriptor.helpers_router().is_none());
}

/// Every route declares its action (rule P1): reading is `Read`, the rest is shared (`Act`).
#[test]
fn routes_declare_their_actions() {
    let registry = registry();
    let inventory: Vec<_> = registry
        .get("shopping")
        .unwrap()
        .route_inventory()
        .iter()
        .map(|route| (route.method.clone(), route.path.clone(), route.action))
        .collect();
    let route = |method: Method, path: &str, action| (method, path.to_owned(), action);
    assert_eq!(
        inventory,
        [
            route(Method::GET, "/items", Action::Read),
            route(Method::POST, "/items", Action::Act),
            route(Method::PATCH, "/items/{id}", Action::Act),
            route(Method::DELETE, "/items/{id}", Action::Act),
        ]
    );
}

#[tokio::test]
async fn the_empty_and_example_configs_are_valid() {
    assert!(validate(json!({})).await.is_ok());
    let example: Value = serde_norway::from_str(include_str!("../examples/config.yaml")).unwrap();
    validate(example).await.unwrap();
}

#[tokio::test]
async fn unknown_fields_are_rejected() {
    let errors = validate(json!({ "email": "a@b.c" })).await.unwrap_err();
    assert_eq!(errors.errors()[0].path, "email");
    assert_eq!(errors.errors()[0].code, "unknown_field");
}
