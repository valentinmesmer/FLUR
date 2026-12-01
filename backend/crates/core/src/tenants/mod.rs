// SPDX-License-Identifier: MIT

//! Tenants, memberships and invitations: the platform and tenant administration
//! API (concept docs `identity-and-onboarding`, `roles-and-permissions`,
//! `audit-log`).
//!
//! Three surfaces, all declared through [`CoreRouter`](crate::authz::router::CoreRouter):
//!
//! * platform `/admin/…` ([`Action::Platform`]): tenants, users, platform audit;
//! * tenant `/tenants/{tenant_id}/…` (`Read` / `Manage`): flat, members,
//!   invitations, tenant audit;
//! * `/invitations/{token}/…`: accepting (any logged-in user) and the public
//!   registration link for a person without an account.

pub mod account_lock;
pub mod admin;
pub mod audit;
pub mod idp;
pub mod invitations;
pub mod members;
pub mod tenant;

use std::sync::Arc;

use async_trait::async_trait;
use axum::extract::FromRef;
use chrono::{DateTime, Utc};
use flur_module_api::{
    Action, ApiError, AuditRecord, ResidentSummary, ResidentsReader, TenantRole, TenantTz,
    ValidationErrors,
};
use serde::Serialize;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::Authenticator;
use crate::authz::router::{CoreRouter, CoreRoutes};
use crate::cache::ratelimit::RateLimiter;
use crate::instances::Instances;
use crate::tenancy::{Tenancy, TenantCtx};
use chrono::NaiveDate;
use flur_module_api::ResidentId;

/// Supplies the [`ResidentsReader`] of a tenant request. Resident links (members,
/// invitations) are validated through it; the residents area implements it.
#[async_trait]
pub trait ResidentsProvider: Send + Sync {
    /// The residents of the request's tenant.
    ///
    /// # Errors
    /// Internal errors of the provider.
    async fn reader(&self, ctx: &TenantCtx) -> Result<Arc<dyn ResidentsReader>, ApiError>;
}

/// A provider that knows no resident, so every resident link is refused (fail
/// closed). For tests; production uses `residents::read::CoreResidents`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoResidents;

struct NoResidentsReader;

#[async_trait]
impl ResidentsReader for NoResidentsReader {
    async fn list(&self) -> Result<Vec<ResidentSummary>, ApiError> {
        Ok(Vec::new())
    }

    async fn active_on(&self, _date: NaiveDate) -> Result<Vec<ResidentSummary>, ApiError> {
        Ok(Vec::new())
    }

    async fn get(&self, _id: ResidentId) -> Result<Option<ResidentSummary>, ApiError> {
        Ok(None)
    }
}

#[async_trait]
impl ResidentsProvider for NoResidents {
    async fn reader(&self, _ctx: &TenantCtx) -> Result<Arc<dyn ResidentsReader>, ApiError> {
        Ok(Arc::new(NoResidentsReader))
    }
}

/// Locales the UI ships with (only German for now).
pub(crate) const LOCALES: &[&str] = &["de"];

/// A tenant as the API returns it.
#[derive(Clone, Debug, Serialize, ToSchema, FromRow)]
pub struct TenantView {
    /// The flat.
    #[schema(value_type = String, format = Uuid)]
    pub id: flur_module_api::TenantId,
    /// URL slug.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// IANA time zone.
    pub timezone: String,
    /// Default UI language.
    pub locale: String,
    /// Creation instant.
    pub created_at: DateTime<Utc>,
    /// Set while the flat is archived.
    pub archived_at: Option<DateTime<Utc>>,
}

/// The routes of this area: platform, tenant and self surfaces.
#[must_use]
pub fn routes<S>() -> CoreRoutes<S>
where
    S: Clone + Send + Sync + 'static,
    Authenticator: FromRef<S>,
    Tenancy: FromRef<S>,
    PgPool: FromRef<S>,
    RateLimiter: FromRef<S>,
    Instances: FromRef<S>,
    idp::Idp: FromRef<S>,
    Arc<dyn ResidentsProvider>: FromRef<S>,
{
    CoreRouter::new()
        .get("/admin/tenants", Action::Platform, admin::list_tenants)
        .post("/admin/tenants", Action::Platform, admin::create_tenant)
        .get("/admin/tenants/{id}", Action::Platform, admin::get_tenant)
        .patch(
            "/admin/tenants/{id}",
            Action::Platform,
            admin::update_tenant,
        )
        .get("/admin/users", Action::Platform, admin::list_users)
        .patch("/admin/users/{id}", Action::Platform, admin::update_user)
        .get("/admin/audit", Action::Platform, audit::list_platform)
        .get("/tenants/{tenant_id}", Action::Read, tenant::get)
        .patch("/tenants/{tenant_id}", Action::Manage, tenant::update)
        .get(
            "/tenants/{tenant_id}/members",
            Action::Manage,
            members::list,
        )
        .patch(
            "/tenants/{tenant_id}/members/{user_id}",
            Action::Manage,
            members::update,
        )
        .delete(
            "/tenants/{tenant_id}/members/{user_id}",
            Action::Manage,
            members::remove,
        )
        .get(
            "/tenants/{tenant_id}/invitations",
            Action::Manage,
            invitations::list,
        )
        .post(
            "/tenants/{tenant_id}/invitations",
            Action::Manage,
            invitations::create,
        )
        .delete(
            "/tenants/{tenant_id}/invitations/{id}",
            Action::Manage,
            invitations::revoke,
        )
        .get(
            "/tenants/{tenant_id}/audit",
            Action::Manage,
            audit::list_tenant,
        )
        .delete("/me/memberships/{tenant_id}", Action::Act, members::leave)
        .public_post(
            "/invitations/{token}/registration",
            invitations::registration,
        )
        .post(
            "/invitations/{token}/accept",
            Action::Act,
            invitations::accept,
        )
        .build()
}

/// `true` for a slug of `[a-z0-9-]`, 3 to 40 characters (rule of the `tenant` table).
#[must_use]
pub fn valid_slug(slug: &str) -> bool {
    (3..=40).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Validates the editable tenant fields; absent fields are not checked.
///
/// # Errors
/// `422 validation_failed` with one entry per invalid field.
pub(crate) fn check_tenant_fields(
    name: Option<&str>,
    timezone: Option<&str>,
    locale: Option<&str>,
) -> Result<(), ApiError> {
    let mut errors = ValidationErrors::new();
    if let Some(name) = name {
        let len = name.trim().chars().count();
        if len == 0 || len > 100 {
            errors.push("name", "invalid");
        }
    }
    if let Some(timezone) = timezone {
        if TenantTz::parse(timezone).is_err() {
            errors.push("timezone", "unknown_time_zone");
        }
    }
    if let Some(locale) = locale {
        if !LOCALES.contains(&locale) {
            errors.push("locale", "unsupported");
        }
    }
    into_error(errors)
}

/// Converts collected validation errors into the problem response.
pub(crate) fn into_error(errors: ValidationErrors) -> Result<(), ApiError> {
    errors
        .into_result()
        .map_err(|errors| ApiError::validation_failed(&errors))
}

/// An audit record of a tenant or platform action without instance or subject.
pub(crate) fn audit_record(action: &str, entity: Uuid, subject: Option<ResidentId>) -> AuditRecord {
    AuditRecord {
        action: action.to_owned(),
        instance_id: None,
        entity_id: Some(entity),
        subject,
    }
}

/// Maps a database error to an internal error (logged, never shown).
pub(crate) fn db_error(error: sqlx::Error) -> ApiError {
    ApiError::internal(&error)
}

/// `true` for a unique-constraint violation (SQLSTATE 23505).
pub(crate) fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|e| e.code())
        .is_some_and(|code| code == "23505")
}

/// Opens a transaction *without* tenant context: the platform path, which may
/// read and write platform tables and platform audit events (concept doc
/// `audit-log`). The caller commits.
pub(crate) async fn platform_tx(pool: &PgPool) -> Result<Transaction<'static, Postgres>, ApiError> {
    pool.begin().await.map_err(db_error)
}

/// The database string of a role (`membership.role`).
pub(crate) fn role_str(role: TenantRole) -> &'static str {
    match role {
        TenantRole::TenantAdmin => "tenant_admin",
        TenantRole::Member => "member",
    }
}

/// The user id of a request whose principal is a user (kiosks never reach these routes).
pub(crate) fn acting_user(ctx: &TenantCtx) -> Result<flur_module_api::UserId, ApiError> {
    match ctx.principal() {
        flur_module_api::Principal::User { user_id, .. } => Ok(*user_id),
        flur_module_api::Principal::Kiosk { .. } => Err(ApiError::forbidden()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_follow_the_tenant_rule() {
        assert!(valid_slug("wg-1"));
        assert!(valid_slug("abc"));
        assert!(!valid_slug("ab"));
        assert!(!valid_slug("Wg-1"));
        assert!(!valid_slug("wg_1"));
        assert!(!valid_slug(&"a".repeat(41)));
        assert!(valid_slug(&"a".repeat(40)));
    }

    #[test]
    fn tenant_fields_are_validated() {
        assert!(check_tenant_fields(Some("WG"), Some("Europe/Berlin"), Some("de")).is_ok());
        assert!(check_tenant_fields(None, None, None).is_ok());
        assert!(check_tenant_fields(Some("  "), None, None).is_err());
        assert!(check_tenant_fields(None, Some("Mars/Olympus"), None).is_err());
        assert!(check_tenant_fields(None, None, Some("fr")).is_err());
    }
}
