// SPDX-License-Identifier: MIT

//! Read endpoints of the audit trail (concept doc `audit-log`, rule A5).
//!
//! Row-level security does the scoping: inside a tenant transaction only that
//! flat's events are visible, inside the platform transaction (no tenant
//! context) only platform events. The handlers add no filter of their own.

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Utc};
use flur_module_api::{ApiError, Page, PageParams};
use serde::Serialize;
use sqlx::{FromRow, PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{db_error, platform_tx};
use crate::auth::UserCtx;
use crate::tenancy::TenantCtx;

/// One audit event as admins read it. Never contains values or free text (rule A3).
#[derive(Clone, Debug, Serialize, ToSchema, FromRow)]
pub struct AuditEventView {
    /// Sequence number (newest = largest).
    pub id: i64,
    /// When it happened.
    pub created_at: DateTime<Utc>,
    /// `user`, `kiosk` or `system`.
    pub actor_type: String,
    /// `global_admin`, `tenant_admin`, `member`, `kiosk` or `system`.
    pub actor_role: String,
    /// The actor's user or device id, if any.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub actor_id: Option<Uuid>,
    /// The resident the action was performed for, if person-related.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub subject_id: Option<Uuid>,
    /// Action key, `<area>.<entity>.<verb>`.
    pub action: String,
    /// The affected entity, if any.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub entity_id: Option<Uuid>,
}

async fn list_events(
    conn: &mut PgConnection,
    page: PageParams,
) -> Result<Page<AuditEventView>, ApiError> {
    let total: i64 = sqlx::query_scalar("select count(*) from audit_event")
        .fetch_one(&mut *conn)
        .await
        .map_err(db_error)?;
    let items: Vec<AuditEventView> = sqlx::query_as(
        "select id, created_at, actor_type, actor_role, actor_id, subject_id, action, entity_id \
         from audit_event order by created_at desc, id desc limit $1 offset $2",
    )
    .bind(page.limit())
    .bind(page.offset())
    .fetch_all(&mut *conn)
    .await
    .map_err(db_error)?;
    Ok(Page::new(items, page, u64::try_from(total).unwrap_or(0)))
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
    page: PageParams,
) -> Result<Json<Page<AuditEventView>>, ApiError> {
    let mut conn = ctx.tx().await?;
    list_events(&mut conn, page).await.map(Json)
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
    let page = list_events(&mut tx, page).await?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(page))
}
