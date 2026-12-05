// SPDX-License-Identifier: MIT

//! Contract tests of the analytics module through the erased `ModuleDescriptor`: schema, defaults,
//! requirements, validation and the whole report with stubbed peers.

#![allow(missing_docs)]

mod support;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use flur_module_analytics::AnalyticsModule;
use flur_module_api::{Action, InstanceEnv, InstanceId, ModuleRegistry, ValidationCtx};
use serde_json::{Value, json};
use tower::ServiceExt;

fn registry() -> ModuleRegistry {
    ModuleRegistry::new().register::<AnalyticsModule>()
}

async fn validate(present: &[&'static str], config: Value) -> Result<(), Vec<(String, String)>> {
    let setup = support::setup(present);
    registry()
        .get("analytics")
        .unwrap()
        .validate(&config, &ValidationCtx::new(setup.tenant, None))
        .await
        .map_err(|e| {
            e.errors()
                .iter()
                .map(|f| (f.path.clone(), f.code.clone()))
                .collect()
        })
}

async fn get(setup: &support::Setup, config: Value, uri: &str) -> (StatusCode, Value) {
    let env = InstanceEnv {
        tenant: setup.tenant.clone(),
        instance_id: InstanceId::new(),
        config: Arc::new(config),
    };
    let mut request = Request::get(uri).body(Body::empty()).unwrap();
    request.extensions_mut().insert(env);
    let response = registry()
        .get("analytics")
        .unwrap()
        .router()
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[test]
fn descriptor_requires_chores_and_calendar_and_has_no_tables() {
    let registry = registry();
    let descriptor = registry.get("analytics").unwrap();
    assert_eq!(descriptor.requires(), ["chores", "calendar"]);
    assert!(descriptor.migrator().migrations.is_empty());
    assert_eq!(
        descriptor.default_config(),
        &json!({ "sections": ["participation", "tasks", "hours", "delay"],
                 "default_period": "since_move_in" })
    );
    // MS2a: the registry notices a missing requirement.
    assert_eq!(registry.check_requirements(), Err(("analytics", "chores")));
}

#[test]
fn the_only_route_is_a_read() {
    let registry = registry();
    let inventory: Vec<_> = registry
        .get("analytics")
        .unwrap()
        .route_inventory()
        .iter()
        .map(|r| (r.method.clone(), r.path.clone(), r.action))
        .collect();
    assert_eq!(
        inventory,
        [(Method::GET, "/report".to_owned(), Action::Read)]
    );
}

#[tokio::test]
async fn example_and_default_configs_are_valid_when_the_requirements_exist() {
    let both = ["chores", "calendar"];
    let example: Value = serde_norway::from_str(include_str!("../examples/config.yaml")).unwrap();
    validate(&both, example).await.unwrap();
    validate(&both, json!({})).await.unwrap();
}

#[tokio::test]
async fn a_missing_requirement_and_bad_sections_are_reported() {
    let errors = validate(&["chores"], json!({ "sections": ["hours", "hours"] }))
        .await
        .unwrap_err();
    assert_eq!(
        errors,
        [
            ("sections[1]".to_owned(), "duplicate".to_owned()),
            (String::new(), "requires_calendar".to_owned()),
        ]
    );
    let unknown = validate(&["chores", "calendar"], json!({ "period": "year" }))
        .await
        .unwrap_err();
    assert_eq!(unknown, [("period".to_owned(), "unknown_field".to_owned())]);
}

/// Mira did 1 of 1; Tobi 0 of 1 but was away the whole round, which counts as fulfilled.
#[tokio::test]
async fn the_report_is_computed_from_the_peers() {
    let setup = support::setup(&["chores", "calendar"]);
    let (status, report) = get(&setup, json!({}), "/report?period=month").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["from"], "2026-10-21");
    assert_eq!(report["to"], "2026-11-21");

    let rows = report["participation"].as_array().unwrap();
    assert_eq!(
        (rows[0]["name"].as_str(), rows[0]["quota"].as_f64()),
        (Some("Mira"), Some(100.0))
    );
    assert_eq!(
        (rows[1]["name"].as_str(), rows[1]["quota"].as_f64()),
        (Some("Tobi"), Some(100.0))
    );
    assert_eq!(rows[1]["absent"].as_f64(), Some(1.0));

    // Without absences the bath counts as missed.
    let tasks = report["tasks"].as_array().unwrap();
    assert_eq!(tasks[0]["name"], "Küche");
    let bath = tasks.iter().find(|t| t["task_key"] == "bath").unwrap();
    assert_eq!(bath["quota"].as_f64(), Some(0.0));

    // 14:30 UTC is 15:30 in Berlin in November.
    assert_eq!(report["hours"]["counts"][15], 1);
    assert_eq!(report["hours"]["total"], 2);
    assert_eq!(report["delay"]["round_days"], 7);
    assert_eq!(report["delay"]["counts"][1], 1);
    assert_eq!(report["delay"]["counts"][2], 1);

    let asked = setup.asked();
    assert_eq!(asked[0], "chores /history?from=2026-10-21&to=2026-11-21");
    // The absences of the whole rounds (AN4), not just of the period.
    assert_eq!(asked[1], "calendar /entries?from=2026-11-02&to=2026-11-08");
}

#[tokio::test]
async fn residents_who_moved_out_are_listed_on_request() {
    let setup = support::setup(&["chores", "calendar"]);
    let (_, report) = get(&setup, json!({}), "/report?moved_out=true").await;
    let rows = report["participation"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    let alt = rows.iter().find(|r| r["name"] == "Alt").unwrap();
    assert_eq!(
        (alt["moved_out"].as_bool(), alt["quota"].as_f64()),
        (Some(true), Some(100.0))
    );
    assert_eq!(report["moved_out"], true);
}

#[tokio::test]
async fn absences_make_the_task_evaluation_fair_on_request() {
    let setup = support::setup(&["chores", "calendar"]);
    let (_, report) = get(&setup, json!({}), "/report?absences=true").await;
    let tasks = report["tasks"].as_array().unwrap();
    let bath = tasks.iter().find(|t| t["task_key"] == "bath").unwrap();
    assert_eq!(bath["quota"].as_f64(), Some(100.0));
    assert_eq!(report["absences"], true);
}

#[tokio::test]
async fn only_the_configured_sections_are_computed() {
    let setup = support::setup(&["chores", "calendar"]);
    let (_, report) = get(&setup, json!({ "sections": ["hours"] }), "/report").await;
    assert!(report["participation"].is_null() && report["tasks"].is_null());
    assert_eq!(report["sections"], json!(["hours"]));
    // Nothing needs absences, so the calendar was not asked (default period: since move-in).
    assert!(setup.asked().iter().all(|q| q.starts_with("chores")));
}

#[tokio::test]
async fn a_missing_module_is_a_conflict_naming_it() {
    let setup = support::setup(&["chores"]);
    let (status, problem) = get(&setup, json!({}), "/report").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(problem["code"], "analytics_requirement_missing");
    assert_eq!(problem["meta"]["module_type"], "calendar");
}
