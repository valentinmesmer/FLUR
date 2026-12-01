// SPDX-License-Identifier: MIT

//! Contract tests: a complete test module run through `ModuleRouter`,
//! `ModuleRegistry` and the erased `ModuleDescriptor`. Golden cases from the
//! concept docs are referenced by id (R = roles-and-permissions, Y = module-config).

#![allow(missing_docs)]

mod support;

use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Json;
use axum::http::{Method, Request, StatusCode};
use chrono::NaiveDate;
use flur_module_api::*;
use rstest::rstest;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::migrate::Migrator;
use support::*;
use tower::ServiceExt;

#[derive(Debug, Default, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TestConfig {
    /// Owner of the demo object (person-related actions).
    #[serde(default)]
    owner: Option<ResidentId>,
    /// Names that must be unique.
    #[serde(default)]
    tasks: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
enum TestError {
    #[error("not allowed to move in")]
    MoveInRejected,
}

impl ModuleError for TestError {
    const MODULE_TYPE: &'static str = "testmod";
    fn code(&self) -> &'static str {
        "testmod_move_in_rejected"
    }
    fn status(&self) -> StatusCode {
        StatusCode::CONFLICT
    }
}

struct TestModule;

async fn list_items(ctx: InstanceCtx<TestConfig>) -> Json<Value> {
    Json(json!({ "instance": ctx.instance_id().to_string() }))
}

async fn write_item(ctx: InstanceCtx<TestConfig>) -> Result<StatusCode, ApiError> {
    ctx.audit("testmod.item.created", None, None).await?;
    ctx.publish_data_changed();
    Ok(StatusCode::CREATED)
}

async fn touch_db(ctx: InstanceCtx<TestConfig>) -> Result<StatusCode, ApiError> {
    let _conn = ctx.tx().await?;
    Ok(StatusCode::OK)
}

async fn helper(ctx: HelperCtx) -> Json<Value> {
    Json(json!({ "tenant": ctx.tenant_id().to_string() }))
}

impl Module for TestModule {
    const TYPE: &'static str = "testmod";
    const CONFIG_VERSION: u32 = 2;
    const SECRETS: &'static [&'static str] = &["token"];
    type Config = TestConfig;

    async fn validate(cfg: &TestConfig, _: &ValidationCtx) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let mut seen = std::collections::HashSet::new();
        for (i, key) in cfg.tasks.iter().enumerate() {
            if !seen.insert(key) {
                errors.push(JsonPath::root().key("tasks").index(i), "duplicate");
            }
        }
        errors.into_result()
    }

    fn migrate_config(from: u32, mut cfg: Value) -> anyhow::Result<Value> {
        if from < 2 {
            // v1 called the field `names`
            if let Some(names) = cfg.as_object_mut().and_then(|o| o.remove("names")) {
                cfg["tasks"] = names;
            }
        }
        Ok(cfg)
    }

    fn routes() -> ModuleRoutes<Self> {
        ModuleRouter::new()
            .get("/items", Action::Read, list_items)
            .post("/items", Action::Act, write_item)
            .put("/items", Action::Manage, write_item)
            .get("/db", Action::Read, touch_db)
            .build()
    }

    fn config_helpers() -> Option<HelperRoutes> {
        Some(HelperRouter::new().get("/search", helper).build())
    }

    fn migrations() -> Migrator {
        Migrator::DEFAULT
    }

    fn jobs() -> Vec<JobSpec<Self>> {
        vec![JobSpec::new(
            "testmod.sync",
            Duration::from_secs(900),
            Duration::from_secs(60),
            |ctx| async move {
                ctx.publish_data_changed();
                Ok(())
            },
        )]
    }

    fn hooks() -> Hooks<Self> {
        Hooks::<Self>::default()
            .residency_guard(|ctx, request| async move {
                if ctx.config().tasks.iter().any(|t| t == "full") {
                    return Err(TestError::MoveInRejected.into());
                }
                let _ = request;
                Ok(())
            })
            .on_resident_changed(|ctx, _change| async move {
                ctx.publish_data_changed();
                Ok(())
            })
    }
}

fn app() -> Router {
    TestModule::routes().into_router()
}

fn env(h: &Harness, config: Value) -> InstanceEnv {
    InstanceEnv {
        tenant: h.tenant.clone(),
        instance_id: InstanceId::new(),
        config: std::sync::Arc::new(config),
    }
}

async fn call(
    app: Router,
    method: Method,
    path: &str,
    env: Option<InstanceEnv>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .body(Body::empty())
        .unwrap();
    if let Some(env) = env {
        request.extensions_mut().insert(env);
    }
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn registry() -> ModuleRegistry {
    ModuleRegistry::new().register::<TestModule>()
}

// ---------------------------------------------------------------- router

#[test]
fn inventory_lists_every_route_with_its_action() {
    let routes = TestModule::routes();
    let inventory: Vec<_> = routes
        .inventory()
        .iter()
        .map(|r| (r.method.as_str(), r.path.as_str(), r.action))
        .collect();
    assert_eq!(
        inventory,
        vec![
            ("GET", "/items", Action::Read),
            ("POST", "/items", Action::Act),
            ("PUT", "/items", Action::Manage),
            ("GET", "/db", Action::Read),
        ]
    );
}

// R3: member may not call a Manage route; tenant admin may. R4: kiosk may not manage.
#[rstest]
#[case::r3_member_manage(member(None), Method::PUT, "/items", StatusCode::FORBIDDEN)]
#[case::admin_manage(tenant_admin(), Method::PUT, "/items", StatusCode::CREATED)]
#[case::r4_kiosk_manage(kiosk(TenantId::new()), Method::PUT, "/items", StatusCode::FORBIDDEN)]
#[case::member_read(member(None), Method::GET, "/items", StatusCode::OK)]
#[case::kiosk_read(kiosk(TenantId::new()), Method::GET, "/items", StatusCode::OK)]
#[case::member_shared(member(None), Method::POST, "/items", StatusCode::CREATED)]
#[tokio::test]
async fn fixed_actions_are_enforced_before_the_handler(
    #[case] principal: Principal,
    #[case] method: Method,
    #[case] path: &str,
    #[case] expected: StatusCode,
) {
    let h = harness(principal);
    let (status, body) = call(app(), method, path, Some(env(&h, json!({})))).await;
    assert_eq!(status, expected, "{body}");
    if expected == StatusCode::FORBIDDEN {
        assert_eq!(body["code"], "forbidden");
        assert!(h.audit.0.lock().unwrap().is_empty(), "handler must not run");
    }
}

#[tokio::test]
async fn forbidden_requests_never_reach_the_handler() {
    let h = harness(member(None));
    let (status, _) = call(app(), Method::PUT, "/items", Some(env(&h, json!({})))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(h.events.0.lock().unwrap().is_empty());
    assert!(h.audit.0.lock().unwrap().is_empty());
}

// Actor principle: every actor may act, for anybody; only the audit trail tells them apart.
#[rstest]
#[case::member_without_resident(member(None))]
#[case::member_with_resident(member(Some(ResidentId::new())))]
#[case::kiosk(kiosk(TenantId::new()))]
#[case::admin(tenant_admin())]
#[tokio::test]
async fn every_actor_may_act(#[case] principal: Principal) {
    let h = harness(principal);
    let (status, body) = call(app(), Method::POST, "/items", Some(env(&h, json!({})))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[test]
fn the_actor_is_the_user_or_the_kiosk_never_the_role() {
    let own = ResidentId::new();
    let tenant = TenantId::new();
    let Principal::User { user_id, .. } = member(Some(own)) else {
        unreachable!()
    };
    let user = Principal::User {
        user_id,
        global_admin: false,
        role: Some(TenantRole::Member),
        resident: Some(own),
    }
    .actor();
    assert_eq!(
        user,
        Actor::User {
            user_id,
            resident: Some(own)
        }
    );
    assert_eq!(user.resident(), Some(own));
    assert!(!user.is_kiosk());
    assert_eq!(tenant_admin().actor().resident(), None);

    let device = kiosk(tenant).actor();
    assert!(device.is_kiosk());
    assert_eq!(device.resident(), None);
}

// ---------------------------------------------------------------- helpers

#[rstest]
#[case(member(None), StatusCode::FORBIDDEN)]
#[case(kiosk(TenantId::new()), StatusCode::FORBIDDEN)]
#[case(tenant_admin(), StatusCode::OK)]
#[tokio::test]
async fn helper_routes_are_always_manage(
    #[case] principal: Principal,
    #[case] expected: StatusCode,
) {
    let h = harness(principal);
    let helpers = TestModule::config_helpers().unwrap();
    assert_eq!(helpers.inventory()[0].action, Action::Manage);
    let mut request = Request::get("/search").body(Body::empty()).unwrap();
    request.extensions_mut().insert(h.tenant.clone());
    let response = helpers.into_router().oneshot(request).await.unwrap();
    assert_eq!(response.status(), expected);
}

// ---------------------------------------------------------------- registry & descriptor

#[test]
fn register_builds_a_descriptor() {
    let registry = registry();
    assert_eq!(registry.types(), ["testmod"]);
    let d = registry.get("testmod").unwrap();
    assert_eq!(d.module_type(), "testmod");
    assert_eq!(d.config_version(), 2);
    assert_eq!(d.route_inventory().len(), 4);
    assert_eq!(d.helper_inventory().len(), 1);
    assert!(d.helpers_router().is_some());
    assert!(d.has_hooks());
    assert_eq!(d.jobs()[0].name(), "testmod.sync");
    assert_eq!(d.jobs()[0].interval(), Duration::from_secs(900));
    assert_eq!(d.jobs()[0].lease_ttl(), Duration::from_secs(60));
    assert!(d.migrator().migrations.is_empty());
    assert!(d.migrator().ignore_missing);
}

#[test]
fn descriptor_exposes_schema_and_default_config() {
    let d = registry().get("testmod").unwrap().clone();
    assert_eq!(d.config_schema()["type"], "object");
    assert!(d.config_schema()["properties"]["tasks"].is_object());
    assert_eq!(d.config_schema()["additionalProperties"], false);
    assert_eq!(d.default_config(), &json!({ "owner": null, "tasks": [] }));
}

#[test]
fn descriptor_lists_the_declared_secrets() {
    let d = registry().get("testmod").unwrap().clone();
    assert_eq!(d.secrets(), ["token"]);
}

#[test]
#[should_panic(expected = "registered twice")]
fn registering_a_type_twice_panics() {
    let _ = ModuleRegistry::new()
        .register::<TestModule>()
        .register::<TestModule>();
}

#[test]
fn retain_filters_descriptors() {
    let registry = registry().retain(|d| d.module_type() != "testmod");
    assert!(registry.is_empty());
}

#[test]
fn migrate_config_runs_the_modules_step() {
    let d = registry().get("testmod").unwrap().clone();
    let migrated = d.migrate_config(1, json!({ "names": ["a"] })).unwrap();
    assert_eq!(migrated, json!({ "tasks": ["a"] }));
}

async fn validate(config: Value) -> Result<(), ValidationErrors> {
    let h = harness(tenant_admin());
    let ctx = ValidationCtx::new(h.tenant.clone(), None);
    registry()
        .get("testmod")
        .unwrap()
        .validate(&config, &ctx)
        .await
}

// Y1: unknown field
#[tokio::test]
async fn y1_unknown_field_is_reported_with_its_name() {
    let errors = validate(json!({ "taks": [] })).await.unwrap_err();
    assert_eq!(errors.errors().len(), 1);
    assert_eq!(errors.errors()[0].path, "taks");
    assert_eq!(errors.errors()[0].code, "unknown_field");
}

// Y2: duplicate key at an indexed path
#[tokio::test]
async fn y2_duplicate_is_reported_at_the_indexed_path() {
    let errors = validate(json!({ "tasks": ["a", "b", "c", "bad", "bad"] }))
        .await
        .unwrap_err();
    assert_eq!(errors.errors()[0].path, "tasks[4]");
    assert_eq!(errors.errors()[0].code, "duplicate");
}

// Y3: secrets are read per instance and name
#[tokio::test]
async fn y3_secrets_are_read_per_instance_and_name() {
    let h = harness(tenant_admin());
    let instance = InstanceId::new();
    let secrets = h.tenant.secrets();
    assert!(secrets.get(instance, "token").await.unwrap().is_some());
    assert!(secrets.get(instance, "other").await.unwrap().is_none());
}

#[tokio::test]
async fn structural_errors_win_and_wrong_types_are_invalid() {
    let errors = validate(json!({ "tasks": "not a list" }))
        .await
        .unwrap_err();
    assert_eq!(errors.errors()[0].code, "invalid");
}

#[tokio::test]
async fn default_config_is_valid() {
    let d = registry().get("testmod").unwrap().clone();
    assert!(validate(d.default_config().clone()).await.is_ok());
}

#[tokio::test]
async fn erased_hooks_and_jobs_run_with_the_typed_context() {
    let h = harness(tenant_admin());
    let d = registry().get("testmod").unwrap().clone();

    let request = MoveInRequest {
        resident_id: ResidentId::new(),
        entry_date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
    };
    let ok_env = env(&h, json!({}));
    assert!(d.residency_guard(&ok_env, &request).await.is_ok());

    let full_env = env(&h, json!({ "tasks": ["full"] }));
    let rejected = d.residency_guard(&full_env, &request).await.unwrap_err();
    assert_eq!(rejected.code(), "testmod_move_in_rejected");
    assert_eq!(rejected.status(), StatusCode::CONFLICT);

    let change = ResidentChange {
        kind: ResidentChangeKind::MovedIn,
        resident_id: request.resident_id,
        effective_date: request.entry_date,
    };
    d.on_resident_changed(&ok_env, &change).await.unwrap();

    d.jobs()[0].run(ok_env.clone()).await.unwrap();
    let events = h.events.0.lock().unwrap();
    assert_eq!(events.len(), 2, "one from the hook, one from the job");
    assert_eq!(events[0].instance_id, ok_env.instance_id);
}

#[tokio::test]
async fn module_registered_routes_mount_under_an_instance_prefix() {
    let h = harness(member(None));
    let e = env(&h, json!({}));
    let nested = Router::new().nest(
        "/instances/{instance_id}",
        TestModule::routes().into_router(),
    );
    let (status, _) = call(nested, Method::GET, "/instances/abc/items", Some(e)).await;
    assert_eq!(status, StatusCode::OK);
}

#[test]
fn rls_template_contains_the_isolation_policy() {
    assert!(RLS_TEMPLATE_SQL.contains("force row level security"));
    assert!(RLS_TEMPLATE_SQL.contains("app.tenant_id"));
    assert!(RLS_TEMPLATE_SQL.contains("on delete cascade"));
}
