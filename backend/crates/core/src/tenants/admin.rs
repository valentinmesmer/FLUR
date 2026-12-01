// SPDX-License-Identifier: MIT

//! Platform administration (`/api/v1/admin/…`, [`Action::Platform`]): flats,
//! users and their disabled state. Every write records a platform audit event
//! on a connection without tenant context (concept doc `audit-log`).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use flur_module_api::{
    ApiError, ApiJson, ApiQuery, Page, PageParams, TenantId, UserId, ValidationErrors,
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use utoipa::ToSchema;

use super::{
    LOCALES, TenantView, audit_record, check_tenant_fields, db_error, into_error,
    is_unique_violation, platform_tx, valid_slug,
};
use crate::audit::write_event;
use crate::auth::UserCtx;

/// Body of `POST /admin/tenants`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct TenantCreate {
    /// Display name.
    pub name: String,
    /// URL slug: `[a-z0-9-]`, 3 to 40 characters, unique.
    pub slug: String,
    /// IANA time zone.
    pub timezone: String,
    /// Default locale (default `de`).
    pub locale: Option<String>,
}

/// Creates a flat (ADR-017); its first admin is invited like any other member.
#[utoipa::path(
    post,
    path = "/api/v1/admin/tenants", operation_id = "adminCreateTenant",
    request_body = TenantCreate,
    responses(
        (status = 201, description = "Created", body = TenantView),
        (status = 403, description = "Not a global admin", body = flur_module_api::Problem),
        (status = 409, description = "Slug taken", body = flur_module_api::Problem),
        (status = 422, description = "Invalid field", body = flur_module_api::Problem),
    ),
    tag = "admin"
)]
pub async fn create_tenant(
    ctx: UserCtx,
    State(pool): State<PgPool>,
    ApiJson(body): ApiJson<TenantCreate>,
) -> Result<(StatusCode, Json<TenantView>), ApiError> {
    let locale = body.locale.clone().unwrap_or_else(|| LOCALES[0].to_owned());
    check_tenant_fields(Some(&body.name), Some(&body.timezone), Some(&locale))?;
    if !valid_slug(&body.slug) {
        let mut errors = ValidationErrors::new();
        errors.push("slug", "invalid");
        into_error(errors)?;
    }

    let mut tx = platform_tx(&pool).await?;
    let tenant: TenantView = sqlx::query_as(
        "insert into tenant (slug, name, timezone, locale) values ($1, $2, $3, $4) \
         returning id, slug, name, timezone, locale, created_at, archived_at",
    )
    .bind(&body.slug)
    .bind(body.name.trim())
    .bind(&body.timezone)
    .bind(&locale)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| {
        if is_unique_violation(&e) {
            ApiError::conflict("slug_taken")
        } else {
            db_error(e)
        }
    })?;

    write_event(
        &mut tx,
        None,
        ctx.actor(),
        &audit_record("platform.tenant.created", tenant.id.as_uuid(), None),
    )
    .await?;
    tx.commit().await.map_err(db_error)?;

    Ok((StatusCode::CREATED, Json(tenant)))
}

/// Lists all flats, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/admin/tenants", operation_id = "adminListTenants", params(PageParams),
    responses(
        (status = 200, description = "A page of flats", body = Page<TenantView>),
        (status = 403, description = "Not a global admin", body = flur_module_api::Problem),
    ),
    tag = "admin"
)]
pub async fn list_tenants(
    _ctx: UserCtx,
    State(pool): State<PgPool>,
    page: PageParams,
) -> Result<Json<Page<TenantView>>, ApiError> {
    let mut tx = platform_tx(&pool).await?;
    let total: i64 = sqlx::query_scalar("select count(*) from tenant")
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
    let items: Vec<TenantView> = sqlx::query_as(
        "select id, slug, name, timezone, locale, created_at, archived_at from tenant \
         order by created_at desc, id desc limit $1 offset $2",
    )
    .bind(page.limit())
    .bind(page.offset())
    .fetch_all(&mut *tx)
    .await
    .map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(Page::new(
        items,
        page,
        u64::try_from(total).unwrap_or(0),
    )))
}

/// Parses the `{id}` path segment; a malformed id names no flat.
fn tenant_from_path(raw: &str) -> Result<TenantId, ApiError> {
    raw.parse().map_err(|_| ApiError::not_found())
}

async fn load_tenant(tx: &mut sqlx::PgConnection, id: TenantId) -> Result<TenantView, ApiError> {
    sqlx::query_as(
        "select id, slug, name, timezone, locale, created_at, archived_at from tenant where id = $1",
    )
    .bind(id)
    .fetch_optional(tx)
    .await
    .map_err(db_error)?
    .ok_or_else(ApiError::not_found)
}

/// One flat.
#[utoipa::path(
    get,
    path = "/api/v1/admin/tenants/{id}", operation_id = "adminGetTenant",
    params(("id" = String, Path, description = "The flat")),
    responses(
        (status = 200, description = "The flat", body = TenantView),
        (status = 404, description = "Unknown flat", body = flur_module_api::Problem),
    ),
    tag = "admin"
)]
pub async fn get_tenant(
    _ctx: UserCtx,
    State(pool): State<PgPool>,
    Path(raw): Path<String>,
) -> Result<Json<TenantView>, ApiError> {
    let id = tenant_from_path(&raw)?;
    let mut tx = platform_tx(&pool).await?;
    let view = load_tenant(&mut tx, id).await?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(view))
}

/// Body of `PATCH /admin/tenants/{id}`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminTenantUpdate {
    /// New display name.
    pub name: Option<String>,
    /// New IANA time zone.
    pub timezone: Option<String>,
    /// New default locale.
    pub locale: Option<String>,
    /// `true` archives the flat (its tenant routes answer 404), `false` restores it.
    pub archived: Option<bool>,
}

/// Renames, re-zones or archives a flat.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/tenants/{id}", operation_id = "adminUpdateTenant",
    params(("id" = String, Path, description = "The flat")),
    request_body = AdminTenantUpdate,
    responses(
        (status = 200, description = "The updated flat", body = TenantView),
        (status = 404, description = "Unknown flat", body = flur_module_api::Problem),
        (status = 422, description = "Invalid field", body = flur_module_api::Problem),
    ),
    tag = "admin"
)]
pub async fn update_tenant(
    ctx: UserCtx,
    State(pool): State<PgPool>,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<AdminTenantUpdate>,
) -> Result<Json<TenantView>, ApiError> {
    let id = tenant_from_path(&raw)?;
    check_tenant_fields(
        body.name.as_deref(),
        body.timezone.as_deref(),
        body.locale.as_deref(),
    )?;
    let mut tx = platform_tx(&pool).await?;
    let affected = sqlx::query(
        "update tenant set \
           name = coalesce($2, name), \
           timezone = coalesce($3, timezone), \
           locale = coalesce($4, locale), \
           archived_at = case \
             when $5::boolean is null then archived_at \
             when $5::boolean then coalesce(archived_at, now()) \
             else null end \
         where id = $1",
    )
    .bind(id)
    .bind(body.name.as_deref().map(str::trim))
    .bind(body.timezone.as_deref())
    .bind(body.locale.as_deref())
    .bind(body.archived)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?
    .rows_affected();
    if affected == 0 {
        return Err(ApiError::not_found());
    }
    write_event(
        &mut tx,
        None,
        ctx.actor(),
        &audit_record("platform.tenant.updated", id.as_uuid(), None),
    )
    .await?;
    if let Some(archived) = body.archived {
        let action = if archived {
            "platform.tenant.archived"
        } else {
            "platform.tenant.unarchived"
        };
        write_event(
            &mut tx,
            None,
            ctx.actor(),
            &audit_record(action, id.as_uuid(), None),
        )
        .await?;
    }
    let view = load_tenant(&mut tx, id).await?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(view))
}

/// A user as global admins see it.
#[derive(Clone, Debug, Serialize, ToSchema, FromRow)]
pub struct AdminUserView {
    /// The user.
    #[schema(value_type = String, format = Uuid)]
    pub id: UserId,
    /// E-mail address from the IdP.
    pub email: Option<String>,
    /// Display name from the IdP.
    pub display_name: Option<String>,
    /// First seen.
    pub created_at: DateTime<Utc>,
    /// Last login recorded by the auth layer.
    pub last_login_at: Option<DateTime<Utc>>,
    /// Set while the account is disabled (P7).
    pub disabled_at: Option<DateTime<Utc>>,
}

/// Search of `GET /admin/users`: case-insensitive substring of e-mail or display name.
#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UserSearch {
    /// Search text.
    pub q: Option<String>,
}

/// Lists users, optionally filtered by `q`.
#[utoipa::path(
    get,
    path = "/api/v1/admin/users", operation_id = "adminListUsers", params(PageParams, UserSearch),
    responses(
        (status = 200, description = "A page of users", body = Page<AdminUserView>),
        (status = 403, description = "Not a global admin", body = flur_module_api::Problem),
    ),
    tag = "admin"
)]
pub async fn list_users(
    _ctx: UserCtx,
    State(pool): State<PgPool>,
    page: PageParams,
    ApiQuery(search): ApiQuery<UserSearch>,
) -> Result<Json<Page<AdminUserView>>, ApiError> {
    let needle = search
        .q
        .map(|q| q.trim().to_lowercase())
        .filter(|q| !q.is_empty());
    let mut tx = platform_tx(&pool).await?;
    let total: i64 = sqlx::query_scalar(
        "select count(*) from app_user where $1::text is null \
           or strpos(lower(coalesce(email, '')), $1) > 0 \
           or strpos(lower(coalesce(display_name, '')), $1) > 0",
    )
    .bind(needle.as_deref())
    .fetch_one(&mut *tx)
    .await
    .map_err(db_error)?;
    let items: Vec<AdminUserView> = sqlx::query_as(
        "select id, email, display_name, created_at, last_login_at, disabled_at from app_user \
         where $1::text is null \
           or strpos(lower(coalesce(email, '')), $1) > 0 \
           or strpos(lower(coalesce(display_name, '')), $1) > 0 \
         order by created_at, id limit $2 offset $3",
    )
    .bind(needle.as_deref())
    .bind(page.limit())
    .bind(page.offset())
    .fetch_all(&mut *tx)
    .await
    .map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(Page::new(
        items,
        page,
        u64::try_from(total).unwrap_or(0),
    )))
}

/// Body of `PATCH /admin/users/{id}`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UserUpdate {
    /// `true` disables the account (its next request answers 401), `false` enables it.
    pub disabled: bool,
}

/// Disables or enables a user account.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/users/{id}", operation_id = "adminUpdateUser",
    params(("id" = String, Path, description = "The user")),
    request_body = UserUpdate,
    responses(
        (status = 200, description = "The updated user", body = AdminUserView),
        (status = 404, description = "Unknown user", body = flur_module_api::Problem),
    ),
    tag = "admin"
)]
pub async fn update_user(
    ctx: UserCtx,
    State(pool): State<PgPool>,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<UserUpdate>,
) -> Result<Json<AdminUserView>, ApiError> {
    let id: UserId = raw.parse().map_err(|_| ApiError::not_found())?;
    let mut tx = platform_tx(&pool).await?;
    let view: AdminUserView = sqlx::query_as(
        "update app_user set disabled_at = case \
           when $2 then coalesce(disabled_at, now()) else null end \
         where id = $1 \
         returning id, email, display_name, created_at, last_login_at, disabled_at",
    )
    .bind(id)
    .bind(body.disabled)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_error)?
    .ok_or_else(ApiError::not_found)?;
    let action = if body.disabled {
        "platform.user.disabled"
    } else {
        "platform.user.enabled"
    };
    write_event(
        &mut tx,
        None,
        ctx.actor(),
        &audit_record(action, id.as_uuid(), None),
    )
    .await?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(view))
}
