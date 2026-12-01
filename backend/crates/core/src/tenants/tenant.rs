// SPDX-License-Identifier: MIT

//! `GET` / `PATCH /tenants/{tenant_id}`: the flat's name, time zone and locale.

use axum::Json;
use flur_module_api::{ApiError, ApiJson};
use serde::Deserialize;
use utoipa::ToSchema;

use super::{TenantView, audit_record, check_tenant_fields, db_error};
use crate::tenancy::TenantCtx;

/// Reads the flat row inside the request transaction.
pub(crate) async fn load(ctx: &TenantCtx) -> Result<TenantView, ApiError> {
    let mut conn = ctx.tx().await?;
    sqlx::query_as(
        "select id, slug, name, timezone, locale, created_at, archived_at \
         from tenant where id = $1",
    )
    .bind(ctx.tenant_id())
    .fetch_one(&mut *conn)
    .await
    .map_err(db_error)
}

/// The flat.
#[utoipa::path(
    get,
    path = "/api/v1/tenants/{tenant_id}", operation_id = "getTenant",
    params(("tenant_id" = String, Path, description = "The flat")),
    responses(
        (status = 200, description = "The flat", body = TenantView),
        (status = 404, description = "Unknown flat or not a member", body = flur_module_api::Problem),
    ),
    tag = "tenants"
)]
pub async fn get(ctx: TenantCtx) -> Result<Json<TenantView>, ApiError> {
    Ok(Json(load(&ctx).await?))
}

/// Body of `PATCH /tenants/{tenant_id}`; absent fields stay unchanged.
#[derive(Debug, Deserialize, ToSchema)]
pub struct TenantUpdate {
    /// New display name.
    pub name: Option<String>,
    /// New IANA time zone.
    pub timezone: Option<String>,
    /// New default locale.
    pub locale: Option<String>,
}

/// Changes name, time zone and/or locale of the flat (tenant admins).
#[utoipa::path(
    patch,
    path = "/api/v1/tenants/{tenant_id}", operation_id = "updateTenant",
    params(("tenant_id" = String, Path, description = "The flat")),
    request_body = TenantUpdate,
    responses(
        (status = 200, description = "The updated flat", body = TenantView),
        (status = 403, description = "Not a tenant admin", body = flur_module_api::Problem),
        (status = 422, description = "Invalid field", body = flur_module_api::Problem),
    ),
    tag = "tenants"
)]
pub async fn update(
    ctx: TenantCtx,
    ApiJson(body): ApiJson<TenantUpdate>,
) -> Result<Json<TenantView>, ApiError> {
    check_tenant_fields(
        body.name.as_deref(),
        body.timezone.as_deref(),
        body.locale.as_deref(),
    )?;
    {
        let mut conn = ctx.tx().await?;
        sqlx::query(
            "update tenant set \
               name = coalesce($2, name), \
               timezone = coalesce($3, timezone), \
               locale = coalesce($4, locale) \
             where id = $1",
        )
        .bind(ctx.tenant_id())
        .bind(body.name.as_deref().map(str::trim))
        .bind(body.timezone.as_deref())
        .bind(body.locale.as_deref())
        .execute(&mut *conn)
        .await
        .map_err(db_error)?;
    }
    ctx.record_audit(audit_record(
        "tenant.tenant.updated",
        ctx.tenant_id().as_uuid(),
        None,
    ))
    .await?;
    Ok(Json(load(&ctx).await?))
}
