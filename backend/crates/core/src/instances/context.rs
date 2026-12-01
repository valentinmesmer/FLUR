// SPDX-License-Identifier: MIT

//! Construction of the [`TenantContext`] handed to modules, and the seam for
//! the services other core areas provide.
//!
//! ```text
//! TenantCtx (request) ─┐
//! hook / job run ──────┼─► ContextFactory::build ─► TenantContext ─► InstanceEnv ─► module
//!                      │     secrets (this area), audit (this area),
//!                      └─    residents / events / cache  ◄── TenantServices
//! ```
//!
//! [`TenantServices`] (production: [`CoreServices`]) provides the services of
//! the residents and cache areas. Events are queued per context and delivered
//! by [`ContextFactory::finish`] after the commit (RT1).

use std::sync::Arc;

use async_trait::async_trait;
use flur_module_api::{
    ApiError, AuditRecord, AuditRecorder, CacheStore, Clock, PeerReader, Principal,
    ResidentsReader, TenantContext, TenantContextParts, TenantId, TenantTx, TenantTz,
};

use crate::audit::{AuditActor, write_event};
use crate::authz::CoreAuthorizer;
use crate::events::{EventHub, EventKind, EventQueue};
use crate::residents::read::TenantReaders;
use crate::secrets::Secrets;

/// What a service needs to bind itself to one request or job run.
#[derive(Clone)]
pub struct ServiceScope {
    /// The tenant.
    pub tenant_id: TenantId,
    /// The transaction (RLS active) the service must use for database access.
    pub tx: TenantTx,
    /// The tenant's time zone.
    pub time_zone: TenantTz,
    /// The injected clock.
    pub clock: Arc<dyn Clock>,
}

/// Services of other core areas that every module context carries.
pub trait TenantServices: Send + Sync + 'static {
    /// Residents of the scope's tenant.
    fn residents(&self, scope: &ServiceScope) -> Arc<dyn ResidentsReader>;

    /// The cache.
    fn cache(&self) -> Arc<dyn CacheStore>;
}

/// The production [`TenantServices`]: residents from the residents
/// area (bound to the scope's transaction), the shared cache.
#[derive(Clone)]
pub struct CoreServices {
    cache: Arc<dyn CacheStore>,
}

impl CoreServices {
    /// Services backed by `cache`.
    #[must_use]
    pub fn new(cache: Arc<dyn CacheStore>) -> Self {
        Self { cache }
    }
}

impl TenantServices for CoreServices {
    fn residents(&self, scope: &ServiceScope) -> Arc<dyn ResidentsReader> {
        Arc::new(TenantReaders::new(scope.tx.clone()))
    }

    fn cache(&self) -> Arc<dyn CacheStore> {
        Arc::clone(&self.cache)
    }
}

/// Audit recorder bound to a transaction and an actor (requests, hooks, jobs).
struct TxAuditRecorder {
    tx: TenantTx,
    tenant_id: TenantId,
    actor: AuditActor,
}

#[async_trait]
impl AuditRecorder for TxAuditRecorder {
    async fn record(&self, record: AuditRecord) -> Result<(), ApiError> {
        let mut conn = self.tx.conn().await?;
        write_event(&mut conn, Some(self.tenant_id), self.actor, &record).await
    }
}

/// A module-facing context together with the events queued during its run.
pub struct RequestContext {
    /// What modules receive.
    pub tenant: TenantContext,
    queue: Arc<EventQueue>,
}

impl RequestContext {
    /// Queues a core event (`instance.changed`, `view.changed`); delivered after commit.
    pub fn push(&self, kind: EventKind) {
        self.queue.push(kind);
    }
}

/// Builds module contexts and finishes them. Cheap to clone.
#[derive(Clone)]
pub struct ContextFactory {
    clock: Arc<dyn Clock>,
    secrets: Secrets,
    services: Arc<dyn TenantServices>,
    hub: EventHub,
    peers: Arc<dyn PeerReader>,
}

impl ContextFactory {
    /// Creates the factory.
    #[must_use]
    pub fn new(
        clock: Arc<dyn Clock>,
        secrets: Secrets,
        services: Arc<dyn TenantServices>,
        hub: EventHub,
        peers: Arc<dyn PeerReader>,
    ) -> Self {
        Self {
            clock,
            secrets,
            services,
            hub,
            peers,
        }
    }

    /// The module-facing context of one request or run.
    #[must_use]
    pub fn build(
        &self,
        tenant_id: TenantId,
        principal: Principal,
        time_zone: TenantTz,
        tx: TenantTx,
        actor: AuditActor,
    ) -> RequestContext {
        let scope = ServiceScope {
            tenant_id,
            tx: tx.clone(),
            time_zone,
            clock: Arc::clone(&self.clock),
        };
        let queue = Arc::new(EventQueue::new(tenant_id));
        let tenant = TenantContext::new(TenantContextParts {
            tenant_id,
            principal,
            time_zone,
            clock: Arc::clone(&self.clock),
            tx: tx.clone(),
            residents: self.services.residents(&scope),
            secrets: self.secrets.reader(tenant_id, tx.clone()),
            events: Arc::clone(&queue) as Arc<dyn flur_module_api::EventPublisher>,
            audit: Arc::new(TxAuditRecorder {
                tx,
                tenant_id,
                actor,
            }),
            cache: self.services.cache(),
            authorizer: Arc::new(CoreAuthorizer),
        })
        .with_peers(Arc::clone(&self.peers));
        RequestContext { tenant, queue }
    }

    /// Ends a run: on success commits and then delivers the queued events
    /// (rule RT1); otherwise rolls back and drops them.
    ///
    /// # Errors
    /// The commit failed (the events are dropped).
    pub async fn finish(&self, context: &RequestContext, success: bool) -> Result<(), ApiError> {
        let tx = context.tenant.tx_handle();
        if !success {
            if let Err(error) = tx.rollback().await {
                tracing::warn!(%error, "rollback failed");
            }
            return Ok(());
        }
        tx.commit()
            .await
            .map_err(|e| ApiError::internal(&format!("commit failed: {e}")))?;
        for envelope in context.queue.pending() {
            self.hub.deliver(envelope).await;
        }
        Ok(())
    }
}
