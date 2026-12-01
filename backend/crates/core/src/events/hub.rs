// SPDX-License-Identifier: MIT

//! The per-instance event hub: publishes to Redis, subscribes to Redis and fans
//! events out to the local SSE connections (concept doc `realtime`; ADR-009).
//!
//! Every backend instance runs one subscriber for the whole `flur:events`
//! channel. Local connections filter by tenant (RT3). If Redis is not
//! configured or a publish fails, the event is delivered to the local
//! connections only: a single instance keeps working without Redis, and other
//! instances fall back to the clients' polling (RT4, SC4).

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use sqlx::PgPool;
use tokio::sync::{broadcast, oneshot, watch};
use tokio::task::JoinHandle;

use super::Envelope;
use crate::cache::Redis;
use crate::cache::keys::EVENTS_CHANNEL;

/// Capacity of the local fan-out. A connection that falls further behind skips
/// events and is expected to re-fetch (RT4).
const LOCAL_CAPACITY: usize = 256;

/// How long [`EventHub::start_subscriber`] waits for the first subscription.
const SUBSCRIBE_WAIT: Duration = Duration::from_secs(2);

/// Shared handle of one backend instance. Cheap to clone.
#[derive(Clone)]
pub struct EventHub(Arc<Inner>);

struct Inner {
    pool: PgPool,
    redis: Option<Redis>,
    local: broadcast::Sender<Envelope>,
    shutdown: watch::Sender<bool>,
}

impl std::fmt::Debug for EventHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventHub")
            .field("redis", &self.0.redis.is_some())
            .finish_non_exhaustive()
    }
}

impl EventHub {
    /// A hub for this instance. `redis` `None` means local delivery only.
    /// `pool` is used to re-check connection principals (RT5).
    #[must_use]
    pub fn new(pool: PgPool, redis: Option<Redis>) -> Self {
        let (local, _) = broadcast::channel(LOCAL_CAPACITY);
        let (shutdown, _) = watch::channel(false);
        Self(Arc::new(Inner {
            pool,
            redis,
            local,
            shutdown,
        }))
    }

    /// The database pool used for principal checks.
    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.0.pool
    }

    /// Receives every event delivered to this instance (all tenants; connections filter).
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Envelope> {
        self.0.local.subscribe()
    }

    /// Observes the shutdown flag (`true` once [`close`](Self::close) was called).
    #[must_use]
    pub fn shutdown_receiver(&self) -> watch::Receiver<bool> {
        self.0.shutdown.subscribe()
    }

    /// Starts the shutdown: SSE streams send a retry hint and end, subscriber
    /// and job loops stop (SC8). Idempotent.
    pub fn close(&self) {
        self.0.shutdown.send_replace(true);
    }

    /// Publishes an event to every instance, or to the local connections when
    /// Redis is not available. Never fails: delivery is best effort (RT4).
    pub async fn deliver(&self, envelope: Envelope) {
        if let Some(redis) = &self.0.redis {
            match serde_json::to_vec(&envelope) {
                Ok(payload) => {
                    if redis.publish(EVENTS_CHANNEL, &payload).await {
                        return;
                    }
                }
                Err(error) => tracing::error!(%error, "event serialization failed"),
            }
        }
        // Local delivery only: no receivers is not an error.
        let _ = self.0.local.send(envelope);
    }

    /// Starts the Redis subscriber of this instance. Returns once the first
    /// subscription is confirmed, or after [`SUBSCRIBE_WAIT`] (the subscriber
    /// keeps retrying in the background). Without Redis it does nothing.
    pub async fn start_subscriber(&self) -> JoinHandle<()> {
        let Some(redis) = self.0.redis.clone() else {
            return tokio::spawn(async {});
        };
        let (ready_tx, ready_rx) = oneshot::channel();
        let hub = self.clone();
        let handle = tokio::spawn(async move { hub.subscriber_loop(redis, ready_tx).await });
        let _ = tokio::time::timeout(SUBSCRIBE_WAIT, ready_rx).await;
        handle
    }

    async fn subscriber_loop(self, redis: Redis, ready: oneshot::Sender<()>) {
        let mut ready = Some(ready);
        let mut shutdown = self.shutdown_receiver();
        let mut attempt: u32 = 0;
        loop {
            if *shutdown.borrow() {
                return;
            }
            if let Some(mut messages) = redis.subscribe(EVENTS_CHANNEL).await {
                if let Some(ready) = ready.take() {
                    let _ = ready.send(());
                }
                attempt = 0;
                loop {
                    tokio::select! {
                        changed = shutdown.changed() => {
                            if changed.is_err() || *shutdown.borrow() {
                                return;
                            }
                        }
                        message = messages.next() => {
                            let Some(message) = message else { break };
                            match serde_json::from_slice::<Envelope>(message.get_payload_bytes()) {
                                Ok(envelope) => {
                                    let _ = self.0.local.send(envelope);
                                }
                                Err(error) => {
                                    tracing::warn!(%error, "dropping malformed realtime event");
                                }
                            }
                        }
                    }
                }
                tracing::warn!("redis subscription ended, reconnecting");
            }
            attempt = attempt.saturating_add(1);
            let backoff = reconnect_delay(attempt);
            tokio::select! {
                () = tokio::time::sleep(backoff) => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        return;
                    }
                }
            }
        }
    }
}

/// Exponential backoff from 250 ms to 8 s, with up to 250 ms of jitter so that
/// instances do not reconnect in lockstep after a Redis restart.
#[must_use]
pub fn reconnect_delay(attempt: u32) -> Duration {
    let base = 250u64.saturating_mul(1u64 << attempt.min(5)).min(8_000);
    let jitter = u64::from(uuid::Uuid::new_v4().as_u128() as u32) % 250;
    Duration::from_millis(base + jitter)
}
