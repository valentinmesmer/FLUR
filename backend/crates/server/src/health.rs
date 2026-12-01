// SPDX-License-Identifier: MIT

//! Operations endpoints (concept doc `observability`).
//!
//! * `GET /health` – liveness: the process answers. No dependencies are touched.
//! * `GET /ready` – readiness: database reachable and all migrations applied
//!   (`200`, `status: ready`; `503`, `not_ready` otherwise). Redis, when configured,
//!   is reported as a check; Redis being down yields `200` with `status: degraded`,
//!   because every Redis use fails open (concept doc `caching`, rule CA5).

use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use utoipa::ToSchema;

use flur_core::auth::UserCtx;
use flur_core::authz::router::{CoreRouter, CoreRoutes};
use flur_module_api::Action;

use crate::migrate;
use crate::state::AppState;

/// Body of `GET /health`.
#[derive(Serialize, ToSchema)]
pub struct Health {
    /// Always `ok`.
    pub status: &'static str,
}

/// Result of one readiness check.
#[derive(Clone, Copy, Serialize, ToSchema, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    /// The check passed.
    Ok,
    /// The check failed.
    Failed,
}

/// The individual readiness checks.
#[derive(Serialize, ToSchema)]
pub struct Checks {
    /// Database reachable.
    pub database: CheckStatus,
    /// All known migrations applied.
    pub migrations: CheckStatus,
    /// Redis answers `PING`. Omitted when `REDIS_URL` is not set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redis: Option<CheckStatus>,
}

/// Body of `GET /ready`.
#[derive(Serialize, ToSchema)]
pub struct Ready {
    /// `ready` or `not_ready`.
    pub status: &'static str,
    /// Per-check results.
    pub checks: Checks,
}

/// Liveness probe.
#[utoipa::path(get, path = "/health", operation_id = "getHealth", responses((status = 200, description = "Process is alive", body = Health)), tag = "operations")]
pub async fn health() -> Json<Health> {
    Json(Health { status: "ok" })
}

/// Readiness probe.
#[utoipa::path(
    get,
    path = "/ready", operation_id = "getReady",
    responses(
        (status = 200, description = "Ready to serve traffic", body = Ready),
        (status = 503, description = "A dependency is not ready", body = Ready),
    ),
    tag = "operations"
)]
pub async fn ready(State(state): State<AppState>) -> Response {
    let (code, status, checks) = readiness(&state).await;
    (code, Json(Ready { status, checks })).into_response()
}

/// Runs all readiness checks: the HTTP status, the overall status word and the checks.
async fn readiness(state: &AppState) -> (StatusCode, &'static str, Checks) {
    let mut checks = run_checks(state).await;
    checks.redis = match &state.redis {
        None => None,
        Some(redis) => Some(if redis.ping().await {
            CheckStatus::Ok
        } else {
            tracing::warn!("readiness: redis check failed");
            CheckStatus::Failed
        }),
    };
    let core_ok = checks.database == CheckStatus::Ok && checks.migrations == CheckStatus::Ok;
    let degraded = checks.redis == Some(CheckStatus::Failed);
    let status = match (core_ok, degraded) {
        (false, _) => "not_ready",
        (true, true) => "degraded",
        (true, false) => "ready",
    };
    let code = if core_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (code, status, checks)
}

/// Body of `GET /api/v1/admin/system`.
#[derive(Serialize, ToSchema)]
pub struct SystemStatus {
    /// Version of the running server.
    pub version: &'static str,
    /// `ready`, `degraded` or `not_ready` (as `GET /ready`).
    pub status: &'static str,
    /// Per-check results (database, migrations, Redis).
    pub checks: Checks,
}

/// Platform status for the admin UI: the readiness checks plus the version.
/// The unauthenticated probes stay minimal; this one is for global admins.
#[utoipa::path(
    get,
    path = "/api/v1/admin/system",
    operation_id = "adminGetSystem",
    responses(
        (status = 200, description = "Status of the platform", body = SystemStatus),
        (status = 403, description = "Not a global admin", body = flur_module_api::Problem),
    ),
    tag = "admin"
)]
pub async fn system(_ctx: UserCtx, State(state): State<AppState>) -> Json<SystemStatus> {
    let (_, status, checks) = readiness(&state).await;
    Json(SystemStatus {
        version: env!("CARGO_PKG_VERSION"),
        status,
        checks,
    })
}

/// The server's own authorized routes (they need the migrators, which the core does not know).
#[must_use]
pub fn routes() -> CoreRoutes<AppState> {
    CoreRouter::<AppState>::new()
        .get("/admin/system", Action::Platform, system)
        .build()
}

async fn run_checks(state: &AppState) -> Checks {
    let probe = async {
        sqlx::query("select 1").execute(&state.db).await?;
        migrate::pending(&state.db, &state.migrators).await
    };
    match tokio::time::timeout(Duration::from_secs(3), probe).await {
        Ok(Ok(pending)) => Checks {
            database: CheckStatus::Ok,
            migrations: if pending.is_empty() {
                CheckStatus::Ok
            } else {
                CheckStatus::Failed
            },
            redis: None,
        },
        Ok(Err(error)) => {
            tracing::warn!(%error, "readiness: database check failed");
            Checks {
                database: CheckStatus::Failed,
                migrations: CheckStatus::Failed,
                redis: None,
            }
        }
        Err(_) => {
            tracing::warn!("readiness: database check timed out");
            Checks {
                database: CheckStatus::Failed,
                migrations: CheckStatus::Failed,
                redis: None,
            }
        }
    }
}
