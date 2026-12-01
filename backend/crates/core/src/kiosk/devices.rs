// SPDX-License-Identifier: MIT
// explicit tenant filter: `kiosk_device` is a platform table without RLS (multi-tenancy rule M2),
// so every query in this file filters by tenant_id by hand.

//! Device management for tenant admins: list, create (with the first pairing
//! code), issue a new code, revoke.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use flur_module_api::{ApiError, ApiJson, KioskId, TenantTx, ValidationErrors};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use utoipa::ToSchema;

use super::code;
use crate::events::{Envelope, EventHub, EventKind};
use crate::tenancy::TenantCtx;
use crate::tenants::{acting_user, audit_record, db_error, into_error};

/// Longest device name, in characters.
const MAX_NAME_CHARS: usize = 60;

/// Lifecycle state of a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    /// Created, not paired yet (a valid pairing code may or may not exist).
    Created,
    /// Paired: the tablet holds its token.
    Paired,
    /// Revoked: the token no longer works.
    Revoked,
}

/// A kiosk device as the admin sees it. Never contains codes or tokens.
#[derive(Clone, Debug, Serialize, ToSchema, FromRow)]
pub struct DeviceView {
    /// The device.
    #[schema(value_type = String, format = Uuid)]
    pub id: KioskId,
    /// Name chosen by the admin ("Hallway").
    pub name: String,
    /// Lifecycle state.
    #[sqlx(try_from = "String")]
    pub status: DeviceStatus,
    /// Creation instant.
    pub created_at: DateTime<Utc>,
    /// Instant of pairing.
    pub paired_at: Option<DateTime<Utc>>,
    /// Last request of the device (at most once per minute).
    pub last_seen_at: Option<DateTime<Utc>>,
    /// Instant of revocation.
    pub revoked_at: Option<DateTime<Utc>>,
    /// When the current pairing code expires; `null` without a valid code.
    pub pairing_expires_at: Option<DateTime<Utc>>,
}

impl TryFrom<String> for DeviceStatus {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "created" => Ok(Self::Created),
            "paired" => Ok(Self::Paired),
            "revoked" => Ok(Self::Revoked),
            other => Err(format!("unknown device status `{other}`")),
        }
    }
}

macro_rules! select_device {
    () => {
        "select id, name, \
       case when revoked_at is not null then 'revoked' \
            when paired_at is not null then 'paired' else 'created' end as status, \
       created_at, paired_at, last_seen_at, revoked_at, \
       case when pairing_code_hash is not null and pairing_expires_at > $2 \
            then pairing_expires_at end as pairing_expires_at \
     from kiosk_device"
    };
}

async fn fetch(
    conn: &mut PgConnection,
    ctx: &TenantCtx,
    id: KioskId,
) -> Result<DeviceView, ApiError> {
    sqlx::query_as(concat!(
        select_device!(),
        " where tenant_id = $1 and id = $3"
    ))
    .bind(ctx.tenant_id())
    .bind(ctx.clock().now())
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db_error)?
    .ok_or_else(ApiError::not_found)
}

/// The devices of the flat, oldest first.
#[utoipa::path(
    get,
    path = "/api/v1/tenants/{tenant_id}/kiosk-devices", operation_id = "listKioskDevices",
    params(("tenant_id" = String, Path, description = "The flat")),
    responses(
        (status = 200, description = "All devices, revoked ones included", body = [DeviceView]),
        (status = 403, description = "Not a tenant admin", body = flur_module_api::Problem),
    ),
    tag = "kiosk"
)]
pub async fn list_devices(ctx: TenantCtx) -> Result<Json<Vec<DeviceView>>, ApiError> {
    let mut conn = ctx.tx().await?;
    sqlx::query_as(concat!(
        select_device!(),
        " where tenant_id = $1 order by created_at, id"
    ))
    .bind(ctx.tenant_id())
    .bind(ctx.clock().now())
    .fetch_all(&mut *conn)
    .await
    .map_err(db_error)
    .map(Json)
}

/// Body of `POST …/kiosk-devices`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct DeviceCreate {
    /// Display name, 1 to 60 characters.
    pub name: String,
}

/// A pairing code, shown once.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct PairingCode {
    /// The code to type on the tablet (8 characters, upper case).
    pub pairing_code: String,
    /// When the code expires (10 minutes after issue).
    pub pairing_expires_at: DateTime<Utc>,
}

/// A new device with its first pairing code.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct CreatedDevice {
    /// The device.
    pub device: DeviceView,
    /// The code, shown once.
    #[serde(flatten)]
    pub code: PairingCode,
}

/// Creates a device and its first pairing code.
#[utoipa::path(
    post,
    path = "/api/v1/tenants/{tenant_id}/kiosk-devices", operation_id = "createKioskDevice",
    params(("tenant_id" = String, Path, description = "The flat")),
    request_body = DeviceCreate,
    responses(
        (status = 201, description = "Created; the pairing code is shown once", body = CreatedDevice),
        (status = 422, description = "Invalid name", body = flur_module_api::Problem),
    ),
    tag = "kiosk"
)]
pub async fn create_device(
    ctx: TenantCtx,
    ApiJson(body): ApiJson<DeviceCreate>,
) -> Result<(StatusCode, Json<CreatedDevice>), ApiError> {
    let name = body.name.trim();
    let mut errors = ValidationErrors::new();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        errors.push("name", "invalid");
    }
    into_error(errors)?;
    let created_by = acting_user(&ctx)?;

    let code = code::generate();
    let expires = ctx.clock().now() + code::validity();
    let id: KioskId = {
        let mut conn = ctx.tx().await?;
        let id: uuid::Uuid = sqlx::query_scalar(
            "insert into kiosk_device (tenant_id, name, pairing_code_hash, pairing_expires_at, created_by) \
             values ($1, $2, $3, $4, $5) returning id",
        )
        .bind(ctx.tenant_id())
        .bind(name)
        .bind(code::hash(&code))
        .bind(expires)
        .bind(created_by)
        .fetch_one(&mut *conn)
        .await
        .map_err(db_error)?;
        id.into()
    };
    ctx.record_audit(audit_record("kiosk.device.created", id.as_uuid(), None))
        .await?;
    let device = {
        let mut conn = ctx.tx().await?;
        fetch(&mut conn, &ctx, id).await?
    };
    Ok((
        StatusCode::CREATED,
        Json(CreatedDevice {
            device,
            code: PairingCode {
                pairing_code: code,
                pairing_expires_at: expires,
            },
        }),
    ))
}

fn parse_id(raw: &str) -> Result<KioskId, ApiError> {
    raw.parse().map_err(|_| ApiError::not_found())
}

/// Issues a new pairing code for a device that is not paired yet; an older
/// code stops working.
#[utoipa::path(
    post,
    path = "/api/v1/tenants/{tenant_id}/kiosk-devices/{id}/pairing-code", operation_id = "createKioskPairingCode",
    params(
        ("tenant_id" = String, Path, description = "The flat"),
        ("id" = String, Path, description = "The device"),
    ),
    responses(
        (status = 200, description = "The new code, shown once", body = PairingCode),
        (status = 404, description = "No such device", body = flur_module_api::Problem),
        (status = 409, description = "Already paired or revoked (code kiosk_not_pairable)", body = flur_module_api::Problem),
    ),
    tag = "kiosk"
)]
pub async fn new_pairing_code(
    ctx: TenantCtx,
    Path((_tenant, raw_id)): Path<(String, String)>,
) -> Result<Json<PairingCode>, ApiError> {
    let id = parse_id(&raw_id)?;
    let code = code::generate();
    let expires = ctx.clock().now() + code::validity();
    {
        let mut conn = ctx.tx().await?;
        // Lock the row so a concurrent pairing or revocation is ordered with this call.
        let state: Option<(bool, bool)> = sqlx::query_as(
            "select paired_at is not null, revoked_at is not null from kiosk_device \
             where tenant_id = $1 and id = $2 for update",
        )
        .bind(ctx.tenant_id())
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db_error)?;
        match state {
            None => return Err(ApiError::not_found()),
            Some((false, false)) => {}
            Some(_) => return Err(ApiError::conflict("kiosk_not_pairable")),
        }
        sqlx::query(
            "update kiosk_device set pairing_code_hash = $3, pairing_expires_at = $4 \
             where tenant_id = $1 and id = $2",
        )
        .bind(ctx.tenant_id())
        .bind(id)
        .bind(code::hash(&code))
        .bind(expires)
        .execute(&mut *conn)
        .await
        .map_err(db_error)?;
    }
    ctx.record_audit(audit_record("kiosk.device.code_issued", id.as_uuid(), None))
        .await?;
    Ok(Json(PairingCode {
        pairing_code: code,
        pairing_expires_at: expires,
    }))
}

/// Revokes a device (idempotent): its token stops working, an open pairing
/// code is dropped and its realtime connections end with `session.revoked`.
#[utoipa::path(
    delete,
    path = "/api/v1/tenants/{tenant_id}/kiosk-devices/{id}", operation_id = "revokeKioskDevice",
    params(
        ("tenant_id" = String, Path, description = "The flat"),
        ("id" = String, Path, description = "The device"),
    ),
    responses(
        (status = 204, description = "Revoked"),
        (status = 404, description = "No such device", body = flur_module_api::Problem),
    ),
    tag = "kiosk"
)]
pub async fn revoke_device(
    ctx: TenantCtx,
    State(hub): State<EventHub>,
    Path((_tenant, raw_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let id = parse_id(&raw_id)?;
    {
        let mut conn = ctx.tx().await?;
        let result = sqlx::query(
            "update kiosk_device set revoked_at = coalesce(revoked_at, $3), \
               pairing_code_hash = null, pairing_expires_at = null \
             where tenant_id = $1 and id = $2",
        )
        .bind(ctx.tenant_id())
        .bind(id)
        .bind(ctx.clock().now())
        .execute(&mut *conn)
        .await
        .map_err(db_error)?;
        if result.rows_affected() == 0 {
            return Err(ApiError::not_found());
        }
    }
    ctx.record_audit(audit_record("kiosk.device.revoked", id.as_uuid(), None))
        .await?;
    // Deliver only after the commit (RT1): the stream's re-check would otherwise
    // still see the device as valid.
    commit(&ctx).await?;
    hub.deliver(Envelope {
        tenant_id: ctx.tenant_id(),
        target_kiosk: Some(id),
        kind: EventKind::SessionRevoked {},
    })
    .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn commit(ctx: &TenantCtx) -> Result<(), ApiError> {
    let tx: TenantTx = ctx.tx_handle().await?;
    tx.commit()
        .await
        .map_err(|e| ApiError::internal(&format!("commit failed: {e}")))
}
