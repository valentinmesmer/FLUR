// SPDX-License-Identifier: MIT

//! The module against a real PostgreSQL: the migrations, the stored rounds, the overview and the
//! tick-off routes through the module router (golden cases CH9, CH11, CH12).
//!
//! Ignored by default. Run it as the superuser (the tests set up tenants outside a tenant
//! transaction) with an empty database that has the core and module migrations applied:
//!
//! ```text
//! FLUR_TEST_DATABASE_URL=postgres://postgres@localhost:55432/flur_test \
//!   cargo test -p flur-module-chores --test database -- --ignored
//! ```

#![allow(missing_docs)]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use chrono::{NaiveDate, TimeZone, Utc};
use flur_module_api::*;
use flur_module_chores::config::{Task, Weekday};
use flur_module_chores::{ChoresModule, Config, materialize};
use serde_json::Value;
use sqlx::{Connection, PgConnection};
use tower::ServiceExt;
use uuid::Uuid;

struct Flat(Vec<ResidentSummary>);

fn resident(n: u128, name: &str) -> ResidentSummary {
    ResidentSummary {
        id: ResidentId::from_uuid(Uuid::from_u128(n)),
        display_name: name.to_owned(),
        entry_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        exit_date: None,
        birth_date: None,
    }
}

#[async_trait]
impl ResidentsReader for Flat {
    async fn list(&self) -> Result<Vec<ResidentSummary>, ApiError> {
        Ok(self.0.clone())
    }
    async fn active_on(&self, date: NaiveDate) -> Result<Vec<ResidentSummary>, ApiError> {
        Ok(self
            .0
            .iter()
            .filter(|r| r.entry_date <= date && r.exit_date.is_none_or(|exit| date < exit))
            .cloned()
            .collect())
    }
    async fn get(&self, id: ResidentId) -> Result<Option<ResidentSummary>, ApiError> {
        Ok(self.0.iter().find(|r| r.id == id).cloned())
    }
}

struct Nothing;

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

/// Wednesday to Tuesday, two days of catch-up, three tasks.
fn config() -> Config {
    let task = |key: &str| Task {
        key: key.into(),
        name: key.to_uppercase(),
        description: None,
        every_periods: 1,
    };
    Config {
        start_weekday: Weekday::Wednesday,
        length_days: 7,
        catch_up_days: 2,
        tasks_per_person: 1,
        tasks: vec![task("kitchen"), task("bath"), task("trash")],
    }
}

struct Setup {
    conn: PgConnection,
    tenant: TenantId,
    instance: InstanceId,
}

async fn setup() -> Setup {
    let url = std::env::var("FLUR_TEST_DATABASE_URL").expect("FLUR_TEST_DATABASE_URL");
    let mut conn = PgConnection::connect(&url).await.unwrap();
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
        "insert into platform_module_type (module_type) values ('chores') on conflict do nothing",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    sqlx::query(
        "insert into module_instance (id, tenant_id, module_type, name, config, config_version) \
         values ($1, $2, 'chores', 'Putzplan', '{}', 1)",
    )
    .bind(instance)
    .bind(tenant)
    .execute(&mut conn)
    .await
    .unwrap();
    Setup {
        conn,
        tenant,
        instance,
    }
}

/// A request context over a transaction on `conn`'s database.
async fn context(
    setup: &Setup,
    clock: &FakeClock,
    principal: Principal,
) -> (InstanceCtx<Config>, TenantTx) {
    let flat = vec![resident(1, "Anna"), resident(2, "Ben"), resident(3, "Cem")];
    context_of(setup, clock, principal, flat, config()).await
}

/// The same with another flat or plan.
async fn context_of(
    setup: &Setup,
    clock: &FakeClock,
    principal: Principal,
    flat: Vec<ResidentSummary>,
    config: Config,
) -> (InstanceCtx<Config>, TenantTx) {
    let url = std::env::var("FLUR_TEST_DATABASE_URL").unwrap();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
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
        residents: Arc::new(Flat(flat)),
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

async fn ensure(ctx: &InstanceCtx<Config>) {
    materialize::ensure_rounds(ctx).await.unwrap();
}

fn friday() -> FakeClock {
    FakeClock::new(Utc.with_ymd_and_hms(2026, 11, 20, 8, 0, 0).unwrap())
}

async fn holders(setup: &mut Setup, round: &str) -> Vec<(String, u128)> {
    let rows: Vec<(String, Uuid)> = sqlx::query_as(
        "select task_key, resident_id from m_chores_assignment \
         where instance_id = $1 and period_start = $2::date order by task_key",
    )
    .bind(setup.instance)
    .bind(round)
    .fetch_all(&mut setup.conn)
    .await
    .unwrap();
    rows.into_iter()
        .map(|(key, resident)| (key, resident.as_u128()))
        .collect()
}

/// CH9: a round is handed out once, read again it does not change, and the next round continues
/// the turn while the past one stays as it was.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn ch9_rounds_are_stored_once_and_the_turn_continues() {
    let mut setup = setup().await;
    let clock = friday();
    let (ctx, handle) = context(&setup, &clock, user(1)).await;

    ensure(&ctx).await;
    ensure(&ctx).await;
    handle.commit().await.unwrap();
    assert_eq!(
        holders(&mut setup, "2026-11-18").await,
        [
            ("bath".to_owned(), 2),
            ("kitchen".to_owned(), 1),
            ("trash".to_owned(), 3)
        ]
    );

    // A week later the tasks have moved on; the first round is untouched.
    clock.advance(chrono::Duration::days(7));
    let (ctx, handle) = context(&setup, &clock, user(1)).await;
    ensure(&ctx).await;
    handle.commit().await.unwrap();
    assert_eq!(
        holders(&mut setup, "2026-11-25").await,
        [
            ("bath".to_owned(), 3),
            ("kitchen".to_owned(), 2),
            ("trash".to_owned(), 1)
        ]
    );
    assert_eq!(holders(&mut setup, "2026-11-18").await.len(), 3);

    // Two weeks of silence: the missed rounds are filled in, in order.
    clock.advance(chrono::Duration::days(14));
    let (ctx, handle) = context(&setup, &clock, user(1)).await;
    ensure(&ctx).await;
    handle.commit().await.unwrap();
    assert_eq!(
        holders(&mut setup, "2026-12-02").await[1],
        ("kitchen".to_owned(), 3)
    );
    assert_eq!(
        holders(&mut setup, "2026-12-09").await[1],
        ("kitchen".to_owned(), 1)
    );
}

async fn call(ctx: &InstanceCtx<Config>, method: Method, uri: &str) -> (StatusCode, Value) {
    send(ctx, method, uri, None).await
}

async fn send(
    ctx: &InstanceCtx<Config>,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let registry = ModuleRegistry::new().register::<ChoresModule>();
    let router = registry.get("chores").unwrap().router();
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

fn assignment<'a>(overview: &'a Value, key: &str) -> &'a Value {
    overview["period"]["assignments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["task_key"] == key)
        .unwrap()
}

/// CH11/CH12: the overview shows the round and capabilities; ticking off is limited to the
/// owner, repeated ticks conflict, and the window closes after the catch-up days.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn ch11_overview_and_ticking_off() {
    let setup = setup().await;
    let clock = friday();
    let (ctx, handle) = context(&setup, &clock, user(1)).await;

    let (status, overview) = call(&ctx, Method::GET, "/overview").await;
    assert_eq!(status, StatusCode::OK, "{overview}");
    assert_eq!(overview["today"], "2026-11-20");
    assert_eq!(overview["catch_up_days"], 2);
    let current = &overview["period"];
    assert_eq!(
        (current["start"].as_str(), current["last_day"].as_str()),
        (Some("2026-11-18"), Some("2026-11-24"))
    );
    assert_eq!(current["catch_up_until"], "2026-11-26");
    assert_eq!(current["current"], true);
    assert_eq!(current["planned"], false);
    assert_eq!(current["has_previous"], false);
    let (_, earlier) = call(&ctx, Method::GET, "/overview?offset=-1").await;
    assert_eq!(earlier["period"]["current"], false);
    assert_eq!(earlier["period"]["assignments"], serde_json::json!([]));
    assert_eq!(earlier["period"]["start"], "2026-11-11");
    assert_eq!(earlier["period"]["has_previous"], false);

    // The next round is computed, never stored, and cannot be ticked yet (CH12).
    let (_, ahead) = call(&ctx, Method::GET, "/overview?offset=1").await;
    assert_eq!(ahead["period"]["planned"], true);
    assert_eq!(
        ahead["period"]["assignments"].as_array().unwrap().len(),
        current["assignments"].as_array().unwrap().len()
    );
    assert_ne!(
        assignment(&ahead, "kitchen")["resident_id"],
        assignment(&overview, "kitchen")["resident_id"]
    );
    assert_eq!(assignment(&ahead, "kitchen")["can_complete"], false);
    // Everybody keeps their place in the list, the tasks move down by one (CH12).
    let listed: Vec<&str> = ahead["period"]["assignments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["task_key"].as_str().unwrap())
        .collect();
    assert_eq!(listed, ["trash", "kitchen", "bath"]);

    // Actor principle: every task is everybody's to tick off, Anna's as well as Ben's.
    let mine = assignment(&overview, "kitchen"); // Anna's
    let others = assignment(&overview, "bath"); // Ben's
    assert_eq!(
        (mine["can_complete"].clone(), others["can_complete"].clone()),
        (true.into(), true.into())
    );

    // Own task: ticked off, a second tick conflicts, reopening works.
    let id = mine["id"].as_str().unwrap().to_owned();
    let (status, done) = call(&ctx, Method::POST, &format!("/assignments/{id}/complete")).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(
        (done["status"].as_str(), done["done_on"].as_str()),
        (Some("done"), Some("2026-11-20"))
    );
    let (status, again) = call(&ctx, Method::POST, &format!("/assignments/{id}/complete")).await;
    assert_eq!(
        (status, again["code"].as_str()),
        (StatusCode::CONFLICT, Some("chores_already_done"))
    );
    let (status, reopened) = call(&ctx, Method::POST, &format!("/assignments/{id}/reopen")).await;
    assert_eq!(
        (status, reopened["status"].as_str()),
        (StatusCode::OK, Some("open"))
    );
    let (status, again) = call(&ctx, Method::POST, &format!("/assignments/{id}/reopen")).await;
    assert_eq!(
        (status, again["code"].as_str()),
        (StatusCode::CONFLICT, Some("chores_not_done"))
    );
    let (status, _) = call(&ctx, Method::POST, "/assignments/not-an-id/complete").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    handle.commit().await.unwrap();

    // Two days after the round: catch-up. Three days: closed.
    clock.advance(chrono::Duration::days(6)); // Thursday 2026-11-26
    let (ctx, handle) = context(&setup, &clock, user(1)).await;
    let (_, overview) = call(&ctx, Method::GET, "/overview?offset=-1").await;
    let late = assignment(&overview, "kitchen");
    assert_eq!(late["status"], "catch_up");
    assert_eq!(late["can_complete"], true);
    let (status, done) = call(&ctx, Method::POST, &format!("/assignments/{id}/complete")).await;
    assert_eq!(
        (status, done["status"].as_str()),
        (StatusCode::OK, Some("done_late"))
    );
    handle.commit().await.unwrap();

    clock.advance(chrono::Duration::days(1)); // Friday 2026-11-27
    let (ctx, handle) = context(&setup, &clock, user(1)).await;
    let (_, overview) = call(&ctx, Method::GET, "/overview?offset=-1").await;
    assert_eq!(assignment(&overview, "bath")["status"], "missed");
    assert_eq!(assignment(&overview, "kitchen")["can_reopen"], false);
    let missed = assignment(&overview, "bath")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _) = call(
        &ctx,
        Method::POST,
        &format!("/assignments/{missed}/complete"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT); // closed
    handle.commit().await.unwrap();
}

/// V4, VG5, V5: a round stored while Ben lived there keeps showing his real name after he moved
/// out, and the plan ahead no longer hands him a task.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn moved_out_residents_keep_their_name_in_old_rounds() {
    let setup = setup().await;
    let clock = friday();
    let (ctx, handle) = context(&setup, &clock, user(1)).await;
    let (_, overview) = call(&ctx, Method::GET, "/overview").await;
    assert_eq!(assignment(&overview, "kitchen")["resident_name"], "Anna");
    assert_eq!(assignment(&overview, "bath")["resident_name"], "Ben");
    handle.commit().await.unwrap();

    let mut ben = resident(2, "Ben");
    ben.exit_date = NaiveDate::from_ymd_opt(2026, 11, 21);
    let flat = vec![resident(1, "Anna"), ben, resident(3, "Cem")];
    clock.advance(chrono::Duration::days(7)); // Friday 2026-11-27
    let (ctx, handle) = context_of(&setup, &clock, user(1), flat, config()).await;
    let (_, earlier) = call(&ctx, Method::GET, "/overview?offset=-1").await;
    assert_eq!(assignment(&earlier, "bath")["resident_name"], "Ben");
    let (_, ahead) = call(&ctx, Method::GET, "/overview?offset=1").await;
    let names: Vec<&str> = ahead["period"]["assignments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["resident_name"].as_str().unwrap())
        .collect();
    assert!(!names.contains(&"Ben"), "{names:?}");
    handle.commit().await.unwrap();
}

/// CH1, CH9: a changed start weekday leaves the running round alone, also for tasks added to
/// it; the next round is a transition and the earlier one stays readable.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn ch9_a_rhythm_change_applies_from_the_next_round() {
    let mut setup = setup().await;
    let clock = friday();
    let (ctx, handle) = context(&setup, &clock, user(1)).await;
    ensure(&ctx).await;
    handle.commit().await.unwrap();

    let mut changed = config();
    changed.start_weekday = Weekday::Monday;
    changed.tasks_per_person = 2;
    changed.tasks.push(Task {
        key: "floor".into(),
        name: "FLOOR".into(),
        description: None,
        every_periods: 1,
    });
    let flat = || vec![resident(1, "Anna"), resident(2, "Ben"), resident(3, "Cem")];
    let (ctx, handle) = context_of(&setup, &clock, user(1), flat(), changed.clone()).await;
    let (_, overview) = call(&ctx, Method::GET, "/overview").await;
    assert_eq!(overview["period"]["start"], "2026-11-18");
    assert_eq!(overview["period"]["last_day"], "2026-11-24");
    assert_eq!(
        overview["period"]["assignments"].as_array().unwrap().len(),
        4
    );
    let (_, ahead) = call(&ctx, Method::GET, "/overview?offset=1").await;
    assert_eq!(ahead["period"]["start"], "2026-11-25");
    assert_eq!(ahead["period"]["last_day"], "2026-11-29");
    handle.commit().await.unwrap();
    assert_eq!(holders(&mut setup, "2026-11-18").await.len(), 4);

    clock.advance(chrono::Duration::days(7)); // Friday 2026-11-27
    let (ctx, handle) = context_of(&setup, &clock, user(1), flat(), changed).await;
    let (_, overview) = call(&ctx, Method::GET, "/overview").await;
    assert_eq!(overview["period"]["start"], "2026-11-25");
    assert_eq!(overview["period"]["has_previous"], true);
    let (_, earlier) = call(&ctx, Method::GET, "/overview?offset=-1").await;
    assert_eq!(earlier["period"]["start"], "2026-11-18");
    assert_eq!(
        earlier["period"]["assignments"].as_array().unwrap().len(),
        4
    );
    handle.commit().await.unwrap();
}

/// The reviewer's scenario (CH1, CH9, CH12): a round in which nothing is due keeps its dates
/// when the rhythm changes while it runs; nothing is handed into rounds behind today.
async fn rhythm_change_in_an_empty_round(change: impl Fn(&mut Config), next: (&str, &str)) {
    let mut setup = setup().await;
    let flat = || vec![resident(1, "Anna"), resident(2, "Ben")];
    let mut plan = config();
    plan.tasks.truncate(1);
    plan.tasks[0].every_periods = 2;

    let clock = FakeClock::new(Utc.with_ymd_and_hms(2026, 11, 13, 8, 0, 0).unwrap());
    let (ctx, handle) = context_of(&setup, &clock, user(1), flat(), plan.clone()).await;
    ensure(&ctx).await;
    handle.commit().await.unwrap();
    clock.advance(chrono::Duration::days(7)); // Friday 2026-11-20: nothing due
    let (ctx, handle) = context_of(&setup, &clock, user(1), flat(), plan.clone()).await;
    ensure(&ctx).await;
    handle.commit().await.unwrap();

    change(&mut plan);
    let (ctx, handle) = context_of(&setup, &clock, user(1), flat(), plan.clone()).await;
    let (_, overview) = call(&ctx, Method::GET, "/overview").await;
    let period = &overview["period"];
    assert_eq!(
        (period["start"].as_str(), period["last_day"].as_str()),
        (Some("2026-11-18"), Some("2026-11-24")),
        "{overview}"
    );
    assert_eq!(period["assignments"], serde_json::json!([]));
    let (_, ahead) = call(&ctx, Method::GET, "/overview?offset=1").await;
    assert_eq!(
        (
            ahead["period"]["start"].as_str(),
            ahead["period"]["last_day"].as_str()
        ),
        (Some(next.0), Some(next.1))
    );
    handle.commit().await.unwrap();
    let starts: Vec<String> = sqlx::query_scalar(
        "select period_start::text from m_chores_assignment where instance_id = $1",
    )
    .bind(setup.instance)
    .fetch_all(&mut setup.conn)
    .await
    .unwrap();
    assert_eq!(starts, ["2026-11-11"]);

    // The empty round stays part of the past.
    clock.advance(chrono::Duration::days(7)); // Friday 2026-11-27
    let (ctx, handle) = context_of(&setup, &clock, user(1), flat(), plan).await;
    ensure(&ctx).await;
    let mut offset = -1;
    loop {
        let (_, earlier) = call(&ctx, Method::GET, &format!("/overview?offset={offset}")).await;
        assert_eq!(earlier["period"]["has_previous"], true, "{earlier}");
        if earlier["period"]["start"] == "2026-11-18" {
            assert_eq!(earlier["period"]["last_day"], "2026-11-24");
            assert_eq!(earlier["period"]["assignments"], serde_json::json!([]));
            break;
        }
        offset -= 1;
    }
    handle.commit().await.unwrap();
}

#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn ch9_daily_rounds_after_an_empty_weekly_one() {
    rhythm_change_in_an_empty_round(|plan| plan.length_days = 1, ("2026-11-25", "2026-11-25"))
        .await;
}

#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn ch9_another_start_weekday_after_an_empty_round() {
    rhythm_change_in_an_empty_round(
        |plan| plan.start_weekday = Weekday::Monday,
        ("2026-11-25", "2026-11-29"),
    )
    .await;
}
