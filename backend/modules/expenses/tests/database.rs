// SPDX-License-Identifier: MIT

//! The module against a real PostgreSQL: the migration, RLS and the routes through the module
//! router (golden cases EG1, EG4–EG7 and EG11 with real data, rules EX3–EX11).
//!
//! Ignored by default. Run it with an empty database that has the core migration applied:
//!
//! ```text
//! FLUR_TEST_DATABASE_URL=postgres://postgres@localhost:55432/flur_test \
//!   cargo test -p flur-module-expenses --test database -- --ignored
//! ```

#![allow(missing_docs)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use chrono::{NaiveDate, TimeZone, Utc};
use flur_module_api::*;
use flur_module_expenses::{Config, ExpensesModule, store};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use tower::ServiceExt;
use uuid::Uuid;

/// Like the core's reader it locks the request transaction, so a handler that holds its
/// `TxGuard` across a residents call fails the test (regression: the entry list hung).
struct Flat(Vec<ResidentSummary>, TenantTx);

fn resident(n: u128, name: &str, exit_date: Option<NaiveDate>) -> ResidentSummary {
    ResidentSummary {
        id: ResidentId::from_uuid(Uuid::from_u128(n)),
        display_name: name.to_owned(),
        entry_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        exit_date,
        birth_date: None,
    }
}

#[async_trait]
impl ResidentsReader for Flat {
    async fn list(&self) -> Result<Vec<ResidentSummary>, ApiError> {
        drop(self.1.conn().await?);
        Ok(self.0.clone())
    }
    async fn active_on(&self, date: NaiveDate) -> Result<Vec<ResidentSummary>, ApiError> {
        drop(self.1.conn().await?);
        Ok(self
            .0
            .iter()
            .filter(|r| r.entry_date <= date && r.exit_date.is_none_or(|exit| date < exit))
            .cloned()
            .collect())
    }
    async fn get(&self, id: ResidentId) -> Result<Option<ResidentSummary>, ApiError> {
        drop(self.1.conn().await?);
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
impl CacheStore for Nothing {
    async fn get(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
    async fn set(&self, _: &str, _: &[u8], _: Duration) {}
    async fn delete(&self, _: &str) {}
}

/// Remembers the audit rows of the request.
#[derive(Default)]
struct Audit(Mutex<Vec<AuditRecord>>);

#[async_trait]
impl AuditRecorder for Audit {
    async fn record(&self, record: AuditRecord) -> Result<(), ApiError> {
        self.0.lock().unwrap().push(record);
        Ok(())
    }
}

impl Audit {
    fn actions(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|record| record.action.clone())
            .collect()
    }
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
        "grant select, insert, update, delete on m_expenses_entry, m_expenses_share \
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
        "insert into platform_module_type (module_type) values ('expenses') on conflict do nothing",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    sqlx::query(
        "insert into module_instance (id, tenant_id, module_type, name, config, config_version) \
         values ($1, $2, 'expenses', 'Kasse', '{}', 1)",
    )
    .bind(instance)
    .bind(tenant)
    .execute(&mut conn)
    .await
    .unwrap();
    Setup { tenant, instance }
}

/// A request context over a transaction on the test database. Residents: Anna, Ben, Cem and Dora,
/// who moved out.
async fn context(
    setup: &Setup,
    principal: Principal,
    config: Config,
) -> (InstanceCtx<Config>, TenantTx, Arc<Audit>) {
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
    let audit = Arc::new(Audit::default());
    let tenant = TenantContext::new(TenantContextParts {
        tenant_id: setup.tenant,
        principal,
        time_zone: TenantTz::parse("Europe/Berlin").unwrap(),
        clock: Arc::new(FakeClock::new(
            Utc.with_ymd_and_hms(2026, 11, 20, 8, 0, 0).unwrap(),
        )),
        tx: handle.clone(),
        residents: Arc::new(Flat(
            vec![
                resident(1, "Anna", None),
                resident(2, "Ben", None),
                resident(3, "Cem", None),
                resident(4, "Dora", NaiveDate::from_ymd_opt(2026, 6, 1)),
            ],
            handle.clone(),
        )),
        secrets: nothing.clone(),
        events: nothing.clone(),
        audit: audit.clone(),
        cache: nothing,
        authorizer: Arc::new(Rules),
    });
    (
        InstanceCtx::new(tenant, setup.instance, Arc::new(config)),
        handle,
        audit,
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

async fn send(
    ctx: &InstanceCtx<Config>,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let registry = ModuleRegistry::new().register::<ExpensesModule>();
    let router = registry.get("expenses").unwrap().router();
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

fn id(n: u128) -> String {
    Uuid::from_u128(n).to_string()
}

/// An expense of Anna's, split equally.
fn groceries(amount: i64, title: &str, spent_on: &str, participants: &[u128]) -> Value {
    json!({
        "kind": "expense", "title": title, "amount_cents": amount, "payer_id": id(1),
        "spent_on": spent_on, "split": "equal",
        "participants": participants.iter().map(|n| id(*n)).collect::<Vec<_>>(),
    })
}

fn shares(entry: &Value) -> Vec<(String, i64)> {
    entry["shares"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["resident_id"].as_str().unwrap().to_owned(),
                s["amount_cents"].as_i64().unwrap(),
            )
        })
        .collect()
}

fn balances(overview: &Value) -> Vec<(String, i64)> {
    overview["balances"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["name"].as_str().unwrap().to_owned(),
                b["balance_cents"].as_i64().unwrap(),
            )
        })
        .collect()
}

/// EG1, EG4–EG7, EX7, EX8: entries are stored with resolved shares, the overview computes balances
/// and settlements, and a recorded settlement evens things out.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn entries_balances_and_settlements() {
    let setup = setup().await;
    let (ctx, handle, audit) = context(&setup, user(1), Config::default()).await;

    let (status, empty) = get(&ctx, "/expenses/overview").await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert_eq!(empty["currency"], "EUR");
    assert_eq!(empty["total_spent_cents"], 0);
    assert_eq!(balances(&empty), []);
    assert_eq!(empty["settlements"], json!([]));

    // EG1: the remainder cent goes to the first participant in resident order.
    let (status, split) = send(
        &ctx,
        Method::POST,
        "/expenses/entries",
        Some(groceries(1000, "Pizza", "2026-11-19", &[3, 1, 2])),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{split}");
    assert_eq!(shares(&split), [(id(1), 334), (id(2), 333), (id(3), 333)]);
    assert_eq!(split["split"], "equal");

    // EG4: A pays 30 for A, B, C (the pizza adds 10).
    let (status, big) = send(
        &ctx,
        Method::POST,
        "/expenses/entries",
        Some(groceries(3000, "Wocheneinkauf", "2026-11-20", &[1, 2, 3])),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{big}");
    let (_, overview) = get(&ctx, "/expenses/overview").await;
    assert_eq!(overview["total_spent_cents"], 4000);
    assert_eq!(
        balances(&overview),
        [
            ("Anna".to_owned(), 2666),
            ("Ben".to_owned(), -1333),
            ("Cem".to_owned(), -1333)
        ]
    );
    assert_eq!(
        overview["balances"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["balance_cents"].as_i64().unwrap())
            .sum::<i64>(),
        0
    );
    // EG6/EG7: largest debtor first, ties by id; every debtor pays Anna.
    let settlements = overview["settlements"].as_array().unwrap();
    assert_eq!(
        settlements
            .iter()
            .map(|s| (
                s["from_id"].as_str().unwrap().to_owned(),
                s["to_id"].as_str().unwrap().to_owned(),
                s["amount_cents"].as_i64().unwrap()
            ))
            .collect::<Vec<_>>(),
        [(id(2), id(1), 1333), (id(3), id(1), 1333)]
    );

    // EG5: Ben pays Anna back; transfers do not count as spending.
    let (status, transfer) = send(
        &ctx,
        Method::POST,
        "/expenses/entries",
        Some(json!({
            "kind": "transfer", "amount_cents": 1333, "payer_id": id(2), "spent_on": "2026-11-20",
            "split": "amounts", "shares": [{ "resident_id": id(1), "amount_cents": 1333 }],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{transfer}");
    assert_eq!(transfer["title"], Value::Null);
    let (_, overview) = get(&ctx, "/expenses/overview").await;
    assert_eq!(overview["total_spent_cents"], 4000);
    assert_eq!(
        balances(&overview),
        [
            ("Anna".to_owned(), 1333),
            ("Ben".to_owned(), 0),
            ("Cem".to_owned(), -1333)
        ]
    );
    assert_eq!(overview["settlements"].as_array().unwrap().len(), 1);

    // Audit (EX9): one row per write, with the entry as entity.
    assert_eq!(audit.actions(), ["expenses.entry.created"; 3]);
    handle.commit().await.unwrap();
}

/// EX4, EX5, EX6, EX3, EG3, EG9, EG11: validation, with moved-out residents allowed.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn entries_are_validated() {
    let setup = setup().await;
    let (ctx, handle, _) = context(&setup, user(1), Config::default()).await;
    let post = |body: Value| {
        let ctx = &ctx;
        async move { send(ctx, Method::POST, "/expenses/entries", Some(body)).await }
    };
    let first_error = |problem: &Value| {
        let error = &problem["meta"]["errors"][0];
        (
            error["path"].as_str().unwrap_or_default().to_owned(),
            error["code"].as_str().unwrap_or_default().to_owned(),
        )
    };

    // EG3: amounts that do not add up.
    let (status, problem) = post(json!({
        "kind": "expense", "title": "Kino", "amount_cents": 1000, "payer_id": id(1),
        "spent_on": "2026-11-20", "split": "amounts",
        "shares": [{ "resident_id": id(1), "amount_cents": 500 }, { "resident_id": id(2), "amount_cents": 400 }],
    }))
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{problem}");
    assert_eq!(
        first_error(&problem),
        ("shares".into(), "split_mismatch".into())
    );

    // EG9: a transfer to the payer.
    let (status, problem) = post(json!({
        "kind": "transfer", "amount_cents": 1000, "payer_id": id(1), "spent_on": "2026-11-20",
        "split": "amounts", "shares": [{ "resident_id": id(1), "amount_cents": 1000 }],
    }))
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        first_error(&problem),
        ("shares".into(), "invalid_transfer".into())
    );

    // EG11: a resident the tenant does not have (e.g. one of another tenant).
    let (status, problem) = post(groceries(1000, "Pizza", "2026-11-20", &[1, 99])).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        first_error(&problem),
        ("participants[1]".into(), "unknown_resident".into())
    );

    // EX1, EX2: amount and title.
    let (status, problem) = post(groceries(0, "Pizza", "2026-11-20", &[1])).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        first_error(&problem),
        ("amount_cents".into(), "out_of_range".into())
    );
    let (status, problem) = post(groceries(100, "  ", "2026-11-20", &[1])).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(first_error(&problem), ("title".into(), "required".into()));

    // EX3: a resident who moved out is still a valid payer and participant.
    let (status, old) = post(json!({
        "kind": "expense", "title": "Altlast", "amount_cents": 1000, "payer_id": id(4),
        "spent_on": "2026-05-01", "split": "equal", "participants": [id(4), id(1)],
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "{old}");
    assert_eq!(shares(&old), [(id(1), 500), (id(4), 500)]);

    // Nothing invalid was stored.
    let (_, page) = get(&ctx, "/expenses/entries").await;
    assert_eq!(page["total"], 1);
    handle.commit().await.unwrap();
}

/// V3, V4 (VG3, VG4, VG6): a resident who moved out stays in the balances only while their
/// balance is not 0, and old entries keep every real name.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn only_residents_with_something_open_are_listed() {
    let setup = setup().await;
    let (ctx, handle, _) = context(&setup, user(1), Config::default()).await;
    let post = |body: Value| send(&ctx, Method::POST, "/expenses/entries", Some(body));

    // Dora moved out and paid 10 for Anna and herself: she is owed 5 and stays listed, marked.
    let (status, old) = post(json!({
        "kind": "expense", "title": "Altlast", "amount_cents": 1000, "payer_id": id(4),
        "spent_on": "2026-05-01", "split": "equal", "participants": [id(4), id(1)],
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "{old}");
    assert_eq!(old["payer_name"], "Dora");
    assert_eq!(old["shares"][1]["name"], "Dora");
    let (_, overview) = get(&ctx, "/expenses/overview").await;
    assert_eq!(
        balances(&overview),
        [("Anna".to_owned(), -500), ("Dora".to_owned(), 500)]
    );
    let moved_out: Vec<bool> = overview["balances"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["moved_out"].as_bool().unwrap())
        .collect();
    assert_eq!(moved_out, [false, true]);

    // Anna pays Dora back: Dora's balance is 0, she disappears, her name stays in the entries.
    let (status, transfer) = post(json!({
        "kind": "transfer", "amount_cents": 500, "payer_id": id(1), "spent_on": "2026-11-20",
        "split": "amounts", "shares": [{"resident_id": id(4), "amount_cents": 500}],
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "{transfer}");
    let (_, overview) = get(&ctx, "/expenses/overview").await;
    assert_eq!(balances(&overview), [("Anna".to_owned(), 0)]);
    assert_eq!(overview["settlements"], json!([]));
    let (_, page) = get(&ctx, "/expenses/entries").await;
    let names: Vec<&str> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["shares"][0]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Dora", "Anna"]);

    handle.commit().await.unwrap();
}

/// EX9–EX11: paging in the order of the rule, replacing, deleting.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn entries_are_listed_replaced_and_deleted() {
    let setup = setup().await;
    let (ctx, handle, audit) = context(&setup, user(2), Config::default()).await;
    for (title, day) in [
        ("alt", "2026-11-01"),
        ("neu", "2026-11-20"),
        ("mitte", "2026-11-10"),
    ] {
        let (status, _) = send(
            &ctx,
            Method::POST,
            "/expenses/entries",
            Some(groceries(900, title, day, &[1, 2, 3])),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let titles = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["title"].as_str().unwrap().to_owned())
            .collect()
    };
    let (_, page) = get(&ctx, "/expenses/entries").await;
    assert_eq!(page["total"], 3);
    assert_eq!(titles(&page), ["neu", "mitte", "alt"]);
    let (_, second) = get(&ctx, "/expenses/entries?page=2&page_size=1").await;
    assert_eq!(
        (second["total"].clone(), titles(&second)),
        (json!(3), vec!["mitte".to_owned()])
    );
    for bad in ["page_size=0", "page_size=201", "page_size=-1", "page=0"] {
        let (status, _) = get(&ctx, &format!("/expenses/entries?{bad}")).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }

    // EX10: replacing swaps the shares completely; the kind cannot change.
    let entry = page["items"][0].clone();
    let uri = format!("/expenses/entries/{}", entry["id"].as_str().unwrap());
    let (status, replaced) = send(
        &ctx,
        Method::PUT,
        &uri,
        Some(json!({
            "kind": "expense", "title": "neu (korrigiert)", "amount_cents": 1000, "payer_id": id(3),
            "spent_on": "2026-11-20", "split": "amounts",
            "shares": [{ "resident_id": id(1), "amount_cents": 400 }, { "resident_id": id(2), "amount_cents": 600 }],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(replaced["payer_id"], id(3));
    assert_eq!(shares(&replaced), [(id(1), 400), (id(2), 600)]);
    let (status, problem) = send(
        &ctx,
        Method::PUT,
        &uri,
        Some(json!({
            "kind": "transfer", "amount_cents": 1000, "payer_id": id(3), "spent_on": "2026-11-20",
            "split": "amounts", "shares": [{ "resident_id": id(1), "amount_cents": 1000 }],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(problem["meta"]["errors"][0]["path"], "kind");
    assert_eq!(problem["meta"]["errors"][0]["code"], "not_allowed");
    let (status, _) = send(
        &ctx,
        Method::PUT,
        &format!("/expenses/entries/{}", Uuid::new_v4()),
        Some(groceries(100, "x", "2026-11-20", &[1])),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Deleting removes the entry and its shares.
    let (status, _) = send(&ctx, Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(&ctx, Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, page) = get(&ctx, "/expenses/entries").await;
    assert_eq!(page["total"], 2);
    {
        let mut conn = ctx.tx().await.unwrap();
        let orphans: i64 = sqlx::query_scalar(
            "select count(*) from m_expenses_share s \
             where not exists (select 1 from m_expenses_entry e where e.id = s.entry_id)",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        assert_eq!(orphans, 0);
    }
    assert_eq!(
        audit.actions(),
        [
            "expenses.entry.created",
            "expenses.entry.created",
            "expenses.entry.created",
            "expenses.entry.updated",
            "expenses.entry.deleted"
        ]
    );
    handle.commit().await.unwrap();
}

/// The entry list reads residents (names) while it also queries the entries; both go through the
/// one request transaction. Regression: the list held its guard across the residents call and hung.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn listing_entries_does_not_lock_the_transaction_twice() {
    let setup = setup().await;
    let (ctx, handle, _) = context(&setup, user(1), Config::default()).await;
    let (status, _) = send(
        &ctx,
        Method::POST,
        "/expenses/entries",
        Some(groceries(900, "Wochenmarkt", "2026-11-20", &[1, 2])),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let listed = tokio::time::timeout(Duration::from_secs(5), get(&ctx, "/expenses/entries"))
        .await
        .expect("the entry list must not hang");
    assert_eq!(listed.0, StatusCode::OK, "{}", listed.1);
    assert_eq!(listed.1["items"][0]["payer_name"], "Anna");
    // A second lock while a guard is alive fails at once instead of waiting forever.
    let guard = handle.conn().await.unwrap();
    assert!(handle.conn().await.is_err());
    drop(guard);
    assert!(handle.conn().await.is_ok());
    handle.commit().await.unwrap();
}

/// Tenant isolation: another flat's session cannot read the rows (FORCE RLS).
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn another_tenant_sees_nothing() {
    let first = setup().await;
    let second = setup().await;
    let (ctx, handle, _) = context(&first, user(1), Config::default()).await;
    let (_, entry) = send(
        &ctx,
        Method::POST,
        "/expenses/entries",
        Some(groceries(1000, "Geheim", "2026-11-20", &[1, 2])),
    )
    .await;
    handle.commit().await.unwrap();
    let entry_id: Uuid = entry["id"].as_str().unwrap().parse().unwrap();

    // The second flat asks for the first flat's instance and row.
    let (other, handle, _) = context(&second, user(1), Config::default()).await;
    {
        let mut conn = other.tx().await.unwrap();
        assert!(
            store::get(&mut conn, first.instance, entry_id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            store::list(&mut conn, first.instance, 50, 0)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            store::flows(&mut conn, first.instance)
                .await
                .unwrap()
                .is_empty()
        );
        let shares: i64 = sqlx::query_scalar("select count(*) from m_expenses_share")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        assert_eq!(shares, 0);
    }
    handle.rollback().await.unwrap();
}

/// EX11: the instance holds at most 10 000 entries.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn the_number_of_entries_is_capped() {
    let setup = setup().await;
    let (ctx, handle, _) = context(&setup, user(1), Config::default()).await;
    {
        let mut conn = ctx.tx().await.unwrap();
        sqlx::query(
            "insert into m_expenses_entry \
               (tenant_id, instance_id, kind, title, amount_cents, payer_id, spent_on, split) \
             select $1, $2, 'expense', 'x', 100, $3, date '2026-11-20', 'equal' \
             from generate_series(1, 10000)",
        )
        .bind(setup.tenant)
        .bind(setup.instance)
        .bind(Uuid::from_u128(1))
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let (status, problem) = send(
        &ctx,
        Method::POST,
        "/expenses/entries",
        Some(groceries(100, "zu viel", "2026-11-20", &[1])),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{problem}");
    assert_eq!(problem["code"], "expenses_too_many_entries");
    handle.rollback().await.unwrap();
}

/// EG12–EG14 with real data: split by shares keeps its weights, an income mirrors an expense,
/// the statistics count expenses only, the category survives a replace.
#[tokio::test]
#[ignore = "needs FLUR_TEST_DATABASE_URL"]
async fn shares_incomes_categories_and_statistics() {
    let setup = setup().await;
    let (ctx, handle, _) = context(&setup, user(1), Config::default()).await;
    let post = |body: Value| {
        let ctx = &ctx;
        async move { send(ctx, Method::POST, "/expenses/entries", Some(body)).await }
    };

    // EG12: 10,00 in the weights 2:1 is 6,67 / 3,33, and the weights come back.
    let (status, split) = post(json!({
        "kind": "expense", "title": "Miete Anteil", "amount_cents": 1000, "payer_id": id(1),
        "spent_on": "2026-11-20", "split": "shares", "category": "rent",
        "weights": [{ "resident_id": id(2), "weight": 1 }, { "resident_id": id(1), "weight": 2 }],
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "{split}");
    assert_eq!(shares(&split), [(id(1), 667), (id(2), 333)]);
    assert_eq!(split["split"], "shares");
    assert_eq!(split["category"], "rent");
    assert_eq!(split["shares"][0]["weight"], 2);
    assert_eq!(split["shares"][1]["weight"], 1);

    // The weight range is checked, and so is the category.
    let (status, problem) = post(json!({
        "kind": "expense", "title": "x", "amount_cents": 100, "payer_id": id(1),
        "spent_on": "2026-11-20", "split": "shares",
        "weights": [{ "resident_id": id(1), "weight": 0 }],
    }))
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{problem}");
    assert_eq!(problem["meta"]["errors"][0]["path"], "weights[0].weight");
    let (status, problem) = post(json!({
        "kind": "expense", "title": "x", "amount_cents": 100, "payer_id": id(1),
        "spent_on": "2026-11-20", "split": "equal", "participants": [id(1)], "category": "pets",
    }))
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{problem}");

    // EG13: Anna receives 9,00 that belongs to all three: she owes Ben and Cem 3,00 each.
    let (status, income) = post(json!({
        "kind": "income", "title": "Kaution zurück", "amount_cents": 900, "payer_id": id(1),
        "spent_on": "2026-11-20", "split": "equal", "participants": [id(1), id(2), id(3)],
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "{income}");
    assert_eq!(income["kind"], "income");
    assert_eq!(income["category"], Value::Null);
    let (_, overview) = get(&ctx, "/expenses/overview").await;
    // An income is not spending.
    assert_eq!(overview["total_spent_cents"], 1000);
    let by_name = |name: &str| -> Value {
        overview["balances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["name"] == name)
            .unwrap()
            .clone()
    };
    // Anna: +1000 - 667 (expense) - 900 + 300 (income) = -267; Ben: -333 + 300 = -33; Cem: +300.
    assert_eq!(by_name("Anna")["balance_cents"], -267);
    assert_eq!(by_name("Ben")["balance_cents"], -33);
    assert_eq!(by_name("Cem")["balance_cents"], 300);
    // EG14: statistics of expenses only.
    assert_eq!(by_name("Anna")["paid_cents"], 1000);
    assert_eq!(by_name("Anna")["share_cents"], 667);
    assert_eq!(by_name("Ben")["paid_cents"], 0);
    assert_eq!(by_name("Ben")["share_cents"], 333);
    assert_eq!(by_name("Cem")["share_cents"], 0);
    assert_eq!(
        overview["balances"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["balance_cents"].as_i64().unwrap())
            .sum::<i64>(),
        0
    );

    // Replacing the split mode drops the weights and the category.
    let uri = format!("/expenses/entries/{}", split["id"].as_str().unwrap());
    let (status, replaced) = send(
        &ctx,
        Method::PUT,
        &uri,
        Some(json!({
            "kind": "expense", "title": "Miete Anteil", "amount_cents": 1000, "payer_id": id(1),
            "spent_on": "2026-11-20", "split": "equal", "participants": [id(1), id(2)],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(replaced["category"], Value::Null);
    assert_eq!(replaced["shares"][0]["weight"], Value::Null);
    assert_eq!(shares(&replaced), [(id(1), 500), (id(2), 500)]);
    handle.commit().await.unwrap();
}
