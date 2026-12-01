// SPDX-License-Identifier: MIT

//! `app_user`: just-in-time provisioning from verified token claims.

use chrono::{DateTime, Duration, Utc};
use flur_module_api::{ApiError, UserId};
use sqlx::{FromRow, PgPool};

use super::oidc::VerifiedClaims;

/// `last_login_at` is refreshed at most this often (avoids a write per request).
const LOGIN_REFRESH: Duration = Duration::minutes(15);

/// A row of `app_user` as the auth layer needs it.
#[derive(Clone, Debug, FromRow)]
pub struct UserRecord {
    /// Primary key.
    pub id: UserId,
    /// E-mail address from the IdP.
    pub email: Option<String>,
    /// Display name from the IdP.
    pub display_name: Option<String>,
    /// Preferred UI language.
    pub locale: Option<String>,
    /// Set when the account is disabled (rule P7).
    pub disabled_at: Option<DateTime<Utc>>,
    /// Last time the auth layer recorded a login.
    pub last_login_at: Option<DateTime<Utc>>,
}

/// Finds or creates the user of `claims` and keeps `email` / `display_name` current.
///
/// A new `sub` creates a row (ID3). An existing row is only written when the
/// claims changed or the last login is stale. Claims that are absent never
/// erase stored values.
///
/// # Errors
/// Database errors (as internal errors).
pub async fn provision(
    pool: &PgPool,
    claims: &VerifiedClaims,
    now: DateTime<Utc>,
) -> Result<UserRecord, ApiError> {
    let existing: Option<UserRecord> = sqlx::query_as(
        "select id, email, display_name, locale, disabled_at, last_login_at \
         from app_user where oidc_sub = $1",
    )
    .bind(&claims.sub)
    .fetch_optional(pool)
    .await
    .map_err(|e| ApiError::internal(&e))?;

    if let Some(user) = &existing {
        let up_to_date = user.disabled_at.is_some()
            || (claims.email.is_none() || claims.email == user.email)
                && (claims.display_name.is_none() || claims.display_name == user.display_name)
                && user
                    .last_login_at
                    .is_some_and(|at| now - at < LOGIN_REFRESH);
        if up_to_date {
            return Ok(user.clone());
        }
    }

    sqlx::query_as(
        "insert into app_user (oidc_sub, email, display_name, last_login_at) \
         values ($1, $2, $3, $4) \
         on conflict (oidc_sub) do update set \
           email = coalesce(excluded.email, app_user.email), \
           display_name = coalesce(excluded.display_name, app_user.display_name), \
           last_login_at = excluded.last_login_at \
         returning id, email, display_name, locale, disabled_at, last_login_at",
    )
    .bind(&claims.sub)
    .bind(&claims.email)
    .bind(&claims.display_name)
    .bind(now)
    .fetch_one(pool)
    .await
    .map_err(|e| ApiError::internal(&e))
}
