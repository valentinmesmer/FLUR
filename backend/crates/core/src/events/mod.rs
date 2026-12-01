// SPDX-License-Identifier: MIT

//! Realtime events (concept doc `realtime`; rules RT1–RT6, ADR-010).
//!
//! ```text
//! handler / job ─► EventQueue::publish (queued, RT1)
//!        commit ─► EventQueue::flush ─► EventHub::deliver ─► Redis PUBLISH flur:events
//!                                                                   │
//!        every instance: EventHub subscriber ◄─────────────────────┘
//!                 │ local broadcast
//!        SSE connections of the tenant (GET /tenants/{t}/events, RT3)
//! ```
//!
//! Events are thin: a type and ids, never domain or personal data (RT2).
//! Delivery is best effort (RT4); clients re-fetch on reconnect.

pub mod hub;
pub mod sse;

use std::sync::{Mutex, PoisonError};

use axum::extract::FromRef;
use flur_module_api::{
    Action, DataChanged, EventPublisher, InstanceId, KioskId, Principal, TenantId,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::auth::Authenticator;
use crate::authz::router::{CoreRouter, CoreRoutes};
use crate::tenancy::Tenancy;

pub use hub::EventHub;

/// The event types of the wire protocol (`event:` name and `data:` payload).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data")]
pub enum EventKind {
    /// Data of one instance changed (RT6); clients invalidate that instance's queries.
    #[serde(rename = "instance.data_changed")]
    InstanceDataChanged {
        /// The instance.
        instance_id: InstanceId,
    },
    /// Configuration, name or enabled flag of an instance changed.
    #[serde(rename = "instance.changed")]
    InstanceChanged {
        /// The instance.
        instance_id: InstanceId,
    },
    /// A tenant-wide view changed.
    #[serde(rename = "view.changed")]
    ViewChanged {
        /// `"tenant"`.
        scope: String,
    },
    /// Residents changed.
    #[serde(rename = "residents.changed")]
    ResidentsChanged {},
    /// The connection's principal is no longer valid; the stream closes (RT5).
    #[serde(rename = "session.revoked")]
    SessionRevoked {},
}

impl EventKind {
    /// The `event:` name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::InstanceDataChanged { .. } => "instance.data_changed",
            Self::InstanceChanged { .. } => "instance.changed",
            Self::ViewChanged { .. } => "view.changed",
            Self::ResidentsChanged {} => "residents.changed",
            Self::SessionRevoked {} => "session.revoked",
        }
    }

    /// The `data:` payload.
    #[must_use]
    pub fn data(&self) -> Value {
        serde_json::to_value(self)
            .ok()
            .and_then(|value| value.get("data").cloned())
            .unwrap_or(Value::Null)
    }
}

/// An event as it travels between instances (the Redis payload).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    /// The tenant the event belongs to; delivery never crosses tenants (RT3).
    pub tenant_id: TenantId,
    /// Restricts delivery to the connections of one kiosk device; `None` for
    /// every connection of the tenant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_kiosk: Option<KioskId>,
    /// What happened.
    pub kind: EventKind,
}

impl Envelope {
    /// `true` if a connection of `tenant_id` acting as `principal` receives this event.
    #[must_use]
    pub fn reaches(&self, tenant_id: TenantId, principal: &Principal) -> bool {
        if self.tenant_id != tenant_id {
            return false;
        }
        match (self.target_kiosk, principal) {
            (None, _) => true,
            (Some(target), Principal::Kiosk { kiosk_id, .. }) => target == *kiosk_id,
            (Some(_), Principal::User { .. }) => false,
        }
    }
}

/// Events of one transaction.
///
/// Events are queued while the transaction runs and delivered by
/// [`EventQueue::flush`], which the caller invokes **after the commit** (RT1).
/// A queue that is dropped, e.g. because the transaction rolled back, delivers
/// nothing (RT3). Implements the module contract [`EventPublisher`].
#[derive(Debug)]
pub struct EventQueue {
    tenant_id: TenantId,
    pending: Mutex<Vec<Envelope>>,
}

impl EventQueue {
    /// An empty queue for `tenant_id`.
    #[must_use]
    pub fn new(tenant_id: TenantId) -> Self {
        Self {
            tenant_id,
            pending: Mutex::new(Vec::new()),
        }
    }

    /// Queues an event for every connection of the tenant.
    pub fn push(&self, kind: EventKind) {
        self.push_envelope(None, kind);
    }

    /// Queues an event for the connections of one kiosk device only.
    pub fn push_for_kiosk(&self, kiosk_id: KioskId, kind: EventKind) {
        self.push_envelope(Some(kiosk_id), kind);
    }

    fn push_envelope(&self, target_kiosk: Option<KioskId>, kind: EventKind) {
        let envelope = Envelope {
            tenant_id: self.tenant_id,
            target_kiosk,
            kind,
        };
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(envelope);
    }

    /// The queued events (for inspection in tests and diagnostics).
    #[must_use]
    pub fn pending(&self) -> Vec<Envelope> {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Delivers the queued events. Call only after the transaction committed.
    pub async fn flush(self, hub: &EventHub) {
        let pending = self
            .pending
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        for envelope in pending {
            hub.deliver(envelope).await;
        }
    }
}

impl EventPublisher for EventQueue {
    fn publish(&self, event: DataChanged) {
        self.push(EventKind::InstanceDataChanged {
            instance_id: event.instance_id,
        });
    }
}

/// Routes of the realtime area.
///
/// `GET /tenants/{tenant_id}/events` (action `Read`): the event stream of the
/// caller's tenant. Devices and members both read; the tenant extractor
/// enforces membership and the kiosk binding.
pub fn routes<S>() -> CoreRoutes<S>
where
    S: Clone + Send + Sync + 'static,
    EventHub: FromRef<S>,
    Authenticator: FromRef<S>,
    Tenancy: FromRef<S>,
{
    CoreRouter::<S>::new()
        .get("/tenants/{tenant_id}/events", Action::Read, sse::stream)
        .build()
}
