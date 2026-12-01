// SPDX-License-Identifier: MIT

//! Kiosk devices: management, pairing and the device's own identity (concept
//! doc `kiosk`; rules K1, K2, K4; ADR-008).
//!
//! ```text
//! tenant admin                                  tablet
//!   POST …/kiosk-devices ──► device + code (once)
//!                                  code ──────► POST /kiosk/pair   (public, 5/min/IP)
//!                                  ◄─────────── {device_token, tenant_slug} (once)
//!   DELETE …/kiosk-devices/{id} ─► revoked_at + `session.revoked` to that device
//! ```
//!
//! Device authentication itself (`Authorization: Device <token>`) lives in
//! [`crate::auth::device`]. `kiosk_device` is a platform table without RLS and is
//! filtered by tenant explicitly (like `invitation`).

pub mod code;
pub mod devices;
pub mod pairing;

use axum::extract::{FromRef, FromRequestParts};
use axum::http::request::Parts;
use flur_module_api::{Action, ApiError, KioskId, Principal, TenantId};
use sqlx::PgPool;

use crate::auth::{Authenticator, Identity};
use crate::authz::authorize;
use crate::authz::router::{CoreRouter, CoreRoutes};
use crate::cache::ratelimit::RateLimiter;
use crate::events::EventHub;
use crate::tenancy::Tenancy;
use crate::tenancy::scope::RouteScope;

/// The authenticated kiosk device of a route outside a tenant path
/// (`GET /kiosk/me`). Users are rejected with `403 forbidden`.
#[derive(Clone, Copy, Debug)]
pub struct KioskCtx {
    /// The device.
    pub kiosk_id: KioskId,
    /// The flat it is paired with.
    pub tenant_id: TenantId,
}

impl<S> FromRequestParts<S> for KioskCtx
where
    S: Send + Sync,
    Authenticator: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let scope = RouteScope::from_parts(parts)?;
        let Identity::Device(device) = Identity::from_request_parts(parts, state).await? else {
            return Err(ApiError::forbidden());
        };
        let principal = Principal::Kiosk {
            kiosk_id: device.kiosk_id,
            tenant_id: device.tenant_id,
        };
        authorize(&principal, &scope.action()).map_err(ApiError::from)?;
        scope.mark_authorized();
        Ok(Self {
            kiosk_id: device.kiosk_id,
            tenant_id: device.tenant_id,
        })
    }
}

/// The routes of this area: device management (`Manage`), the device's own
/// identity (`Read`, kiosks only) and the public pairing call.
#[must_use]
pub fn routes<S>() -> CoreRoutes<S>
where
    S: Clone + Send + Sync + 'static,
    Authenticator: FromRef<S>,
    Tenancy: FromRef<S>,
    PgPool: FromRef<S>,
    RateLimiter: FromRef<S>,
    EventHub: FromRef<S>,
{
    CoreRouter::new()
        .get(
            "/tenants/{tenant_id}/kiosk-devices",
            Action::Manage,
            devices::list_devices,
        )
        .post(
            "/tenants/{tenant_id}/kiosk-devices",
            Action::Manage,
            devices::create_device,
        )
        .post(
            "/tenants/{tenant_id}/kiosk-devices/{id}/pairing-code",
            Action::Manage,
            devices::new_pairing_code,
        )
        .delete(
            "/tenants/{tenant_id}/kiosk-devices/{id}",
            Action::Manage,
            devices::revoke_device,
        )
        .get("/kiosk/me", Action::Read, pairing::kiosk_me)
        .public_post("/kiosk/pair", pairing::pair)
        .build()
}
