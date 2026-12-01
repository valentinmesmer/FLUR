// SPDX-License-Identifier: MIT

//! Request contexts handed to module code.
//!
//! The core builds a [`TenantContext`] per request (or per job run): the
//! tenant, the principal, the clock, the transaction with the tenant GUC set
//! (so RLS is active) and the service handles. Modules receive it through:
//!
//! * [`InstanceCtx<C>`] – route handlers, jobs, hooks: the tenant context plus the instance and its typed config;
//! * [`ValidationCtx`] – `Module::validate`;
//! * [`HelperCtx`] – config helper routes.
//!
//! All three dereference to [`TenantContext`]. A module gets **nothing else**:
//! no pool, no core types, no other module.

use std::future::Future;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use serde::de::DeserializeOwned;
use sqlx::{PgConnection, Postgres, Transaction};
use tokio::sync::{Mutex, OwnedMutexGuard};
use uuid::Uuid;

use crate::authz::{Action, Actor, Principal};
use crate::error::ApiError;
use crate::ids::{InstanceId, ResidentId, TenantId};
use crate::services::{
    AuditRecord, AuditRecorder, Authorizer, CacheStore, DataChanged, EventPublisher, PeerReader,
    ResidentsReader, SecretValue, SecretsReader, is_valid_audit_action,
};
use crate::time::{Clock, TenantTz};

/// The request's database transaction, with `app.tenant_id` already set so
/// that FORCE RLS applies.
///
/// Cheap to clone (shared handle). Statements run through the guard returned by
/// [`TenantTx::conn`]:
///
/// ```ignore
/// let mut conn = ctx.tx().await?;
/// let rows = sqlx::query("select …").fetch_all(&mut *conn).await?;
/// ```
///
/// Never add `WHERE tenant_id = …` by hand; the policy does that. The core
/// commits the transaction after a successful response and rolls it back on error.
///
/// **A [`TxGuard`] is a short, scoped borrow.** Never hold it across an `.await` on
/// anything else from the context (residents, secrets, peers, hooks, or a helper that
/// calls `ctx.tx()` itself). Read services first, then take the guard in a tight block:
/// `let x = { let mut conn = ctx.tx().await?; … };`. A request is one sequential
/// future, so a second lock while a guard is alive is reentrancy and fails fast with an
/// internal error instead of deadlocking.
#[derive(Clone)]
pub struct TenantTx(Arc<Mutex<Option<Transaction<'static, Postgres>>>>);

impl TenantTx {
    /// Wraps an open transaction (called by the core).
    #[must_use]
    pub fn new(tx: Transaction<'static, Postgres>) -> Self {
        Self(Arc::new(Mutex::new(Some(tx))))
    }

    /// A transaction handle without a database. [`TenantTx::conn`] fails with an
    /// internal error. For tests and for contexts that never touch the database.
    #[must_use]
    pub fn detached() -> Self {
        Self(Arc::new(Mutex::new(None)))
    }

    /// Locks the transaction for the duration of the returned guard. Keep the guard
    /// short-lived and never hold it across another context call (see [`TenantTx`]).
    ///
    /// # Errors
    /// Internal error if the transaction was already finished or is detached, or if a
    /// guard is still alive (reentrancy; fails immediately instead of waiting).
    pub async fn conn(&self) -> Result<TxGuard, ApiError> {
        let Ok(guard) = Arc::clone(&self.0).try_lock_owned() else {
            return Err(ApiError::internal(
                "request transaction is already locked; drop the TxGuard before calling another service",
            ));
        };
        if guard.is_none() {
            return Err(ApiError::internal("transaction is not available"));
        }
        Ok(TxGuard(guard))
    }

    /// Commits the transaction (called by the core). No-op when already finished.
    ///
    /// # Errors
    /// Database errors from the commit.
    pub async fn commit(&self) -> Result<(), sqlx::Error> {
        let tx = self.0.lock().await.take();
        match tx {
            Some(tx) => tx.commit().await,
            None => Ok(()),
        }
    }

    /// Rolls the transaction back (called by the core). No-op when already finished.
    ///
    /// # Errors
    /// Database errors from the rollback.
    pub async fn rollback(&self) -> Result<(), sqlx::Error> {
        let tx = self.0.lock().await.take();
        match tx {
            Some(tx) => tx.rollback().await,
            None => Ok(()),
        }
    }
}

impl std::fmt::Debug for TenantTx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TenantTx")
    }
}

/// Exclusive access to the transaction's connection; use as `&mut *guard`
/// wherever an sqlx executor is expected.
pub struct TxGuard(OwnedMutexGuard<Option<Transaction<'static, Postgres>>>);

impl Deref for TxGuard {
    type Target = PgConnection;

    fn deref(&self) -> &PgConnection {
        self.0.as_deref().expect("checked in TenantTx::conn")
    }
}

impl DerefMut for TxGuard {
    fn deref_mut(&mut self) -> &mut PgConnection {
        self.0.as_deref_mut().expect("checked in TenantTx::conn")
    }
}

/// Everything the core puts into a [`TenantContext`].
pub struct TenantContextParts {
    /// The tenant of the request (from the path, verified by the core).
    pub tenant_id: TenantId,
    /// The authenticated caller.
    pub principal: Principal,
    /// The tenant's IANA time zone.
    pub time_zone: TenantTz,
    /// The injected clock (rule T1).
    pub clock: Arc<dyn Clock>,
    /// Transaction with RLS.
    pub tx: TenantTx,
    /// Residents of the tenant.
    pub residents: Arc<dyn ResidentsReader>,
    /// Instance secrets.
    pub secrets: Arc<dyn SecretsReader>,
    /// Realtime events (queued until commit).
    pub events: Arc<dyn EventPublisher>,
    /// Audit trail.
    pub audit: Arc<dyn AuditRecorder>,
    /// Cache.
    pub cache: Arc<dyn CacheStore>,
    /// The authorization decision.
    pub authorizer: Arc<dyn Authorizer>,
}

/// The tenant-scoped context of one request or job run. Cheap to clone.
#[derive(Clone)]
pub struct TenantContext(Arc<TenantContextParts>, Option<Arc<dyn PeerReader>>);

impl TenantContext {
    /// Assembles a context (called by the core and by test helpers).
    #[must_use]
    pub fn new(parts: TenantContextParts) -> Self {
        Self(Arc::new(parts), None)
    }

    /// Adds the reader for required modules (called by the core).
    #[must_use]
    pub fn with_peers(mut self, peers: Arc<dyn PeerReader>) -> Self {
        self.1 = Some(peers);
        self
    }

    /// `true` if the tenant has an enabled instance of module type `peer_type`.
    ///
    /// # Errors
    /// Database errors; internal error without a peer reader (test contexts).
    pub async fn peer_exists(&self, peer_type: &str) -> Result<bool, ApiError> {
        self.peers()?.exists(self, peer_type).await
    }

    /// The tenant.
    #[must_use]
    pub fn tenant_id(&self) -> TenantId {
        self.0.tenant_id
    }

    /// The authenticated caller.
    #[must_use]
    pub fn principal(&self) -> &Principal {
        &self.0.principal
    }

    /// Who is acting: a user (with their resident, if linked) or a kiosk. Modules use it
    /// to skip "for whom?" questions the context already answers.
    #[must_use]
    pub fn actor(&self) -> Actor {
        self.0.principal.actor()
    }

    /// The tenant's time zone.
    #[must_use]
    pub fn time_zone(&self) -> TenantTz {
        self.0.time_zone
    }

    /// The injected clock.
    #[must_use]
    pub fn clock(&self) -> &dyn Clock {
        &*self.0.clock
    }

    /// "Today" in the tenant's time zone.
    #[must_use]
    pub fn today(&self) -> chrono::NaiveDate {
        self.0.clock.today_in(self.0.time_zone)
    }

    fn peers(&self) -> Result<&Arc<dyn PeerReader>, ApiError> {
        self.1
            .as_ref()
            .ok_or_else(|| ApiError::internal("peer reader is not available"))
    }

    /// Locks the request's transaction (RLS active). See [`TenantTx`].
    ///
    /// # Errors
    /// Internal error if no transaction is available.
    pub async fn tx(&self) -> Result<TxGuard, ApiError> {
        self.0.tx.conn().await
    }

    /// The transaction handle itself (for the core).
    #[must_use]
    pub fn tx_handle(&self) -> &TenantTx {
        &self.0.tx
    }

    /// Read access to residents.
    #[must_use]
    pub fn residents(&self) -> &dyn ResidentsReader {
        &*self.0.residents
    }

    /// Secret access by instance and name (modules use [`InstanceCtx::secret`]).
    #[must_use]
    pub fn secrets(&self) -> &dyn SecretsReader {
        &*self.0.secrets
    }

    /// Event queue.
    #[must_use]
    pub fn events(&self) -> &dyn EventPublisher {
        &*self.0.events
    }

    /// Cache.
    #[must_use]
    pub fn cache(&self) -> &dyn CacheStore {
        &*self.0.cache
    }

    /// Checks the principal against `action` – the only permission decision (rule P2).
    ///
    /// # Errors
    /// `403 forbidden`.
    pub fn authorize(&self, action: &Action) -> Result<(), ApiError> {
        self.0
            .authorizer
            .authorize(&self.0.principal, action)
            .map_err(ApiError::from)
    }

    /// Records an audit event without instance scope.
    ///
    /// # Errors
    /// Database errors of the audit write.
    pub async fn record_audit(&self, record: AuditRecord) -> Result<(), ApiError> {
        debug_assert!(
            is_valid_audit_action(&record.action),
            "audit action `{}` must be <area>.<entity>.<verb>",
            record.action
        );
        self.0.audit.record(record).await
    }
}

/// What the core hands to the module router for one request to an instance
/// route, type-erased over the module's config type.
///
/// The core inserts it into the request extensions after it resolved the
/// tenant, the principal and the instance (and checked that the instance and
/// its type are enabled); the router turns it into an [`InstanceCtx`].
#[derive(Clone)]
pub struct InstanceEnv {
    /// Tenant context.
    pub tenant: TenantContext,
    /// The addressed instance.
    pub instance_id: InstanceId,
    /// The instance config, already migrated to the module's `CONFIG_VERSION`.
    pub config: Arc<serde_json::Value>,
}

/// Context of an instance-scoped operation: route handler, job, hook.
///
/// Carries the typed, migrated config `C`. Dereferences to [`TenantContext`].
pub struct InstanceCtx<C> {
    tenant: TenantContext,
    instance_id: InstanceId,
    config: Arc<C>,
}

impl<C> Clone for InstanceCtx<C> {
    fn clone(&self) -> Self {
        Self {
            tenant: self.tenant.clone(),
            instance_id: self.instance_id,
            config: Arc::clone(&self.config),
        }
    }
}

impl<C> Deref for InstanceCtx<C> {
    type Target = TenantContext;

    fn deref(&self) -> &TenantContext {
        &self.tenant
    }
}

impl<C> InstanceCtx<C> {
    /// Assembles a context from an already typed config.
    #[must_use]
    pub fn new(tenant: TenantContext, instance_id: InstanceId, config: Arc<C>) -> Self {
        Self {
            tenant,
            instance_id,
            config,
        }
    }

    /// The instance.
    #[must_use]
    pub fn instance_id(&self) -> InstanceId {
        self.instance_id
    }

    /// The typed config.
    #[must_use]
    pub fn config(&self) -> &C {
        &self.config
    }

    /// The decrypted secret `name` of this instance (one of [`Module::SECRETS`](crate::Module::SECRETS)),
    /// `None` while the tenant admin has not set it.
    ///
    /// # Errors
    /// Database errors, missing `SECRETS_KEY`, an undecryptable row.
    pub async fn secret(&self, name: &str) -> Result<Option<SecretValue>, ApiError> {
        self.tenant.secrets().get(self.instance_id, name).await
    }

    /// `GET path` on the oldest enabled instance of the required module `peer_type`
    /// ([`Module::REQUIRES`](crate::Module::REQUIRES), see [`PeerReader`]), as JSON; `None` when
    /// the tenant has no such instance. Never call it while holding [`TenantContext::tx`].
    ///
    /// # Errors
    /// `peer_type` is not required by this module, or the peer failed.
    pub async fn peer_get<T: DeserializeOwned>(
        &self,
        peer_type: &str,
        path: &str,
    ) -> Result<Option<T>, ApiError> {
        let value = self
            .tenant
            .peers()?
            .get(&self.tenant, self.instance_id, peer_type, path)
            .await?;
        value
            .map(|value| {
                serde_json::from_value(value).map_err(|e| {
                    ApiError::internal(&format!("{peer_type} answered unexpectedly: {e}"))
                })
            })
            .transpose()
    }

    /// Queues `instance.data_changed` for this instance; delivered after commit.
    pub fn publish_data_changed(&self) {
        self.tenant.events().publish(DataChanged {
            instance_id: self.instance_id,
        });
    }

    /// Records an audit event for this instance (rule A1). `subject` is the
    /// resident of a person-related action.
    ///
    /// # Errors
    /// Database errors of the audit write.
    pub async fn audit(
        &self,
        action: &str,
        entity_id: Option<Uuid>,
        subject: Option<ResidentId>,
    ) -> Result<(), ApiError> {
        self.tenant
            .record_audit(AuditRecord {
                action: action.to_owned(),
                instance_id: Some(self.instance_id),
                entity_id,
                subject,
            })
            .await
    }
}

impl<C: DeserializeOwned> InstanceCtx<C> {
    /// Builds the typed context from the core's type-erased environment.
    ///
    /// # Errors
    /// Internal error if the stored config does not deserialize into `C`
    /// (the core validates and migrates configs, so this indicates a bug).
    pub fn from_env(env: &InstanceEnv) -> Result<Self, ApiError> {
        let config: C = serde_json::from_value((*env.config).clone()).map_err(|e| {
            ApiError::internal(&format!("stored config does not match module: {e}"))
        })?;
        Ok(Self::new(
            env.tenant.clone(),
            env.instance_id,
            Arc::new(config),
        ))
    }
}

impl<S, C> FromRequestParts<S> for InstanceCtx<C>
where
    S: Send + Sync,
    C: Send + Sync + 'static,
{
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let ctx = parts.extensions.get::<InstanceCtx<C>>().cloned();
        async move {
            ctx.ok_or_else(|| {
                ApiError::internal("InstanceCtx requested on a route not built by ModuleRouter")
            })
        }
    }
}

/// Context of `Module::validate`.
pub struct ValidationCtx {
    tenant: TenantContext,
    instance_id: Option<InstanceId>,
}

impl ValidationCtx {
    /// Creates the context. `instance_id` is `None` when an instance is being created.
    #[must_use]
    pub fn new(tenant: TenantContext, instance_id: Option<InstanceId>) -> Self {
        Self {
            tenant,
            instance_id,
        }
    }

    /// The instance being updated; `None` on create.
    #[must_use]
    pub fn instance_id(&self) -> Option<InstanceId> {
        self.instance_id
    }
}

impl Deref for ValidationCtx {
    type Target = TenantContext;

    fn deref(&self) -> &TenantContext {
        &self.tenant
    }
}

/// Context of config helper routes (`/module-types/{type}/helpers/…`, always `Manage`).
#[derive(Clone)]
pub struct HelperCtx {
    tenant: TenantContext,
}

impl HelperCtx {
    /// Creates the context.
    #[must_use]
    pub fn new(tenant: TenantContext) -> Self {
        Self { tenant }
    }
}

impl Deref for HelperCtx {
    type Target = TenantContext;

    fn deref(&self) -> &TenantContext {
        &self.tenant
    }
}

impl<S: Send + Sync> FromRequestParts<S> for HelperCtx {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let ctx = parts.extensions.get::<HelperCtx>().cloned();
        async move {
            ctx.ok_or_else(|| {
                ApiError::internal("HelperCtx requested on a route not built by HelperRouter")
            })
        }
    }
}
