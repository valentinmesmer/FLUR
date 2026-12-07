// SPDX-License-Identifier: MIT

//! The module against a real PostgreSQL: the migration, RLS and the routes through the module
//! router (golden cases SH1–SH3).
//!
//! Ignored by default. Run it with an empty database that has the core migration applied:
//!
//! ```text
//! FLUR_TEST_DATABASE_URL=postgres://postgres@localhost:55432/flur_test \
//!   cargo test -p flur-module-shopping --test database -- --ignored
//! ```

#![allow(missing_docs)]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use chrono::{NaiveDate, TimeZone, Utc};
use flur_module_api::*;
use flur_module_shopping::{Config, ShoppingModule, store};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use tower::ServiceExt;
use uuid::Uuid;

struct Nothing;

#[async_trait]
impl ResidentsReader for Nothing {
    async fn list(&self) -> Result<Vec<ResidentSummary>, ApiError> {
        Ok(vec![ResidentSummary {
            id: ResidentId::from_uuid(Uuid::from_u128(1)),
            display_name: "Anna".to_owned(),
            entry_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            exit_date: None,
            birth_date: None,
        }])
    }
    async fn active_on(&self, _: NaiveDate) -> Result<Vec<ResidentSummary>, ApiError> {
        Ok(vec![])
    }
    async fn get(&self, _: ResidentId) -> Result<Option<ResidentSummary>, ApiError> {
        Ok(None)
    }
}

#[async_trait]
impl SecretsReader for Nothing {
    async fn get(&self, _: InstanceId, _: &str) -> Result<Option<SecretValue>, ApiError> {
        Ok(None)
    }
}
impl EventPublisher for Nothing {
    fn publish(&self, _: DataChanged) {}
}
#[async_trait]
impl AuditRecorder for Nothing {
    async fn record(&self, _: AuditRecord) -> Result<(), ApiError> {
        Ok(())
    }
}
#[async_trait]
impl CacheStore for Nothing {
    async fn get(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
    async fn set(&self, _: &str, _: &[u8], _: Duration) {}
    async fn delete(&self, _: &str) {}
}

/// Every actor may do everything a member may (actor principle).
struct Rules;
impl Authorizer for Rules {
    fn authorize(&self, _: &Principal, _: &Action) -> Result<(), AuthzError> {
        Ok(())
    }
}

struct Setup {
    tenant: TenantId,
    instance: InstanceId,
}

async fn setup() -> Setup {
    let url = std::env::var("FLUR_TEST_DATABASE_URL").expect("FLUR_TEST_DATABASE_URL");
    let mut conn = PgConnection::connect(&url).await.unwrap();
    // The tests run as an ordinary role: a superuser would bypass row level security. Parallel
    // tests set the role up one after the other.
    let mut tx = conn.begin().await.unwrap();
    sqlx::query("select pg_advisory_xact_lock(4711)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "do $$ begin create role flur_test_app nologin; \
         exception when duplicate_object then null; end $$",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "grant select, insert, update, delete on m_shopping_item \
         to flur_test_app",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let tenant = TenantId::new();
    let instance = InstanceId::new();
    sqlx::query(
        "insert into tenant (id, slug, name, timezone) values ($1, $2, 'Flat', 'Europe/Berlin')",
    )
    .bind(tenant)
    .bind(format!("t-{}", &tenant.to_string()[..8]))
    .execute(&mut conn)
    .await
    .unwrap();
    sqlx::query(
        "insert into platform_module_type (module_type) values ('shopping') on conflict do nothing",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    sqlx::query(
        "insert into module_instance (id, tenant_id, module_type, name, config, config_version) \
         values ($1, $2, 'shopping', 'Einkaufsliste', '{}', 1)",
    )
    .bind(instance)
    .bind(tenant)
    .execute(&mut conn)
    .await
    .unwrap();
    Setup { tenant, instance }
}

/// A request context over a transaction on `conn`'s database.
async fn context(
    setup: &Setup,
    clock: &FakeClock,
    principal: Principal,
    config: Config,
) -> (InstanceCtx<Config>, TenantTx) {
    let url = std::env::var("FLUR_TEST_DATABASE_URL").unwrap();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("set local role flur_test_app")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(setup.tenant.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let handle = TenantTx::new(tx);
    let nothing = Arc::new(Nothing);
    let tenant = TenantContext::new(TenantContextParts {
        tenant_id: setup.tenant,
        principal,
        time_zone: TenantTz::parse("Europe/Berlin").unwrap(),
        clock: Arc::new(clock.clone()),
        tx: handle.clone(),
        residents: nothing.clone(),
        secrets: nothing.clone(),
        events: nothing.clone(),
        audit: nothing.clone(),
        cache: nothing,
        authorizer: Arc::new(Rules),
    });
    (
        InstanceCtx::new(tenant, setup.instance, Arc::new(config)),
        handle,
    )
}

fn user(resident: u128) -> Principal {
    Principal::User {
        user_id: UserId::new(),
        global_admin: false,
        role: Some(TenantRole::Member),
        resident: Some(ResidentId::from_uuid(Uuid::from_u128(resident))),
    }
}

fn friday() -> FakeClock {
    FakeClock::new(Utc.with_ymd_and_hms(2026, 11, 20, 8, 0, 0).unwrap())
}

async fn send(
    ctx: &InstanceCtx<Config>,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let registry = ModuleRegistry::new().register::<ShoppingModule>();
    let router = registry.get("shopping").unwrap().router();
    let env = InstanceEnv {
        tenant: (**ctx).clone(),
        instance_id: ctx.instance_id(),
        config: Arc::new(serde_json::to_value(ctx.config()).unwrap()),
    };
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |json| Body::from(json.to_string())))
        .unwrap();
    request.extensions_mut().insert(env);
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn get(ctx: &InstanceCtx<Config>, uri: &str) -> (StatusCode, Value) {
    send(ctx, Method::GET, uri, None).await
}

fn names(list: &Value) -> Vec<String> {
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let done = if item["done"] == true { "x" } else { "-" };
            format!("{done} {}", item["name"].as_str().unwrap())
        })
        .collect()
}

/// SH1, SH2: names are trimmed, an item still to buy is not added twice, an invalid name is refused.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn items_are_added_once_and_validated() {
    let setup = setup().await;
    let (ctx, handle) = context(&setup, &friday(), user(1), Config::default()).await;

    let (status, milk) = send(
        &ctx,
        Method::POST,
        "/items",
        Some(json!({ "name": " Milch " })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{milk}");
    assert_eq!(milk["name"], "Milch");
    assert_eq!(milk["done"], false);
    let (_, again) = send(
        &ctx,
        Method::POST,
        "/items",
        Some(json!({ "name": "MILCH" })),
    )
    .await;
    assert_eq!(again["id"], milk["id"]);
    send(
        &ctx,
        Method::POST,
        "/items",
        Some(json!({ "name": "Brot" })),
    )
    .await;

    let (status, list) = get(&ctx, "/items").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(names(&list), ["- Brot", "- Milch"]);

    for body in [json!({ "name": "  " }), json!({ "name": "x".repeat(101) })] {
        let (status, problem) = send(&ctx, Method::POST, "/items", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{problem}");
    }
    handle.rollback().await.unwrap();
}

/// SH3: an item is ticked off and back, a tick stays visible for the rest of the day and is gone
/// the next day; an item can be deleted.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn items_are_ticked_kept_for_the_day_and_deleted() {
    let setup = setup().await;
    let clock = friday();
    let (ctx, handle) = context(&setup, &clock, user(1), Config::default()).await;
    let (_, milk) = send(
        &ctx,
        Method::POST,
        "/items",
        Some(json!({ "name": "Milch" })),
    )
    .await;
    let (_, bread) = send(
        &ctx,
        Method::POST,
        "/items",
        Some(json!({ "name": "Brot" })),
    )
    .await;
    let milk_path = format!("/items/{}", milk["id"].as_str().unwrap());
    let bread_path = format!("/items/{}", bread["id"].as_str().unwrap());

    let (status, ticked) = send(
        &ctx,
        Method::PATCH,
        &milk_path,
        Some(json!({ "done": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ticked}");
    assert_eq!(ticked["done"], true);
    assert_eq!(ticked["bought_by"], "Anna");
    assert_eq!(names(&get(&ctx, "/items").await.1), ["- Brot", "x Milch"]);

    let (_, back) = send(
        &ctx,
        Method::PATCH,
        &milk_path,
        Some(json!({ "done": false })),
    )
    .await;
    assert_eq!(back["done"], false);
    assert_eq!(back["bought_by"], Value::Null);

    send(
        &ctx,
        Method::PATCH,
        &milk_path,
        Some(json!({ "done": true })),
    )
    .await;
    // The next day the tick is no longer shown, and the next write removes the item.
    clock.set(Utc.with_ymd_and_hms(2026, 11, 21, 8, 0, 0).unwrap());
    assert_eq!(names(&get(&ctx, "/items").await.1), ["- Brot"]);
    send(
        &ctx,
        Method::POST,
        "/items",
        Some(json!({ "name": "Eier" })),
    )
    .await;
    assert_eq!(names(&get(&ctx, "/items").await.1), ["- Brot", "- Eier"]);
    {
        let mut conn = ctx.tx().await.unwrap();
        let id = milk["id"].as_str().unwrap().parse().unwrap();
        assert!(
            store::get(&mut conn, setup.instance, id)
                .await
                .unwrap()
                .is_none()
        );
    }

    let (status, _) = send(&ctx, Method::DELETE, &bread_path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(names(&get(&ctx, "/items").await.1), ["- Eier"]);
    let (status, _) = send(&ctx, Method::DELETE, &bread_path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &ctx,
        Method::PATCH,
        &bread_path,
        Some(json!({ "done": true })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    handle.rollback().await.unwrap();
}

/// Row level security: another flat sees nothing of this flat's items.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn another_tenant_sees_nothing() {
    let first = setup().await;
    let second = setup().await;
    let clock = friday();
    let (ctx, handle) = context(&first, &clock, user(1), Config::default()).await;
    let (_, item) = send(
        &ctx,
        Method::POST,
        "/items",
        Some(json!({ "name": "Geheim" })),
    )
    .await;
    handle.commit().await.unwrap();
    let id: Uuid = item["id"].as_str().unwrap().parse().unwrap();

    // The second flat asks for the first flat's instance and row.
    let (other, handle) = context(&second, &clock, user(1), Config::default()).await;
    {
        let mut conn = other.tx().await.unwrap();
        assert!(
            store::get(&mut conn, first.instance, id)
                .await
                .unwrap()
                .is_none()
        );
        let rows = store::list(&mut conn, first.instance, clock.now().date_naive())
            .await
            .unwrap();
        assert!(rows.is_empty());
    }
    handle.rollback().await.unwrap();
}
