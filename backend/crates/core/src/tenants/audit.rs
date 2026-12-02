// SPDX-License-Identifier: MIT
// explicit tenant filter: `membership` and `kiosk_device` are platform tables without RLS
// (multi-tenancy rule M2), so their joins filter by tenant_id by hand.

//! Read endpoints of the audit trail (concept doc `audit-log`, rule A5).
//!
//! Row-level security does the scoping: inside a tenant transaction only that
//! flat's events are visible, inside the platform transaction (no tenant
//! context) only platform events. The handlers add no filter of their own.
//!
//! The log stores ids only; names are resolved on every read (rule A6).

use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Utc};
use flur_module_api::{ApiError, Page, PageParams, TenantId};
use serde::Serialize;
use sqlx::{FromRow, PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{ResidentsProvider, db_error, platform_tx};
use crate::auth::UserCtx;
use crate::tenancy::TenantCtx;

/// One audit event as admins read it. Never contains changed values (rule A3); names
/// are resolved on read (rule A6).
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AuditEventView {
    /// Sequence number (newest = largest).
    pub id: i64,
    /// When it happened.
    pub created_at: DateTime<Utc>,
    /// `user`, `kiosk` or `system`.
    pub actor_type: String,
    /// `global_admin`, `tenant_admin`, `member`, `kiosk` or `system`.
    pub actor_role: String,
    /// The actor's user or device id, if any. Withheld for global admins in a flat's log.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub actor_id: Option<Uuid>,
    /// Current name of the account or kiosk device; absent for the system, for a record
    /// that no longer exists and for global admins in a flat's log.
    pub actor_name: Option<String>,
    /// The resident the action was performed for, if person-related.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub subject_id: Option<Uuid>,
    /// Current name of that resident, only if the actor is not that resident.
    pub subject_name: Option<String>,
    /// Action key, `<area>.<entity>.<verb>`.
    pub action: String,
    /// The affected entity, if any.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub entity_id: Option<Uuid>,
}

/// A stored event with what the joins know about its actor.
#[derive(FromRow)]
struct AuditRow {
    id: i64,
    created_at: DateTime<Utc>,
    actor_type: String,
    actor_role: String,
    actor_id: Option<Uuid>,
    subject_id: Option<Uuid>,
    action: String,
    entity_id: Option<Uuid>,
    user_name: Option<String>,
    kiosk_name: Option<String>,
    actor_resident_id: Option<Uuid>,
}

/// Whose log is being read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Tenant,
    Platform,
}

impl AuditRow {
    /// Applies rule A6. `residents` holds the names of the flat's residents.
    fn into_view(self, scope: Scope, residents: &HashMap<Uuid, String>) -> AuditEventView {
        // A flat learns that the operator acted, not which person it was.
        let anonymous = scope == Scope::Tenant && self.actor_role == "global_admin";
        let subject_name = self
            .subject_id
            .filter(|id| Some(*id) != self.actor_resident_id)
            .and_then(|id| residents.get(&id).cloned());
        AuditEventView {
            id: self.id,
            created_at: self.created_at,
            actor_name: self.user_name.or(self.kiosk_name).filter(|_| !anonymous),
            actor_id: self.actor_id.filter(|_| !anonymous),
            actor_type: self.actor_type,
            actor_role: self.actor_role,
            subject_id: self.subject_id,
            subject_name,
            action: self.action,
            entity_id: self.entity_id,
        }
    }
}

/// One page of the events visible on `conn`. `tenant` is the flat of a tenant request.
async fn list_rows(
    conn: &mut PgConnection,
    tenant: Option<TenantId>,
    page: PageParams,
) -> Result<(Vec<AuditRow>, u64), ApiError> {
    let total: i64 = sqlx::query_scalar("select count(*) from audit_event")
        .fetch_one(&mut *conn)
        .await
        .map_err(db_error)?;
    let rows: Vec<AuditRow> = sqlx::query_as(
        "select e.id, e.created_at, e.actor_type, e.actor_role, e.actor_id, e.subject_id, \
           e.action, e.entity_id, \
           coalesce(nullif(trim(u.display_name), ''), u.email) as user_name, \
           k.name as kiosk_name, m.resident_id as actor_resident_id \
         from audit_event e \
         left join app_user u on e.actor_type = 'user' and u.id = e.actor_id \
         left join kiosk_device k \
           on e.actor_type = 'kiosk' and k.id = e.actor_id and k.tenant_id = $3 \
         left join membership m \
           on e.actor_type = 'user' and m.user_id = e.actor_id and m.tenant_id = $3 \
         order by e.created_at desc, e.id desc limit $1 offset $2",
    )
    .bind(page.limit())
    .bind(page.offset())
    .bind(tenant)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_error)?;
    Ok((rows, u64::try_from(total).unwrap_or(0)))
}

fn into_page(
    (rows, total): (Vec<AuditRow>, u64),
    scope: Scope,
    residents: &HashMap<Uuid, String>,
    page: PageParams,
) -> Page<AuditEventView> {
    let items = rows
        .into_iter()
        .map(|row| row.into_view(scope, residents))
        .collect();
    Page::new(items, page, total)
}

/// The audit trail of the flat, newest first (tenant admins).
#[utoipa::path(
    get,
    path = "/api/v1/tenants/{tenant_id}/audit", operation_id = "listTenantAudit",
    params(("tenant_id" = String, Path, description = "The flat"), PageParams),
    responses(
        (status = 200, description = "A page of events", body = Page<AuditEventView>),
        (status = 403, description = "Not a tenant admin", body = flur_module_api::Problem),
    ),
    tag = "audit"
)]
pub async fn list_tenant(
    ctx: TenantCtx,
    State(residents): State<Arc<dyn ResidentsProvider>>,
    page: PageParams,
) -> Result<Json<Page<AuditEventView>>, ApiError> {
    let rows = {
        let mut conn = ctx.tx().await?;
        list_rows(&mut conn, Some(ctx.tenant_id()), page).await?
    };
    let names: HashMap<Uuid, String> = residents
        .reader(&ctx)
        .await?
        .list()
        .await?
        .into_iter()
        .map(|resident| (resident.id.as_uuid(), resident.display_name))
        .collect();
    Ok(Json(into_page(rows, Scope::Tenant, &names, page)))
}

/// The platform events, newest first (global admins).
#[utoipa::path(
    get,
    path = "/api/v1/admin/audit", operation_id = "listPlatformAudit", params(PageParams),
    responses(
        (status = 200, description = "A page of platform events", body = Page<AuditEventView>),
        (status = 403, description = "Not a global admin", body = flur_module_api::Problem),
    ),
    tag = "audit"
)]
pub async fn list_platform(
    _ctx: UserCtx,
    State(pool): State<PgPool>,
    page: PageParams,
) -> Result<Json<Page<AuditEventView>>, ApiError> {
    let mut tx = platform_tx(&pool).await?;
    let rows = list_rows(&mut tx, None, page).await?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(into_page(
        rows,
        Scope::Platform,
        &HashMap::new(),
        page,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(actor_type: &str, actor_role: &str) -> AuditRow {
        AuditRow {
            id: 1,
            created_at: DateTime::<Utc>::UNIX_EPOCH,
            actor_type: actor_type.to_owned(),
            actor_role: actor_role.to_owned(),
            actor_id: Some(Uuid::from_u128(1)),
            subject_id: None,
            action: "chores.assignment.completed".to_owned(),
            entity_id: None,
            user_name: (actor_type == "user").then(|| "Anna".to_owned()),
            kiosk_name: (actor_type == "kiosk").then(|| "Flur".to_owned()),
            actor_resident_id: None,
        }
    }

    // A6: who the actor is called, per log.
    #[test]
    fn actors_are_named_except_global_admins_in_a_flats_log() {
        let cases = [
            ("user", "member", Scope::Tenant, Some("Anna")),
            ("user", "tenant_admin", Scope::Tenant, Some("Anna")),
            ("kiosk", "kiosk", Scope::Tenant, Some("Flur")),
            ("user", "global_admin", Scope::Tenant, None),
            ("user", "global_admin", Scope::Platform, Some("Anna")),
            ("system", "system", Scope::Tenant, None),
        ];
        for (actor_type, role, scope, name) in cases {
            let view = row(actor_type, role).into_view(scope, &HashMap::new());
            assert_eq!(view.actor_name.as_deref(), name, "{role} {scope:?}");
            let withheld = role == "global_admin" && scope == Scope::Tenant;
            assert_eq!(view.actor_id.is_none(), withheld, "{role} {scope:?}");
        }
    }

    // A6: "for whom" is named only when it adds something.
    #[test]
    fn subjects_are_named_unless_they_are_the_actor() {
        let (own, other, gone) = (Uuid::from_u128(2), Uuid::from_u128(3), Uuid::from_u128(4));
        let residents = HashMap::from([(own, "Anna".to_owned()), (other, "Ben".to_owned())]);
        let cases = [
            (Some(other), Some(own), Some("Ben")),
            (Some(other), None, Some("Ben")),
            (Some(own), Some(own), None),
            (Some(gone), None, None),
            (None, None, None),
        ];
        for (subject, actor_resident, name) in cases {
            let mut event = row("user", "member");
            event.subject_id = subject;
            event.actor_resident_id = actor_resident;
            let view = event.into_view(Scope::Tenant, &residents);
            assert_eq!(view.subject_name.as_deref(), name, "{subject:?}");
        }
    }

    // A6: the joins run, resolve this flat's kiosk and never another flat's.
    #[tokio::test]
    #[ignore = "needs FLUR_TEST_DATABASE_URL"]
    async fn names_are_joined_within_the_flat_only() {
        use sqlx::Connection;

        let url = std::env::var("FLUR_TEST_DATABASE_URL").expect("FLUR_TEST_DATABASE_URL");
        let mut conn = PgConnection::connect(&url).await.expect("database");
        let mut tx = conn.begin().await.unwrap();
        let user: Uuid = sqlx::query_scalar(
            "insert into app_user (oidc_sub, display_name) values ('a6-user', 'Anna') returning id",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        let mut flats = Vec::new();
        let mut kiosks = Vec::new();
        for slug in ["a6-own", "a6-other"] {
            let flat: TenantId = sqlx::query_scalar(
                "insert into tenant (slug, name, timezone) values ($1, 'F', 'Europe/Berlin') \
                 returning id",
            )
            .bind(slug)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
            let kiosk: Uuid = sqlx::query_scalar(
                "insert into kiosk_device (tenant_id, name, created_by) values ($1, $2, $3) \
                 returning id",
            )
            .bind(flat)
            .bind(slug)
            .bind(user)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
            flats.push(flat);
            kiosks.push(kiosk);
        }
        sqlx::query("select set_config('app.tenant_id', $1, true)")
            .bind(flats[0].to_string())
            .execute(&mut *tx)
            .await
            .unwrap();
        for (actor_type, actor, role) in [
            ("user", user, "member"),
            ("kiosk", kiosks[0], "kiosk"),
            ("kiosk", kiosks[1], "kiosk"),
        ] {
            sqlx::query(
                "insert into audit_event (tenant_id, actor_type, actor_id, actor_role, action) \
                 values ($1, $2, $3, $4, 'view.layout.changed')",
            )
            .bind(flats[0])
            .bind(actor_type)
            .bind(actor)
            .bind(role)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        let page = PageParams::default();
        let (rows, _) = list_rows(&mut tx, Some(flats[0]), page).await.unwrap();
        // Same instant, so newest id first.
        let names: Vec<_> = rows
            .into_iter()
            .map(|r| r.into_view(Scope::Tenant, &HashMap::new()).actor_name)
            .collect();
        assert_eq!(
            names,
            [None, Some("a6-own".to_owned()), Some("Anna".to_owned())]
        );
    }
}
