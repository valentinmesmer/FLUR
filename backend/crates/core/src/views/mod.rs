// SPDX-License-Identifier: MIT

//! Views: what is shown where (concept doc `views`).
//!
//! * the **tenant view** (one per tenant, edited by tenant admins) is what kiosks
//!   show and what users without a personal view see;
//! * a **personal view** (at most one per user and tenant) belongs to its user.
//!
//! Disabled instances stay in documents and are listed in `skipped` so clients
//! do not render them (V2, V4); deleting an instance removes it from every
//! document in the same transaction ([`remove_instance`], V5).

pub mod domain;

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::{Extension, FromRef, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use flur_module_api::{
    Action, ApiError, ApiJson, AuditRecord, InstanceId, Principal, TenantId, UserId,
};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgConnection;
use std::sync::Arc;
use utoipa::ToSchema;

use crate::auth::Authenticator;
use crate::authz::router::{CoreRouter, CoreRoutes};
use crate::events::EventKind;
use crate::instances::{Instances, store as instance_store};
use crate::tenancy::scope::RouteScope;
use crate::tenancy::{Tenancy, TenantCtx};
pub use domain::{KioskSettings, Size, Theme, ViewDocument, ViewItem, ViewKind};
use domain::{KnownInstances, validate};

/// Where a returned view comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ViewSource {
    /// The tenant view.
    Tenant,
    /// The caller's personal view.
    Personal,
}

/// A view as returned by the API.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ViewDto {
    /// Tenant view or personal view.
    pub source: ViewSource,
    /// The document.
    pub document: ViewDocument,
    /// Items whose instance is disabled or unavailable: kept, but not rendered (V2).
    pub skipped: Vec<InstanceId>,
    /// Last change; `null` while the tenant never saved a view. The editor
    /// compares it with `created_at` of instances to mark new ones (V3, V6).
    pub updated_at: Option<DateTime<Utc>>,
}

struct Stored {
    document: ViewDocument,
    updated_at: DateTime<Utc>,
}

fn db(error: &sqlx::Error) -> ApiError {
    ApiError::internal(error)
}

fn parse(value: Value) -> Result<ViewDocument, ApiError> {
    serde_json::from_value(value).map_err(|e| ApiError::internal(&format!("stored view: {e}")))
}

async fn load(conn: &mut PgConnection, user: Option<UserId>) -> Result<Option<Stored>, ApiError> {
    let row: Option<(Value, DateTime<Utc>)> = match user {
        None => {
            sqlx::query_as("select document, updated_at from view_layout where user_id is null")
                .fetch_optional(conn)
                .await
        }
        Some(user) => {
            sqlx::query_as("select document, updated_at from view_layout where user_id = $1")
                .bind(user)
                .fetch_optional(conn)
                .await
        }
    }
    .map_err(|e| db(&e))?;
    row.map(|(document, updated_at)| {
        Ok(Stored {
            document: parse(document)?,
            updated_at,
        })
    })
    .transpose()
}

async fn instance_flags(conn: &mut PgConnection) -> Result<HashMap<InstanceId, bool>, ApiError> {
    Ok(instance_store::list(conn)
        .await?
        .into_iter()
        .map(|row| (row.instance.id, row.instance.enabled && row.type_enabled))
        .collect())
}

async fn save(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    user: Option<UserId>,
    document: &ViewDocument,
) -> Result<DateTime<Utc>, ApiError> {
    let value = serde_json::to_value(document).map_err(|e| ApiError::internal(&e))?;
    match user {
        None => {
            sqlx::query_scalar(
                "insert into view_layout (tenant_id, document) values ($1, $2) \
             on conflict (tenant_id) where user_id is null \
             do update set document = excluded.document, updated_at = now() \
             returning updated_at",
            )
            .bind(tenant_id)
            .bind(value)
            .fetch_one(conn)
            .await
        }
        Some(user) => {
            sqlx::query_scalar(
                "insert into view_layout (tenant_id, user_id, document) values ($1, $2, $3) \
             on conflict (tenant_id, user_id) where user_id is not null \
             do update set document = excluded.document, updated_at = now() \
             returning updated_at",
            )
            .bind(tenant_id)
            .bind(user)
            .bind(value)
            .fetch_one(conn)
            .await
        }
    }
    .map_err(|e| db(&e))
}

/// Removes a deleted instance from every document of the tenant (V5).
///
/// # Errors
/// Database errors.
pub async fn remove_instance(conn: &mut PgConnection, id: InstanceId) -> Result<(), ApiError> {
    sqlx::query(
        "update view_layout set updated_at = now(), document = jsonb_set(document, '{items}', \
           coalesce((select jsonb_agg(item) from jsonb_array_elements(document->'items') item \
                     where item->>'instance_id' <> $1), '[]'::jsonb)) \
         where exists (select 1 from jsonb_array_elements(document->'items') item \
                       where item->>'instance_id' = $1)",
    )
    .bind(id.to_string())
    .execute(conn)
    .await
    .map_err(|e| db(&e))?;
    Ok(())
}

fn tenant_default() -> ViewDocument {
    ViewDocument {
        items: Vec::new(),
        kiosk: Some(KioskSettings::default()),
    }
}

fn dto(
    source: ViewSource,
    mut document: ViewDocument,
    updated_at: Option<DateTime<Utc>>,
    flags: &HashMap<InstanceId, bool>,
    keep_kiosk: bool,
) -> ViewDto {
    if source == ViewSource::Tenant && keep_kiosk && document.kiosk.is_none() {
        document.kiosk = Some(KioskSettings::default());
    }
    if !keep_kiosk {
        document.kiosk = None;
    }
    let skipped = document
        .items
        .iter()
        .filter(|item| !flags.get(&item.instance_id).copied().unwrap_or(false))
        .map(|item| item.instance_id)
        .collect();
    ViewDto {
        source,
        document,
        skipped,
        updated_at,
    }
}

async fn tenant_view(conn: &mut PgConnection, keep_kiosk: bool) -> Result<ViewDto, ApiError> {
    let stored = load(conn, None).await?;
    let flags = instance_flags(conn).await?;
    let (document, updated_at) = match stored {
        Some(s) => (s.document, Some(s.updated_at)),
        None => (tenant_default(), None),
    };
    Ok(dto(
        ViewSource::Tenant,
        document,
        updated_at,
        &flags,
        keep_kiosk,
    ))
}

/// The user of a request; kiosks have none.
fn user_of(principal: &Principal) -> Option<UserId> {
    match principal {
        Principal::User { user_id, .. } => Some(*user_id),
        Principal::Kiosk { .. } => None,
    }
}

/// Personal-view endpoints need a user (R5): a kiosk is `403`.
fn require_user(principal: &Principal) -> Result<UserId, ApiError> {
    user_of(principal)
        .ok_or_else(|| ApiError::forbidden().with_detail("this endpoint needs a user"))
}

/// The tenant view.
#[utoipa::path(
    get,
    path = "/api/v1/tenants/{tenant_id}/views/tenant", operation_id = "getTenantView",
    params(("tenant_id" = Uuid, Path, description = "Tenant id")),
    responses((status = 200, description = "The tenant view", body = ViewDto)),
    tag = "views"
)]
pub async fn get_tenant_view(ctx: TenantCtx) -> Result<Json<ViewDto>, ApiError> {
    let mut conn = ctx.tx().await?;
    tenant_view(&mut conn, true).await.map(Json)
}

/// Replaces the tenant view (including kiosk settings).
#[utoipa::path(
    put,
    path = "/api/v1/tenants/{tenant_id}/views/tenant", operation_id = "putTenantView",
    params(("tenant_id" = Uuid, Path, description = "Tenant id")),
    request_body = ViewDocument,
    responses(
        (status = 200, description = "Stored", body = ViewDto),
        (status = 422, description = "`validation_failed` with item paths", body = flur_module_api::Problem),
    ),
    tag = "views"
)]
pub async fn put_tenant_view(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    ApiJson(document): ApiJson<ViewDocument>,
) -> Result<Json<ViewDto>, ApiError> {
    let result = {
        let mut conn = ctx.tx().await?;
        let previous = load(&mut conn, None).await?;
        let flags = instance_flags(&mut conn).await?;
        let present: HashSet<InstanceId> = previous
            .iter()
            .flat_map(|s| s.document.items.iter().map(|i| i.instance_id))
            .collect();
        validate(
            &document,
            ViewKind::Tenant,
            &KnownInstances {
                all: &flags,
                already_in_view: &present,
            },
        )
        .map_err(ApiError::from)?;
        let mut document = document;
        // Keep the kiosk settings when the editor leaves them out.
        if document.kiosk.is_none() {
            document.kiosk = Some(previous.and_then(|s| s.document.kiosk).unwrap_or_default());
        }
        let updated_at = save(&mut conn, ctx.tenant_id(), None, &document).await?;
        dto(ViewSource::Tenant, document, Some(updated_at), &flags, true)
    };
    audit_and_notify(&ctx, &instances, &scope, "views.view.updated", true).await?;
    Ok(Json(result))
}

async fn audit_and_notify(
    ctx: &TenantCtx,
    instances: &Instances,
    scope: &RouteScope,
    action: &str,
    tenant_wide: bool,
) -> Result<(), ApiError> {
    ctx.record_audit(AuditRecord {
        action: action.to_owned(),
        instance_id: None,
        entity_id: None,
        subject: None,
    })
    .await?;
    // Committed here so that `view.changed` (tenant-wide changes only) is delivered after the commit (RT1).
    let request = instances.tenant_context(ctx, scope).await?;
    if tenant_wide {
        request.push(EventKind::ViewChanged {
            scope: "tenant".to_owned(),
        });
    }
    instances.factory().finish(&request, true).await
}

/// The caller's personal view, or the tenant view when there is none.
#[utoipa::path(
    get,
    path = "/api/v1/tenants/{tenant_id}/views/me", operation_id = "getMyView",
    params(("tenant_id" = Uuid, Path, description = "Tenant id")),
    responses((status = 200, description = "Personal view or the tenant view as fallback", body = ViewDto)),
    tag = "views"
)]
pub async fn get_my_view(ctx: TenantCtx) -> Result<Json<ViewDto>, ApiError> {
    let kiosk = matches!(ctx.principal(), Principal::Kiosk { .. });
    let mut conn = ctx.tx().await?;
    if let Some(user) = user_of(ctx.principal())
        && let Some(stored) = load(&mut conn, Some(user)).await?
    {
        let flags = instance_flags(&mut conn).await?;
        return Ok(Json(dto(
            ViewSource::Personal,
            stored.document,
            Some(stored.updated_at),
            &flags,
            false,
        )));
    }
    tenant_view(&mut conn, kiosk).await.map(Json)
}

/// Stores the caller's personal view.
#[utoipa::path(
    put,
    path = "/api/v1/tenants/{tenant_id}/views/me", operation_id = "putMyView",
    params(("tenant_id" = Uuid, Path, description = "Tenant id")),
    request_body = ViewDocument,
    responses(
        (status = 200, description = "Stored", body = ViewDto),
        (status = 403, description = "A kiosk has no personal view", body = flur_module_api::Problem),
        (status = 422, description = "`validation_failed` with item paths", body = flur_module_api::Problem),
    ),
    tag = "views"
)]
pub async fn put_my_view(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    ApiJson(document): ApiJson<ViewDocument>,
) -> Result<Json<ViewDto>, ApiError> {
    let user = require_user(ctx.principal())?;
    let result = {
        let mut conn = ctx.tx().await?;
        let previous = load(&mut conn, Some(user)).await?;
        let flags = instance_flags(&mut conn).await?;
        let present: HashSet<InstanceId> = previous
            .iter()
            .flat_map(|s| s.document.items.iter().map(|i| i.instance_id))
            .collect();
        validate(
            &document,
            ViewKind::Personal,
            &KnownInstances {
                all: &flags,
                already_in_view: &present,
            },
        )
        .map_err(ApiError::from)?;
        let updated_at = save(&mut conn, ctx.tenant_id(), Some(user), &document).await?;
        dto(
            ViewSource::Personal,
            document,
            Some(updated_at),
            &flags,
            false,
        )
    };
    audit_and_notify(&ctx, &instances, &scope, "views.view.updated", false).await?;
    Ok(Json(result))
}

/// Deletes the caller's personal view ("reset to default").
#[utoipa::path(
    delete,
    path = "/api/v1/tenants/{tenant_id}/views/me", operation_id = "deleteMyView",
    params(("tenant_id" = Uuid, Path, description = "Tenant id")),
    responses(
        (status = 204, description = "Reset"),
        (status = 403, description = "A kiosk has no personal view", body = flur_module_api::Problem),
    ),
    tag = "views"
)]
pub async fn delete_my_view(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
) -> Result<StatusCode, ApiError> {
    let user = require_user(ctx.principal())?;
    {
        let mut conn = ctx.tx().await?;
        sqlx::query("delete from view_layout where user_id = $1")
            .bind(user)
            .execute(&mut *conn)
            .await
            .map_err(|e| db(&e))?;
    }
    audit_and_notify(&ctx, &instances, &scope, "views.view.deleted", false).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The view routes (`/tenants/{tenant_id}/views/…`).
#[must_use]
pub fn routes<S>() -> CoreRoutes<S>
where
    S: Clone + Send + Sync + 'static,
    Authenticator: FromRef<S>,
    Tenancy: FromRef<S>,
    Instances: FromRef<S>,
{
    CoreRouter::new()
        .get(
            "/tenants/{tenant_id}/views/tenant",
            Action::Read,
            get_tenant_view,
        )
        .put(
            "/tenants/{tenant_id}/views/tenant",
            Action::Manage,
            put_tenant_view,
        )
        .get("/tenants/{tenant_id}/views/me", Action::Read, get_my_view)
        // "needs a user": a kiosk passes `Read` and is turned away by the handler (R5).
        .put("/tenants/{tenant_id}/views/me", Action::Read, put_my_view)
        .delete(
            "/tenants/{tenant_id}/views/me",
            Action::Read,
            delete_my_view,
        )
        .build()
}
