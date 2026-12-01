// SPDX-License-Identifier: MIT

//! The SSE endpoint `GET /api/v1/tenants/{tenant_id}/events` (concept doc
//! `realtime`, "Endpoint").
//!
//! Each connection holds its own subscription to the instance hub and sees
//! only events of its tenant that address its principal (RT2, RT3). Every
//! [`HEARTBEAT`] a comment keeps the connection open. Every [`REVALIDATE`] the
//! principal is checked again: a revoked kiosk, a removed membership, a
//! moved-out member (P9) or a disabled user ends the stream with `session.revoked` (RT5). On shutdown the
//! stream sends a `retry` hint and ends (SC8).

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::State;
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use flur_module_api::{ApiError, KioskId, Principal, TenantId, UserId};
use futures::StreamExt;
use futures::stream::{self, Stream};
use sqlx::PgPool;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, watch};

use super::hub::EventHub;
use super::{Envelope, EventKind};
use crate::tenancy::{Tenancy, TenantCtx};

/// Heartbeat comment interval (concept doc `realtime`).
pub const HEARTBEAT: Duration = Duration::from_secs(25);

/// Reconnect hint sent when the server closes the stream.
pub const RETRY: Duration = Duration::from_secs(5);

/// Interval of the principal re-check (RT5).
pub const REVALIDATE: Duration = Duration::from_secs(60);

struct Connection {
    pool: PgPool,
    tenancy: Tenancy,
    tenant_id: TenantId,
    principal: Principal,
    events: broadcast::Receiver<Envelope>,
    shutdown: watch::Receiver<bool>,
    revalidate: tokio::time::Interval,
    done: bool,
}

/// The handler. `TenantCtx` authenticates, resolves the tenant (404) and
/// authorizes `Read` (403) before the stream starts.
pub async fn stream(
    ctx: TenantCtx,
    State(hub): State<EventHub>,
    State(tenancy): State<Tenancy>,
) -> impl IntoResponse {
    let mut revalidate =
        tokio::time::interval_at(tokio::time::Instant::now() + REVALIDATE, REVALIDATE);
    revalidate.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let connection = Connection {
        pool: hub.pool().clone(),
        tenancy,
        tenant_id: ctx.tenant_id(),
        principal: ctx.principal().clone(),
        events: hub.subscribe(),
        shutdown: hub.shutdown_receiver(),
        revalidate,
        done: false,
    };
    let hint = stream::once(async { Ok::<Event, Infallible>(Event::default().retry(RETRY)) });
    Sse::new(hint.chain(events(connection))).keep_alive(KeepAlive::new().interval(HEARTBEAT))
}

fn events(connection: Connection) -> impl Stream<Item = Result<Event, Infallible>> {
    stream::unfold(connection, next_event)
}

async fn next_event(mut c: Connection) -> Option<(Result<Event, Infallible>, Connection)> {
    loop {
        if c.done {
            return None;
        }
        if *c.shutdown.borrow() {
            c.done = true;
            return Some((Ok(Event::default().retry(RETRY)), c));
        }
        tokio::select! {
            biased;
            changed = c.shutdown.changed() => {
                if changed.is_err() {
                    c.done = true;
                }
                // Loop: the flag check above sends the retry hint.
            }
            _ = c.revalidate.tick() => {
                if !principal_still_valid(&c.pool, &c.tenancy, c.tenant_id, &c.principal).await {
                    c.done = true;
                    let revoked = EventKind::SessionRevoked {};
                    return Some((Ok(to_sse(&revoked)), c));
                }
            }
            received = c.events.recv() => match received {
                Ok(envelope) if envelope.reaches(c.tenant_id, &c.principal) => {
                    if matches!(envelope.kind, EventKind::SessionRevoked {}) {
                        c.done = true;
                    }
                    return Some((Ok(to_sse(&envelope.kind)), c));
                }
                Ok(_) => {}
                Err(RecvError::Lagged(skipped)) => {
                    // Best effort (RT4): the client re-fetches after reconnecting.
                    tracing::warn!(skipped, "realtime connection lagged");
                }
                Err(RecvError::Closed) => {
                    c.done = true;
                }
            }
        }
    }
}

fn to_sse(kind: &EventKind) -> Event {
    Event::default()
        .event(kind.name())
        .data(kind.data().to_string())
}

/// `true` while the principal may still read the tenant's events.
///
/// A kiosk needs an unrevoked device in a non-archived tenant; a user needs an
/// enabled account and the right to enter the flat (P9). A database error keeps the stream open: events carry no
/// data, and the next check runs in a minute.
async fn principal_still_valid(
    pool: &PgPool,
    tenancy: &Tenancy,
    tenant_id: TenantId,
    principal: &Principal,
) -> bool {
    let result = match principal {
        Principal::Kiosk {
            kiosk_id,
            tenant_id,
        } => kiosk_valid(pool, *kiosk_id, *tenant_id)
            .await
            .map_err(|e| ApiError::internal(&e)),
        Principal::User {
            user_id,
            global_admin,
            ..
        } => match user_enabled(pool, *user_id).await {
            Ok(true) => tenancy.may_enter(tenant_id, *user_id, *global_admin).await,
            other => other.map_err(|e| ApiError::internal(&e)),
        },
    };
    match result {
        Ok(valid) => valid,
        Err(error) => {
            tracing::warn!(?error, "principal re-check failed, keeping the stream open");
            true
        }
    }
}

async fn kiosk_valid(
    pool: &PgPool,
    kiosk_id: KioskId,
    tenant_id: TenantId,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "select exists (select 1 from kiosk_device d join tenant t on t.id = d.tenant_id \
         where d.id = $1 and d.tenant_id = $2 and d.revoked_at is null and t.archived_at is null)",
    )
    .bind(kiosk_id)
    .bind(tenant_id)
    .fetch_one(pool)
    .await
}

async fn user_enabled(pool: &PgPool, user_id: UserId) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "select exists (select 1 from app_user where id = $1 and disabled_at is null)",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
}
