// SPDX-License-Identifier: MIT

//! The module against a real PostgreSQL: the migration, RLS and the routes through the module
//! router (golden cases CA1–CA8).
//!
//! Ignored by default. Run it with an empty database that has the core migration applied:
//!
//! ```text
//! FLUR_TEST_DATABASE_URL=postgres://postgres@localhost:55432/flur_test \
//!   cargo test -p flur-module-calendar --test database -- --ignored
//! ```

#![allow(missing_docs)]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use chrono::{NaiveDate, TimeZone, Utc};
use flur_module_api::*;
use flur_module_calendar::{CalendarModule, Config, Kind, store};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use tower::ServiceExt;
use uuid::Uuid;

struct Flat(Vec<ResidentSummary>);

fn resident(n: u128, name: &str, birth_date: Option<NaiveDate>) -> ResidentSummary {
    ResidentSummary {
        id: ResidentId::from_uuid(Uuid::from_u128(n)),
        display_name: name.to_owned(),
        entry_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        exit_date: None,
        birth_date,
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
        "grant select, insert, update, delete on m_calendar_entry, m_calendar_series \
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
        "insert into platform_module_type (module_type) values ('calendar') on conflict do nothing",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    sqlx::query(
        "insert into module_instance (id, tenant_id, module_type, name, config, config_version) \
         values ($1, $2, 'calendar', 'Kalender', '{}', 1)",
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
    let flat = vec![
        resident(1, "Anna", NaiveDate::from_ymd_opt(1998, 11, 25)),
        resident(2, "Ben", None),
        resident(3, "Cem", NaiveDate::from_ymd_opt(2001, 12, 2)),
    ];
    context_of(setup, clock, principal, config, flat).await
}

/// The same with another flat.
async fn context_of(
    setup: &Setup,
    clock: &FakeClock,
    principal: Principal,
    config: Config,
    flat: Vec<ResidentSummary>,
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

fn friday() -> FakeClock {
    FakeClock::new(Utc.with_ymd_and_hms(2026, 11, 20, 8, 0, 0).unwrap())
}

async fn send(
    ctx: &InstanceCtx<Config>,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let registry = ModuleRegistry::new().register::<CalendarModule>();
    let router = registry.get("calendar").unwrap().router();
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

const NOVEMBER: &str = "/entries?from=2026-11-01&to=2026-11-30";

fn titles(calendar: &Value) -> Vec<String> {
    calendar["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            format!(
                "{}:{}",
                e["kind"].as_str().unwrap(),
                e["title"]
                    .as_str()
                    .or(e["resident_name"].as_str())
                    .unwrap_or("")
            )
        })
        .collect()
}

/// CA1–CA4, CA6: a todo and an absence are stored, listed in order together with the derived
/// birthdays, and read back by overlap.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn entries_are_stored_listed_and_ordered() {
    let setup = setup().await;
    let (ctx, handle) = context(&setup, &friday(), user(1), Config::default()).await;

    let (status, todo) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(json!({ "kind": "todo", "title": "Altglas wegbringen", "starts_on": "2026-11-26" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{todo}");
    assert_eq!(todo["ends_on"], "2026-11-26");
    assert_eq!(todo["can_complete"], true);

    // Anna's absence reaches from October into November: the month sees it (overlap).
    let (status, absence) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(
            json!({ "kind": "absence", "title": "Urlaub", "resident_id": Uuid::from_u128(1),
            "starts_on": "2026-10-28", "ends_on": "2026-11-03" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{absence}");
    assert_eq!(absence["resident_name"], "Anna");

    let (status, calendar) = get(&ctx, NOVEMBER).await;
    assert_eq!(status, StatusCode::OK, "{calendar}");
    assert_eq!(calendar["today"], "2026-11-20");
    assert_eq!(
        titles(&calendar),
        ["absence:Urlaub", "birthday:Anna", "todo:Altglas wegbringen"]
    );
    let birthday = &calendar["entries"][1];
    assert_eq!(
        (
            birthday["id"].clone(),
            birthday["age"].clone(),
            birthday["can_edit"].clone()
        ),
        (Value::Null, json!(28), json!(false))
    );

    let (_, december) = get(&ctx, "/entries?from=2026-12-01&to=2026-12-31").await;
    assert_eq!(titles(&december), ["birthday:Cem"]);
    let (_, quiet) = get(&ctx, "/entries?from=2026-11-04&to=2026-11-24").await;
    assert_eq!(titles(&quiet), Vec::<String>::new());

    // CA5: the range is checked.
    let (status, _) = get(&ctx, "/entries?from=2026-11-30&to=2026-11-01").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = get(&ctx, "/entries?from=2025-01-01&to=2026-12-31").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    handle.commit().await.unwrap();
}

/// CA2–CA4: validation errors, a kind the calendar does not offer, ticking and deleting.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn entries_are_validated_ticked_and_deleted() {
    let setup = setup().await;
    let only_todos = Config {
        kinds: [Kind::Todo].into_iter().collect(),
    };
    let (ctx, handle) = context(&setup, &friday(), user(1), only_todos).await;

    let (status, problem) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(json!({ "kind": "todo", "starts_on": "2026-11-26" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(problem["code"], "validation_failed");

    // Not offered: absences are off, birthdays cannot be entered at all.
    for kind in ["absence", "birthday"] {
        let (status, problem) = send(
            &ctx,
            Method::POST,
            "/entries",
            Some(json!({ "kind": kind, "resident_id": Uuid::from_u128(1), "starts_on": "2026-11-26" })),
        )
        .await;
        assert_eq!(
            (status, problem["code"].as_str()),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Some("calendar_kind_unavailable")
            ),
            "{kind}"
        );
    }

    let (_, todo) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(json!({ "kind": "todo", "title": "Putzmittel kaufen", "starts_on": "2026-11-26" })),
    )
    .await;
    let id = todo["id"].as_str().unwrap().to_owned();
    let uri = format!("/entries/{id}");

    // Moving a single day moves the whole entry; ticking stores today, unticking clears it.
    let (status, moved) = send(
        &ctx,
        Method::PATCH,
        &uri,
        Some(json!({ "starts_on": "2026-11-27" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(
        (moved["starts_on"].clone(), moved["ends_on"].clone()),
        (json!("2026-11-27"), json!("2026-11-27"))
    );
    let (_, ticked) = send(&ctx, Method::PATCH, &uri, Some(json!({ "done": true }))).await;
    assert_eq!(ticked["done_on"], "2026-11-20");
    let (_, open) = send(&ctx, Method::PATCH, &uri, Some(json!({ "done": false }))).await;
    assert_eq!(open["done_on"], Value::Null);
    let (status, _) = send(&ctx, Method::PATCH, &uri, Some(json!({ "title": "  " }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, _) = send(&ctx, Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(&ctx, Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(&ctx, Method::PATCH, "/entries/not-an-id", Some(json!({}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    handle.commit().await.unwrap();
}

fn days(calendar: &Value) -> Vec<String> {
    calendar["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            format!(
                "{}:{}",
                e["starts_on"].as_str().unwrap(),
                e["title"].as_str().unwrap_or("")
            )
        })
        .collect()
}

/// CA11–CA13: a repeating todo is stored as occurrences of one series; changes and deletions
/// reach this entry, this and the later ones, or the whole series.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn a_series_is_created_changed_and_deleted_by_scope() {
    let setup = setup().await;
    let (ctx, handle) = context(&setup, &friday(), user(1), Config::default()).await;
    let only_todos = |entries: Value| {
        let kept: Vec<Value> = entries["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "todo")
            .cloned()
            .collect();
        json!({ "entries": kept })
    };

    // CA11: the rule is checked; only todos repeat.
    for body in [
        json!({ "kind": "todo", "title": "x", "starts_on": "2026-11-05",
                "recurrence": { "frequency": "weekly", "interval": 0 } }),
        json!({ "kind": "todo", "title": "x", "starts_on": "2026-11-05",
                "recurrence": { "frequency": "weekly", "interval": 1, "until": "2026-11-04" } }),
        json!({ "kind": "absence", "resident_id": Uuid::from_u128(1), "starts_on": "2026-11-05",
                "recurrence": { "frequency": "weekly", "interval": 1 } }),
    ] {
        let (status, problem) = send(&ctx, Method::POST, "/entries", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{problem}");
    }

    // CA12: four Thursdays.
    let (status, first) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(
            json!({ "kind": "todo", "title": "Bad putzen", "starts_on": "2026-11-05",
            "recurrence": { "frequency": "weekly", "interval": 1, "until": "2026-11-26" } }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    assert_eq!(first["starts_on"], "2026-11-05");
    assert_eq!(first["recurrence"]["frequency"], "weekly");
    let (_, calendar) = get(&ctx, NOVEMBER).await;
    let calendar = only_todos(calendar);
    assert_eq!(
        days(&calendar),
        [
            "2026-11-05:Bad putzen",
            "2026-11-12:Bad putzen",
            "2026-11-19:Bad putzen",
            "2026-11-26:Bad putzen"
        ]
    );
    let ids: Vec<String> = calendar["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        calendar["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["series_id"] == first["series_id"])
    );

    // CA13: ticking is always this one; the text reaches this and the later ones.
    let (_, ticked) = send(
        &ctx,
        Method::PATCH,
        &format!("/entries/{}", ids[1]),
        Some(json!({ "done": true, "scope": "series" })),
    )
    .await;
    assert_eq!(ticked["done_on"], "2026-11-20");
    let (status, _) = send(
        &ctx,
        Method::PATCH,
        &format!("/entries/{}", ids[1]),
        Some(json!({ "title": "Bad gründlich putzen", "scope": "this_and_future" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, calendar) = get(&ctx, NOVEMBER).await;
    let calendar = only_todos(calendar);
    assert_eq!(
        days(&calendar),
        [
            "2026-11-05:Bad putzen",
            "2026-11-12:Bad gründlich putzen",
            "2026-11-19:Bad gründlich putzen",
            "2026-11-26:Bad gründlich putzen"
        ]
    );
    let done: Vec<_> = calendar["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["done_on"].is_string())
        .collect();
    assert_eq!(done, [false, true, false, false]);

    // Moving one day of the whole series moves every occurrence; `this` moves only itself.
    let (_, _) = send(
        &ctx,
        Method::PATCH,
        &format!("/entries/{}", ids[0]),
        Some(json!({ "starts_on": "2026-11-06", "title": "Bad putzen", "scope": "series" })),
    )
    .await;
    let (_, _) = send(
        &ctx,
        Method::PATCH,
        &format!("/entries/{}", ids[3]),
        Some(json!({ "starts_on": "2026-11-28" })),
    )
    .await;
    let (_, calendar) = get(&ctx, NOVEMBER).await;
    assert_eq!(
        days(&only_todos(calendar)),
        [
            "2026-11-06:Bad putzen",
            "2026-11-13:Bad putzen",
            "2026-11-20:Bad putzen",
            "2026-11-28:Bad putzen"
        ]
    );

    // Deleting this and the later ones keeps the earlier; then the rest goes with the series.
    let (status, _) = send(
        &ctx,
        Method::DELETE,
        &format!("/entries/{}?scope=this_and_future", ids[2]),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, calendar) = get(&ctx, NOVEMBER).await;
    assert_eq!(
        days(&only_todos(calendar)),
        ["2026-11-06:Bad putzen", "2026-11-13:Bad putzen"]
    );
    let (status, _) = send(
        &ctx,
        Method::DELETE,
        &format!("/entries/{}?scope=series", ids[0]),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, calendar) = get(&ctx, NOVEMBER).await;
    assert_eq!(days(&only_todos(calendar)), Vec::<String>::new());
    handle.commit().await.unwrap();
}

/// CA15: a late tick moves the later occurrences by the delay, taking it back moves them back.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn a_late_tick_moves_the_rhythm() {
    const RANGE: &str = "/entries?from=2026-11-01&to=2026-12-31";
    let setup = setup().await;
    let (ctx, handle) = context(&setup, &friday(), user(1), Config::default()).await;
    let series = |title: &str, starts_on: &str| {
        json!({ "kind": "todo", "title": title, "starts_on": starts_on,
                "recurrence": { "frequency": "daily", "interval": 3, "until": "2026-11-27" } })
    };
    let of = |calendar: &Value, title: &str| -> Vec<String> {
        days(calendar)
            .into_iter()
            .filter_map(|line| line.strip_suffix(&format!(":{title}")).map(str::to_owned))
            .collect()
    };

    let (_, late) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(series("Biomüll", "2026-11-18")),
    )
    .await;
    let uri = format!("/entries/{}", late["id"].as_str().unwrap());
    send(&ctx, Method::PATCH, &uri, Some(json!({ "done": true }))).await;
    // Ticking again changes nothing.
    send(&ctx, Method::PATCH, &uri, Some(json!({ "done": true }))).await;
    let (_, calendar) = get(&ctx, RANGE).await;
    assert_eq!(
        of(&calendar, "Biomüll"),
        ["2026-11-18", "2026-11-23", "2026-11-26", "2026-11-29"]
    );
    send(&ctx, Method::PATCH, &uri, Some(json!({ "done": false }))).await;
    let (_, calendar) = get(&ctx, RANGE).await;
    assert_eq!(
        of(&calendar, "Biomüll"),
        ["2026-11-18", "2026-11-21", "2026-11-24", "2026-11-27"]
    );

    // A later occurrence has begun: ticking the missed one moves nothing.
    let (_, missed) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(series("Lappen", "2026-11-15")),
    )
    .await;
    let uri = format!("/entries/{}", missed["id"].as_str().unwrap());
    send(&ctx, Method::PATCH, &uri, Some(json!({ "done": true }))).await;
    let (_, calendar) = get(&ctx, RANGE).await;
    assert_eq!(
        of(&calendar, "Lappen"),
        [
            "2026-11-15",
            "2026-11-18",
            "2026-11-21",
            "2026-11-24",
            "2026-11-27"
        ]
    );
    handle.commit().await.unwrap();
}

/// CA14: a single todo can be made to repeat later; one that already repeats cannot.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn a_single_todo_becomes_a_series() {
    let setup = setup().await;
    let (ctx, handle) = context(&setup, &friday(), user(1), Config::default()).await;
    let (_, todo) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(json!({ "kind": "todo", "title": "Filter wechseln", "starts_on": "2026-11-23" })),
    )
    .await;
    let uri = format!("/entries/{}", todo["id"].as_str().unwrap());
    let rule = json!({ "frequency": "weekly", "interval": 2, "until": "2026-12-21" });

    let (status, changed) = send(
        &ctx,
        Method::PATCH,
        &uri,
        Some(json!({ "recurrence": rule })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["recurrence"]["interval"], 2);
    assert_eq!(changed["id"], todo["id"]);
    let (_, calendar) = get(&ctx, "/entries?from=2026-11-01&to=2026-12-31").await;
    let todos: Vec<String> = days(&calendar)
        .into_iter()
        .filter(|day| day.ends_with("Filter wechseln"))
        .collect();
    assert_eq!(
        todos,
        [
            "2026-11-23:Filter wechseln",
            "2026-12-07:Filter wechseln",
            "2026-12-21:Filter wechseln"
        ]
    );

    let (status, problem) = send(
        &ctx,
        Method::PATCH,
        &uri,
        Some(json!({ "recurrence": rule })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{problem}");
    handle.commit().await.unwrap();
}

fn kiosk() -> Principal {
    Principal::Kiosk {
        kiosk_id: KioskId::new(),
        tenant_id: TenantId::new(),
    }
}

/// CA3, CA9: every actor enters and changes every entry; the context only answers "for whom?" –
/// a user acts as their own resident, a kiosk (or a user without link) has to name one.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn every_actor_may_change_every_entry() {
    let setup = setup().await;
    let clock = friday();
    let (ctx, handle) = context(&setup, &clock, user(1), Config::default()).await;

    // Anna names Ben explicitly …
    let (status, theirs) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(json!({ "kind": "absence", "resident_id": Uuid::from_u128(2), "starts_on": "2026-11-24" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{theirs}");
    // … a stranger is still no resident …
    let (status, _) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(json!({ "kind": "absence", "resident_id": Uuid::from_u128(99), "starts_on": "2026-11-24" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // … and without a name the absence is her own.
    let (status, mine) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(json!({ "kind": "absence", "starts_on": "2026-11-24" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{mine}");
    assert_eq!(mine["resident_id"], json!(Uuid::from_u128(1)));
    handle.commit().await.unwrap();

    // A kiosk has no resident: it must say for whom, and may then change anything.
    let (ctx, handle) = context(&setup, &clock, kiosk(), Config::default()).await;
    let (status, _) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(json!({ "kind": "absence", "starts_on": "2026-11-25" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, calendar) = get(&ctx, NOVEMBER).await;
    let absence_kind = calendar["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["kind"] == "absence")
        .unwrap();
    assert_eq!(absence_kind["can_create"], true);
    assert_eq!(absence_kind["residents"].as_array().unwrap().len(), 3);
    assert!(
        calendar["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] != "birthday")
            .all(|e| e["can_edit"] == true)
    );
    let uri = format!("/entries/{}", mine["id"].as_str().unwrap());
    let (status, _) = send(&ctx, Method::PATCH, &uri, Some(json!({ "title": "Zug" }))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&ctx, Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // An absence cannot be ticked.
    let uri = format!("/entries/{}", theirs["id"].as_str().unwrap());
    let (status, _) = send(&ctx, Method::PATCH, &uri, Some(json!({ "done": true }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    handle.commit().await.unwrap();
}

/// Tenant isolation: another flat's session cannot read the rows (FORCE RLS).
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn another_tenant_sees_nothing() {
    let first = setup().await;
    let second = setup().await;
    let clock = friday();
    let (ctx, handle) = context(&first, &clock, user(1), Config::default()).await;
    let (_, todo) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(json!({ "kind": "todo", "title": "Geheim", "starts_on": "2026-11-26" })),
    )
    .await;
    handle.commit().await.unwrap();
    let id: Uuid = todo["id"].as_str().unwrap().parse().unwrap();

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
        let rows = store::list_between(
            &mut conn,
            first.instance,
            &["todo"],
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        )
        .await
        .unwrap();
        assert!(rows.is_empty());
    }
    handle.rollback().await.unwrap();
}

/// V1, V4 (VG1, VG2, VG5): only residents living in the flat today are offered for an absence;
/// an absence of one who moved out keeps their real name.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn only_present_residents_are_offered_and_old_entries_keep_names() {
    let setup = setup().await;
    let clock = friday();
    let (ctx, handle) = context(&setup, &clock, kiosk(), Config::default()).await;
    let (status, old) = send(
        &ctx,
        Method::POST,
        "/entries",
        Some(json!({ "kind": "absence", "resident_id": Uuid::from_u128(2), "starts_on": "2026-11-10" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{old}");
    handle.commit().await.unwrap();

    let mut ben = resident(2, "Ben", None);
    ben.exit_date = NaiveDate::from_ymd_opt(2026, 11, 19); // moved out yesterday
    let mut dora = resident(4, "Dora", None);
    dora.entry_date = NaiveDate::from_ymd_opt(2026, 11, 21).unwrap(); // moves in tomorrow
    let flat = vec![
        resident(1, "Anna", None),
        ben,
        resident(3, "Cem", None),
        dora,
    ];
    let (ctx, handle) = context_of(&setup, &clock, kiosk(), Config::default(), flat).await;
    let (_, calendar) = get(&ctx, NOVEMBER).await;
    let absence_kind = calendar["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["kind"] == "absence")
        .unwrap();
    let offered: Vec<&str> = absence_kind["residents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(offered, ["Anna", "Cem"]);
    let absence = calendar["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "absence")
        .unwrap();
    assert_eq!(absence["resident_name"], "Ben");
    handle.rollback().await.unwrap();
}
