// SPDX-License-Identifier: MIT

//! The tablet side: exchanging a pairing code for a device token (public,
//! rate-limited) and the device's own identity.

use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use flur_module_api::{ApiError, ApiJson, AuditRecord, KioskId, TenantId};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;

use super::{KioskCtx, code};
use crate::audit::{AuditActor, write_event};
use crate::auth::token::{generate_token, hash_token};
use crate::cache::ratelimit::RateLimiter;
use crate::tenancy::Tenancy;
use crate::tenants::db_error;

/// Rate limit of pairing attempts (KI6): 5 per minute and client address.
const PAIR_LIMIT_SCOPE: &str = "kiosk_pair";
const PAIR_LIMIT: u32 = 5;
const PAIR_WINDOW: Duration = Duration::from_secs(60);
/// Cap over all clients together: a forged `X-Forwarded-For` cannot multiply the guesses.
const PAIR_GLOBAL_KEY: &str = "all";
const PAIR_GLOBAL_LIMIT: u32 = 30;

/// Body of `POST /kiosk/pair`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PairRequest {
    /// The pairing code shown to the admin.
    pub code: String,
}

/// Result of a successful pairing. The token is shown once (K2).
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Paired {
    /// Secret of the device; the BFF stores it in the `flur_kiosk` cookie.
    pub device_token: String,
    /// URL slug of the flat the device is now bound to.
    pub tenant_slug: String,
}

/// The client address the limiter counts: the last `X-Forwarded-For` entry,
/// i.e. the one the nearest trusted proxy (BFF, reverse proxy) appended and no
/// client can forge. Without the header all callers share one bucket (fails
/// closed; see the kiosk concept doc).
fn client_key(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(',').next())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map_or_else(|| "unknown".to_owned(), str::to_owned)
}

fn invalid() -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, "pairing_code_invalid")
}

#[derive(FromRow)]
struct PairedRow {
    id: KioskId,
    tenant_id: TenantId,
    slug: String,
}

/// Exchanges a pairing code for a device token.
///
/// Unknown, expired, used and revoked codes all answer `400 pairing_code_invalid`.
#[utoipa::path(
    post,
    path = "/api/v1/kiosk/pair", operation_id = "pairKioskDevice",
    request_body = PairRequest,
    responses(
        (status = 200, description = "Paired; the token is shown once", body = Paired),
        (status = 400, description = "Unusable code (code pairing_code_invalid)", body = flur_module_api::Problem),
        (status = 429, description = "More than 5 attempts per minute (code rate_limited)", body = flur_module_api::Problem),
    ),
    tag = "kiosk"
)]
pub async fn pair(
    State(limiter): State<RateLimiter>,
    State(tenancy): State<Tenancy>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<PairRequest>,
) -> Result<Json<Paired>, ApiError> {
    let per_client = limiter
        .hit(
            PAIR_LIMIT_SCOPE,
            &client_key(&headers),
            PAIR_LIMIT,
            PAIR_WINDOW,
        )
        .await;
    let global = limiter
        .hit(
            PAIR_LIMIT_SCOPE,
            PAIR_GLOBAL_KEY,
            PAIR_GLOBAL_LIMIT,
            PAIR_WINDOW,
        )
        .await;
    if !per_client.is_allowed() || !global.is_allowed() {
        return Err(ApiError::rate_limited());
    }
    let code = code::normalize(&body.code).ok_or_else(invalid)?;
    let token = generate_token();
    let now = tenancy.clock().now();

    // One statement checks and consumes the code: of two concurrent uses only one wins (KI2).
    let row: PairedRow = sqlx::query_as(
        "update kiosk_device d set token_hash = $2, paired_at = $3, \
           pairing_code_hash = null, pairing_expires_at = null \
         from tenant t \
         where d.pairing_code_hash = $1 and d.pairing_expires_at > $3 \
           and d.paired_at is null and d.revoked_at is null \
           and t.id = d.tenant_id and t.archived_at is null \
         returning d.id, d.tenant_id, t.slug",
    )
    .bind(code::hash(&code))
    .bind(hash_token(&token))
    .bind(now)
    .fetch_optional(tenancy.pool())
    .await
    .map_err(db_error)?
    .ok_or_else(invalid)?;

    let tx = tenancy.jobs().tenant_tx(row.tenant_id).await?;
    {
        let mut conn = tx.conn().await?;
        write_event(
            &mut conn,
            Some(row.tenant_id),
            AuditActor::Kiosk(row.id),
            &AuditRecord {
                action: "kiosk.device.paired".to_owned(),
                instance_id: None,
                entity_id: Some(row.id.as_uuid()),
                subject: None,
            },
        )
        .await?;
    }
    tx.commit()
        .await
        .map_err(|e| ApiError::internal(&format!("commit failed: {e}")))?;
    Ok(Json(Paired {
        device_token: token,
        tenant_slug: row.slug,
    }))
}

/// The device itself.
#[derive(Clone, Debug, Serialize, ToSchema, FromRow)]
pub struct KioskMe {
    /// The device.
    #[schema(value_type = String, format = Uuid)]
    pub kiosk_id: KioskId,
    /// Name the admin gave it.
    pub name: String,
    /// The flat.
    #[schema(value_type = String, format = Uuid)]
    pub tenant_id: TenantId,
    /// URL slug of the flat.
    pub tenant_slug: String,
    /// Name of the flat.
    pub tenant_name: String,
}

/// Who this device is; the kiosk UI uses it to find its flat.
#[utoipa::path(
    get,
    path = "/api/v1/kiosk/me", operation_id = "getKioskMe",
    responses(
        (status = 200, description = "The authenticated device", body = KioskMe),
        (status = 401, description = "Unknown or revoked device, archived flat", body = flur_module_api::Problem),
        (status = 403, description = "Not a device", body = flur_module_api::Problem),
    ),
    tag = "kiosk"
)]
pub async fn kiosk_me(
    ctx: KioskCtx,
    State(tenancy): State<Tenancy>,
) -> Result<Json<KioskMe>, ApiError> {
    sqlx::query_as(
        "select d.id as kiosk_id, d.name, t.id as tenant_id, t.slug as tenant_slug, t.name as tenant_name \
         from kiosk_device d join tenant t on t.id = d.tenant_id where d.id = $1",
    )
    .bind(ctx.kiosk_id)
    .fetch_optional(tenancy.pool())
    .await
    .map_err(db_error)?
    .map(Json)
    .ok_or_else(ApiError::unauthenticated)
}
