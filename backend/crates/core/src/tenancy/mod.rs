// SPDX-License-Identifier: MIT

//! Tenancy: which tenant a request acts in and the guarantee that its data
//! never leaks (concept doc `multi-tenancy`).
//!
//! ```text
//! Identity ──► Tenancy::resolve(path tenant_id)
//!                 user:  membership exists, or global admin     ─► Principal::User
//!                 kiosk: device.tenant_id == tenant_id          ─► Principal::Kiosk
//!                 otherwise                                     ─► 404 not_found
//!           ──► authorize(principal, route action)              ─► 403 forbidden
//!           ──► ctx.tx(): BEGIN; set_config('app.tenant_id', …, true); …
//! ```
//!
//! * [`TenantCtx`] is the extractor of tenant routes; [`TenantCtx::tx`] is the
//!   only way a request touches domain tables.
//! * [`JobCtx::tenant_tx`] is its counterpart for scheduled jobs.
//! * The GUCs are transaction-local (`is_local = true`), so PgBouncer
//!   transaction mode works (rule M4).

pub mod scope;

use std::sync::Arc;

use axum::extract::{FromRef, FromRequestParts, RawPathParams};
use axum::http::request::Parts;
use chrono::{DateTime, Utc};
use flur_module_api::{
    Action, ApiError, AuditRecord, AuditRecorder, Clock, Principal, ResidentId, TenantId,
    TenantRole, TenantTx, TenantTz, TxGuard, UserId,
};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::audit::{AuditActor, CtxAuditRecorder};
use crate::auth::{Authenticator, Identity};
use crate::authz::authorize;
use scope::RouteScope;

/// The tenant row the core needs for every request.
#[derive(Clone, Debug)]
pub struct TenantInfo {
    /// Primary key.
    pub id: TenantId,
    /// URL slug.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// IANA time zone.
    pub time_zone: TenantTz,
}

#[derive(FromRow)]
struct TenantRow {
    id: TenantId,
    slug: String,
    name: String,
    timezone: String,
    archived_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct MembershipRow {
    role: String,
    resident_id: Option<flur_module_api::ResidentId>,
}

/// One membership of a user, as listed by `GET /api/v1/me`.
#[derive(Clone, Debug, FromRow)]
pub struct MembershipSummary {
    /// The tenant.
    pub tenant_id: TenantId,
    /// Its slug.
    pub slug: String,
    /// Its display name.
    pub name: String,
    /// Role string (`tenant_admin` | `member`).
    pub role: String,
    /// The linked resident, if any.
    pub resident_id: Option<flur_module_api::ResidentId>,
}

#[derive(FromRow)]
struct MembershipWithZone {
    tenant_id: TenantId,
    slug: String,
    name: String,
    role: String,
    resident_id: Option<flur_module_api::ResidentId>,
    timezone: String,
}

impl MembershipWithZone {
    fn summary(&self) -> MembershipSummary {
        MembershipSummary {
            tenant_id: self.tenant_id,
            slug: self.slug.clone(),
            name: self.name.clone(),
            role: self.role.clone(),
            resident_id: self.resident_id,
        }
    }
}

/// P9: who may enter a flat. `role` is `None` without a membership. `lives_here` binds only
/// a member (`None`: no resident linked); a tenant admin enters with or without a resident,
/// whatever its dates.
fn entry_allowed(global_admin: bool, role: Option<TenantRole>, lives_here: Option<bool>) -> bool {
    global_admin
        || role.is_some_and(|role| role == TenantRole::TenantAdmin || lives_here == Some(true))
}

/// Tenant resolution and transaction scoping. Cheap to clone; lives in the application state.
#[derive(Clone)]
pub struct Tenancy {
    pool: PgPool,
    clock: Arc<dyn Clock>,
}

pub(crate) fn parse_role(raw: &str) -> Result<TenantRole, ApiError> {
    match raw {
        "tenant_admin" => Ok(TenantRole::TenantAdmin),
        "member" => Ok(TenantRole::Member),
        other => Err(ApiError::internal(&format!(
            "unknown membership role `{other}`"
        ))),
    }
}

impl Tenancy {
    /// Creates the service.
    #[must_use]
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>) -> Self {
        Self { pool, clock }
    }

    /// The pool (for core areas whose public routes have no tenant context).
    pub(crate) fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// The injected clock.
    pub(crate) fn clock(&self) -> &dyn Clock {
        &*self.clock
    }

    /// The context for scheduled jobs.
    #[must_use]
    pub fn jobs(&self) -> JobCtx {
        JobCtx::new(self.pool.clone())
    }

    /// The tenant `raw_id` and the principal `identity` has there.
    ///
    /// # Errors
    /// `404 not_found` for a malformed or unknown id, an archived tenant, a
    /// user without membership (unless global admin) and a kiosk of another tenant.
    pub async fn resolve(
        &self,
        identity: &Identity,
        raw_id: &str,
    ) -> Result<(TenantInfo, Principal), ApiError> {
        let tenant_id: TenantId = raw_id.parse().map_err(|_| ApiError::not_found())?;
        let row: Option<TenantRow> = sqlx::query_as(
            "select id, slug, name, timezone, archived_at from tenant where id = $1",
        )
        .bind(tenant_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ApiError::internal(&e))?;
        let row = row
            .filter(|row| row.archived_at.is_none())
            .ok_or_else(ApiError::not_found)?;

        let principal = match identity {
            Identity::Device(device) => {
                if device.tenant_id != tenant_id {
                    return Err(ApiError::not_found());
                }
                Principal::Kiosk {
                    kiosk_id: device.kiosk_id,
                    tenant_id,
                }
            }
            Identity::User(user) => {
                let membership: Option<MembershipRow> = sqlx::query_as(
                    "select role::text as role, resident_id from membership \
                     where tenant_id = $1 and user_id = $2",
                )
                .bind(tenant_id)
                .bind(user.user_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ApiError::internal(&e))?;
                let (role, resident) = match membership {
                    Some(m) => (Some(parse_role(&m.role)?), m.resident_id),
                    None => (None, None),
                };
                let (allowed, acting) = self
                    .entry(tenant_id, user.global_admin, role, resident, &row.timezone)
                    .await?;
                if !allowed {
                    return Err(ApiError::not_found());
                }
                Principal::User {
                    user_id: user.user_id,
                    global_admin: user.global_admin,
                    role,
                    resident: acting,
                }
            }
        };
        let time_zone = TenantTz::parse(&row.timezone)
            .map_err(|e| ApiError::internal(&format!("tenant {tenant_id}: {e}")))?;
        Ok((
            TenantInfo {
                id: row.id,
                slug: row.slug,
                name: row.name,
                time_zone,
            },
            principal,
        ))
    }

    /// P9 for a user outside a request (re-check of open realtime streams, RT5): reads the
    /// current membership and applies the same rule as [`Self::resolve`].
    pub(crate) async fn may_enter(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
        global_admin: bool,
    ) -> Result<bool, ApiError> {
        let row: Option<(Option<String>, Option<ResidentId>, String)> = sqlx::query_as(
            "select m.role::text, m.resident_id, t.timezone from tenant t \
             left join membership m on m.tenant_id = t.id and m.user_id = $2 \
             where t.id = $1 and t.archived_at is null",
        )
        .bind(tenant_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ApiError::internal(&e))?;
        let Some((role, resident, timezone)) = row else {
            return Ok(false);
        };
        let role = role.as_deref().map(parse_role).transpose()?;
        Ok(self
            .entry(tenant_id, global_admin, role, resident, &timezone)
            .await?
            .0)
    }

    /// P9 and the actor: whether the user may enter, and the resident they act as, which is
    /// the linked one only while it lives in the flat.
    async fn entry(
        &self,
        tenant_id: TenantId,
        global_admin: bool,
        role: Option<TenantRole>,
        resident: Option<ResidentId>,
        timezone: &str,
    ) -> Result<(bool, Option<ResidentId>), ApiError> {
        let lives_here = match resident {
            Some(resident) => Some(self.lives_here(tenant_id, resident, timezone).await?),
            None => None,
        };
        Ok((
            entry_allowed(global_admin, role, lives_here),
            resident.filter(|_| lives_here == Some(true)),
        ))
    }

    /// The memberships of a user in non-archived tenants, ordered by tenant name.
    ///
    /// # Errors
    /// Database errors (as internal errors).
    pub async fn memberships_of(
        &self,
        user_id: flur_module_api::UserId,
        global_admin: bool,
    ) -> Result<Vec<MembershipSummary>, ApiError> {
        let rows: Vec<(MembershipSummary, String)> = sqlx::query_as::<_, MembershipWithZone>(
            "select m.tenant_id, t.slug, t.name, m.role::text as role, m.resident_id, \
                    t.timezone \
             from membership m join tenant t on t.id = m.tenant_id \
             where m.user_id = $1 and t.archived_at is null \
             order by t.name, t.id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ApiError::internal(&e))?
        .into_iter()
        .map(|row| (row.summary(), row.timezone))
        .collect();
        let mut visible = Vec::with_capacity(rows.len());
        for (summary, timezone) in rows {
            // P9, the same rule as `resolve`.
            let role = Some(parse_role(&summary.role)?);
            if self
                .entry(
                    summary.tenant_id,
                    global_admin,
                    role,
                    summary.resident_id,
                    &timezone,
                )
                .await?
                .0
            {
                visible.push(summary);
            }
        }
        Ok(visible)
    }

    /// Whether `resident` lives in the flat today (the resident table is RLS-bound,
    /// so the check runs in a tenant-scoped transaction).
    async fn lives_here(
        &self,
        tenant_id: TenantId,
        resident: ResidentId,
        timezone: &str,
    ) -> Result<bool, ApiError> {
        let zone = TenantTz::parse(timezone)
            .map_err(|e| ApiError::internal(&format!("tenant {tenant_id}: {e}")))?;
        let today = self.clock.today_in(zone);
        let mut tx = begin_scoped(&self.pool, tenant_id, None)
            .await
            .map_err(|e| ApiError::internal(&e))?;
        let lives: bool = sqlx::query_scalar(
            "select exists(select 1 from residency where resident_id = $1 \
             and entry_date <= $2 and (exit_date is null or exit_date > $2))",
        )
        .bind(resident)
        .bind(today)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| ApiError::internal(&e))?;
        Ok(lives)
    }
}

/// Opens a transaction with the tenant GUCs set (transaction-local).
async fn begin_scoped(
    pool: &PgPool,
    tenant_id: TenantId,
    actor_id: Option<Uuid>,
) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "select set_config('app.tenant_id', $1, true), set_config('app.actor_id', $2, true)",
    )
    .bind(tenant_id.to_string())
    .bind(actor_id.map(|id| id.to_string()).unwrap_or_default())
    .execute(&mut *tx)
    .await?;
    Ok(tx)
}

/// The tenant-scoped context of one core request. Cheap to clone.
///
/// Extracting it authenticates the caller, resolves the tenant from the path
/// (`404` when the caller may not enter it) and authorizes the route's
/// declared action (`403`).
#[derive(Clone)]
pub struct TenantCtx(Arc<TenantCtxInner>);

struct TenantCtxInner {
    tenant: TenantInfo,
    principal: Principal,
    clock: Arc<dyn Clock>,
    pool: PgPool,
    scope: Arc<RouteScope>,
}

impl TenantCtx {
    /// The tenant.
    #[must_use]
    pub fn tenant_id(&self) -> TenantId {
        self.0.tenant.id
    }

    /// The tenant (slug, name, time zone).
    #[must_use]
    pub fn tenant(&self) -> &TenantInfo {
        &self.0.tenant
    }

    /// The caller, relative to this tenant.
    #[must_use]
    pub fn principal(&self) -> &Principal {
        &self.0.principal
    }

    /// The tenant's time zone.
    #[must_use]
    pub fn time_zone(&self) -> TenantTz {
        self.0.tenant.time_zone
    }

    /// The injected clock.
    #[must_use]
    pub fn clock(&self) -> &dyn Clock {
        &*self.0.clock
    }

    /// The injected clock as a shareable handle.
    #[must_use]
    pub fn clock_handle(&self) -> Arc<dyn Clock> {
        Arc::clone(&self.0.clock)
    }

    /// "Today" in the tenant's time zone.
    #[must_use]
    pub fn today(&self) -> chrono::NaiveDate {
        self.0.clock.today_in(self.0.tenant.time_zone)
    }

    /// The audit actor of this request.
    #[must_use]
    pub fn actor(&self) -> AuditActor {
        AuditActor::from_principal(&self.0.principal)
    }

    /// Checks an action decided by the handler (e.g. a person-related action
    /// after loading the object, rule P3). The route's declared action was
    /// already authorized by the extractor.
    ///
    /// # Errors
    /// `403 forbidden`.
    pub fn authorize(&self, action: &Action) -> Result<(), ApiError> {
        authorize(&self.0.principal, action).map_err(ApiError::from)
    }

    /// The request's transaction with `app.tenant_id` / `app.actor_id` set, so
    /// FORCE RLS applies. Opened on first use; committed by the core after a
    /// successful response and rolled back otherwise.
    ///
    /// # Errors
    /// Database errors (as internal errors).
    pub async fn tx(&self) -> Result<TxGuard, ApiError> {
        let inner = &self.0;
        let handle = inner
            .scope
            .tx
            .get_or_try_init(|| async {
                begin_scoped(&inner.pool, inner.tenant.id, self.actor().id())
                    .await
                    .map(TenantTx::new)
                    .map_err(|e| ApiError::internal(&e))
            })
            .await?;
        handle.conn().await
    }

    /// The request's transaction handle (opened on first use), for services that bind to it.
    ///
    /// # Errors
    /// Database errors (as internal errors).
    pub(crate) async fn tx_handle(&self) -> Result<TenantTx, ApiError> {
        drop(self.tx().await?);
        self.0
            .scope
            .tx
            .get()
            .cloned()
            .ok_or_else(|| ApiError::internal("transaction was not opened"))
    }

    /// Records an audit event in the request's transaction.
    ///
    /// # Errors
    /// Database errors, malformed action keys.
    pub async fn record_audit(&self, record: AuditRecord) -> Result<(), ApiError> {
        CtxAuditRecorder::new(self.clone()).record(record).await
    }

    /// The module-contract recorder for this request.
    #[must_use]
    pub fn audit_recorder(&self) -> Arc<dyn AuditRecorder> {
        Arc::new(CtxAuditRecorder::new(self.clone()))
    }
}

impl<S> FromRequestParts<S> for TenantCtx
where
    S: Send + Sync,
    Authenticator: FromRef<S>,
    Tenancy: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let scope = RouteScope::from_parts(parts)?;
        let raw_tenant_id = RawPathParams::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::not_found())?
            .iter()
            .find(|(key, _)| *key == "tenant_id")
            .map(|(_, value)| value.to_owned())
            .ok_or_else(|| ApiError::internal("tenant route without {tenant_id}"))?;

        // 401 before 404 before 403: unauthenticated callers learn nothing about tenants.
        let identity = Identity::from_request_parts(parts, state).await?;
        let tenancy = Tenancy::from_ref(state);
        let (tenant, principal) = tenancy.resolve(&identity, &raw_tenant_id).await?;
        authorize(&principal, &scope.action()).map_err(ApiError::from)?;
        scope.mark_authorized();
        Ok(Self(Arc::new(TenantCtxInner {
            tenant,
            principal,
            clock: Arc::clone(&tenancy.clock),
            pool: tenancy.pool.clone(),
            scope,
        })))
    }
}

/// Context of scheduled jobs: the only way a job touches tenant data (rule J3).
#[derive(Clone)]
pub struct JobCtx {
    pool: PgPool,
}

impl JobCtx {
    /// Creates the context.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// A transaction scoped to `tenant_id` (`app.tenant_id` set, no actor).
    /// The caller commits or rolls back through the returned handle.
    ///
    /// # Errors
    /// Database errors (as internal errors).
    pub async fn tenant_tx(&self, tenant_id: TenantId) -> Result<TenantTx, ApiError> {
        begin_scoped(&self.pool, tenant_id, None)
            .await
            .map(TenantTx::new)
            .map_err(|e| ApiError::internal(&e))
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeZone, Utc};
    use flur_module_api::time::FakeClock;

    use crate::auth::AuthUser;

    use super::*;

    // R6, R6b, R6c, R6e: the entry rule P9.
    #[test]
    fn entry_rule() {
        use TenantRole::{Member, TenantAdmin};
        // (global admin, role, linked resident lives here, allowed)
        let cases = [
            (false, None, None, false),
            (false, Some(Member), Some(true), true),
            (false, Some(Member), Some(false), false),
            (false, Some(Member), None, false),
            (false, Some(TenantAdmin), Some(true), true),
            (false, Some(TenantAdmin), Some(false), true),
            (false, Some(TenantAdmin), None, true),
            (true, None, None, true),
            (true, Some(Member), Some(false), true),
        ];
        for (global_admin, role, lives_here, allowed) in cases {
            assert_eq!(
                entry_allowed(global_admin, role, lives_here),
                allowed,
                "{global_admin} {role:?} {lives_here:?}"
            );
        }
    }

    // R6c, R6d, R6e: a member from the move-out day on, in the flat's time zone, and only in
    // that flat; a tenant admin keeps the flat.
    // Run with an empty database that has the core migration applied.
    #[tokio::test]
    #[ignore = "needs FLUR_TEST_DATABASE_URL"]
    async fn a_member_loses_the_flat_on_the_move_out_day() {
        let url = std::env::var("FLUR_TEST_DATABASE_URL").expect("FLUR_TEST_DATABASE_URL");
        let pool = PgPool::connect(&url).await.expect("database");
        // 23:30 UTC on 25 Nov is already 26 Nov in Berlin.
        let clock = FakeClock::new(Utc.with_ymd_and_hms(2026, 11, 25, 23, 30, 0).unwrap());
        let tenancy = Tenancy::new(pool.clone(), Arc::new(clock));
        let day = |d: &str| d.parse::<NaiveDate>().unwrap();
        let tenant = flat(&pool).await;
        let other = flat(&pool).await;

        // (role, entry, exit, may enter, acts as the linked resident)
        let cases = [
            ("member", "2026-01-01", None, true, true),
            ("member", "2026-01-01", Some("2026-11-27"), true, true),
            ("member", "2026-01-01", Some("2026-11-26"), false, false),
            ("member", "2026-01-01", Some("2026-09-01"), false, false),
            ("member", "2027-01-01", None, false, false),
            (
                "tenant_admin",
                "2026-01-01",
                Some("2026-09-01"),
                true,
                false,
            ),
            ("tenant_admin", "2027-01-01", None, true, false),
            ("tenant_admin", "2026-01-01", None, true, true),
        ];
        for (role, entry, exit, allowed, acts) in cases {
            let resident: ResidentId = sqlx::query_scalar(
                "insert into resident (tenant_id, first_name, last_name) \
                 values ($1, 'A', 'B') returning id",
            )
            .bind(tenant)
            .fetch_one(&pool)
            .await
            .unwrap();
            sqlx::query(
                "insert into residency (tenant_id, resident_id, entry_date, exit_date) \
                 values ($1, $2, $3, $4)",
            )
            .bind(tenant)
            .bind(resident)
            .bind(day(entry))
            .bind(exit.map(day))
            .execute(&pool)
            .await
            .unwrap();
            let user: UserId = sqlx::query_scalar(
                "insert into app_user (oidc_sub) values (gen_random_uuid()::text) returning id",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            sqlx::query(
                "insert into membership (tenant_id, user_id, role, resident_id) \
                 values ($1, $2, $3::tenant_role, $4)",
            )
            .bind(tenant)
            .bind(user)
            .bind(role)
            .bind(resident)
            .execute(&pool)
            .await
            .unwrap();

            let case = format!("{role} {entry} {exit:?}");
            let may = tenancy.may_enter(tenant, user, false).await.unwrap();
            assert_eq!(may, allowed, "{case}");
            let listed = tenancy.memberships_of(user, false).await.unwrap();
            assert_eq!(listed.len(), usize::from(allowed), "{case}");
            let identity = Identity::User(AuthUser {
                user_id: user,
                global_admin: false,
                email: None,
                email_unverified: false,
                display_name: None,
                locale: None,
            });
            match tenancy.resolve(&identity, &tenant.to_string()).await {
                Ok((
                    _,
                    Principal::User {
                        resident: acting, ..
                    },
                )) => {
                    assert!(allowed, "{case}");
                    assert_eq!(acting, acts.then_some(resident), "{case}");
                }
                Ok(_) => panic!("{case}: not a user principal"),
                Err(_) => assert!(!allowed, "{case}"),
            }
            assert!(!tenancy.may_enter(other, user, false).await.unwrap());
            assert!(tenancy.may_enter(tenant, user, true).await.unwrap());
        }
        for id in [tenant, other] {
            sqlx::query("delete from membership where tenant_id = $1")
                .bind(id)
                .execute(&pool)
                .await
                .unwrap();
        }
    }

    async fn flat(pool: &PgPool) -> TenantId {
        sqlx::query_scalar(
            "insert into tenant (slug, name, timezone) \
             values ('p9-' || substr(gen_random_uuid()::text, 1, 8), 'Flat', 'Europe/Berlin') \
             returning id",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }
}
