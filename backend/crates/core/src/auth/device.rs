// SPDX-License-Identifier: MIT

//! Kiosk device authentication (`Authorization: Device <token>`; concept doc
//! `kiosk`, rules K2–K4).
//!
//! The token is looked up by its SHA-256. A revoked device, an unknown token or
//! an archived tenant all answer `401` (KI3, K4). `last_seen_at` is touched at
//! most once per minute: a Redis throttle marker (T09, key
//! `flur:throttle:kiosk_seen:{device_id}`) decides first, and the database time
//! check bounds the write. With Redis unavailable the throttle fails open and
//! the database check alone applies.

use chrono::{DateTime, Duration, Utc};
use flur_module_api::{ApiError, CacheStore, KioskId, TenantId};
use sqlx::{FromRow, PgPool};

use super::token::hash_token;
use crate::cache::{acquire_throttle, keys};

/// `last_seen_at` is written at most this often (rule K3).
const LAST_SEEN_INTERVAL: Duration = Duration::minutes(1);

/// An authenticated kiosk device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceIdentity {
    /// The device.
    pub kiosk_id: KioskId,
    /// The tenant it is paired with.
    pub tenant_id: TenantId,
}

#[derive(FromRow)]
struct DeviceRow {
    id: KioskId,
    tenant_id: TenantId,
    last_seen_at: Option<DateTime<Utc>>,
}

/// Resolves a device token.
///
/// # Errors
/// `401 unauthenticated` for unknown tokens, revoked devices and archived tenants.
pub async fn authenticate(
    pool: &PgPool,
    cache: &dyn CacheStore,
    token: &str,
    now: DateTime<Utc>,
) -> Result<DeviceIdentity, ApiError> {
    let row: Option<DeviceRow> = sqlx::query_as(
        "select d.id, d.tenant_id, d.last_seen_at \
         from kiosk_device d join tenant t on t.id = d.tenant_id \
         where d.token_hash = $1 and d.revoked_at is null and t.archived_at is null",
    )
    .bind(hash_token(token))
    .fetch_optional(pool)
    .await
    .map_err(|e| ApiError::internal(&e))?;
    let row = row.ok_or_else(ApiError::unauthenticated)?;

    let stale = row
        .last_seen_at
        .is_none_or(|seen| now - seen >= LAST_SEEN_INTERVAL);
    if stale
        && acquire_throttle(
            cache,
            &keys::kiosk_seen(row.id),
            LAST_SEEN_INTERVAL.to_std().unwrap_or_default(),
        )
        .await
    {
        touch_last_seen(pool, row.id, now).await;
    }
    Ok(DeviceIdentity {
        kiosk_id: row.id,
        tenant_id: row.tenant_id,
    })
}

/// Records that the device was seen. Failures are logged, never surfaced: the
/// timestamp is informational.
pub async fn touch_last_seen(pool: &PgPool, kiosk_id: KioskId, now: DateTime<Utc>) {
    let result = sqlx::query(
        "update kiosk_device set last_seen_at = $2 \
         where id = $1 and (last_seen_at is null or last_seen_at <= $2 - interval '1 minute')",
    )
    .bind(kiosk_id)
    .bind(now)
    .execute(pool)
    .await;
    if let Err(error) = result {
        tracing::warn!(%error, "updating kiosk last_seen_at failed");
    }
}
