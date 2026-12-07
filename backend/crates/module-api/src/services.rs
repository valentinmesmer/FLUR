// SPDX-License-Identifier: MIT

//! Service traits the core implements and injects into module contexts.
//!
//! Modules see only these traits (via [`TenantContext`]
//! and the contexts derived from it), never the core's types. Every service
//! object is **bound to the current request**: it already knows the tenant, the
//! principal and the transaction, so its methods carry no tenant arguments and
//! cannot reach another tenant's data.

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use chrono::NaiveDate;
use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::authz::{Action, AuthzError, Principal};
use crate::context::TenantContext;
use crate::error::ApiError;
use crate::hooks::{MoveInRequest, ResidentChange};
use crate::ids::{InstanceId, ResidentId, TenantId};

/// Read access to residents of the current tenant (core data shared by all modules).
#[async_trait]
pub trait ResidentsReader: Send + Sync {
    /// All residents, ordered by `(entry_date, id)`, including past and future ones.
    async fn list(&self) -> Result<Vec<ResidentSummary>, ApiError>;

    /// Residents living in the flat on `date` (`entry_date <= date < exit_date`).
    async fn active_on(&self, date: NaiveDate) -> Result<Vec<ResidentSummary>, ApiError>;

    /// One resident, `None` if unknown in this tenant.
    async fn get(&self, id: ResidentId) -> Result<Option<ResidentSummary>, ApiError>;
}

/// Decrypts the secrets of one module instance (declared by [`Module::SECRETS`](crate::Module::SECRETS)).
#[async_trait]
pub trait SecretsReader: Send + Sync {
    /// The decrypted value of secret `name` of `instance`, `None` if it is not set. The value
    /// must stay in memory only and is never logged, audited or returned.
    async fn get(&self, instance: InstanceId, name: &str) -> Result<Option<SecretValue>, ApiError>;
}

/// Queues realtime events; they are delivered only after the transaction commits (RT1).
pub trait EventPublisher: Send + Sync {
    /// Queues an `instance.data_changed` event. Dropped when the transaction rolls back.
    fn publish(&self, event: DataChanged);
}

/// Records audit events in the request's transaction.
#[async_trait]
pub trait AuditRecorder: Send + Sync {
    /// Writes one audit row. Actor, actor role, tenant and (for person-related
    /// actions) subject come from the request; the record carries action key,
    /// instance and entity. No values, secrets or free text.
    async fn record(&self, record: AuditRecord) -> Result<(), ApiError>;
}

/// Redis-backed cache. A miss or a Redis error is never a failure: caches are
/// optimizations (concept doc `caching`, rule CA5).
///
/// Keys are complete (`flur:shopping:list:{instance_id}`); the caller includes the
/// tenant/instance id wherever the value is not public. Use [`cache_key`] to build them.
#[async_trait]
pub trait CacheStore: Send + Sync {
    /// The cached bytes, `None` on miss or error.
    async fn get(&self, key: &str) -> Option<Vec<u8>>;

    /// Stores `value` for `ttl`. Errors are logged by the implementation and ignored.
    async fn set(&self, key: &str, value: &[u8], ttl: Duration);

    /// Removes a key. Errors are logged by the implementation and ignored.
    async fn delete(&self, key: &str);

    /// Stores a secret-derived `value` (a session token, say) encrypted under the
    /// tenant secrets key, bound to `tenant` and `key` (rule CA4). Plain `set` must
    /// never carry such values.
    ///
    /// The default implementation stores nothing, so implementors that cannot
    /// encrypt keep compiling and simply never cache sealed values.
    async fn set_sealed(&self, _tenant: TenantId, _key: &str, _value: &str, _ttl: Duration) {}

    /// Reads a value stored with [`set_sealed`](Self::set_sealed) for the same
    /// `tenant` and `key`. `None` on miss, error, wrong tenant or tampering.
    async fn get_sealed(&self, _tenant: TenantId, _key: &str) -> Option<String> {
        None
    }
}

/// JSON helpers on top of [`CacheStore`].
#[async_trait]
pub trait CacheStoreExt: CacheStore {
    /// Reads and decodes a JSON value; a value that does not decode counts as a miss.
    async fn get_json<T: DeserializeOwned + Send>(&self, key: &str) -> Option<T> {
        let bytes = self.get(key).await?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Encodes and stores a JSON value.
    async fn set_json<T: Serialize + Sync>(&self, key: &str, value: &T, ttl: Duration) {
        if let Ok(bytes) = serde_json::to_vec(value) {
            self.set(key, &bytes, ttl).await;
        }
    }
}

impl<T: CacheStore + ?Sized> CacheStoreExt for T {}

/// Builds a cache key `flur:<part>:<part>…`.
///
/// ```
/// use flur_module_api::cache_key;
/// assert_eq!(cache_key(&["shopping", "list", "abc"]), "flur:shopping:list:abc");
/// ```
#[must_use]
pub fn cache_key(parts: &[&str]) -> String {
    let mut key = String::from("flur");
    for part in parts {
        key.push(':');
        key.push_str(part);
    }
    key
}

/// Reads the data of a required module (rule MS2a), mediated by the core.
///
/// A module that declares [`Module::REQUIRES`](crate::Module::REQUIRES) may `GET` the public
/// routes of the oldest enabled instance of each required type. The call runs in-process in the
/// caller's context (same tenant, principal and transaction; the peer route authorizes its own
/// action), so no module names another module's code: the contract is the peer's documented JSON.
/// Do not hold [`TenantContext::tx`] across the call.
#[async_trait]
pub trait PeerReader: Send + Sync {
    /// `GET path` (path and query, starting with `/`) on the oldest enabled instance of
    /// `peer_type`; `None` when the tenant has no such instance.
    ///
    /// # Errors
    /// `caller` does not require `peer_type`, or the peer answered with an error.
    async fn get(
        &self,
        ctx: &TenantContext,
        caller: InstanceId,
        peer_type: &str,
        path: &str,
    ) -> Result<Option<serde_json::Value>, ApiError>;

    /// `true` if the tenant has an enabled instance of `peer_type`.
    ///
    /// # Errors
    /// Database errors.
    async fn exists(&self, ctx: &TenantContext, peer_type: &str) -> Result<bool, ApiError>;
}

/// The single authorization decision (`authorize(principal, action)`, rule P2).
pub trait Authorizer: Send + Sync {
    /// `Ok(())` if `principal` may perform `action`.
    ///
    /// # Errors
    /// [`AuthzError::Forbidden`] otherwise.
    fn authorize(&self, principal: &Principal, action: &Action) -> Result<(), AuthzError>;
}

/// Lets the core invoke module hooks without knowing module types.
///
/// Implemented by the server on top of the [`ModuleRegistry`](crate::ModuleRegistry)
/// and injected into the core. The core calls it with the request's tenant
/// context; the dispatcher runs the hook of every enabled instance of every
/// module that declares one.
#[async_trait]
pub trait ModuleHooksDispatcher: Send + Sync {
    /// Runs every `residency_guard` inside the core's transaction; the first
    /// rejection is returned.
    ///
    /// # Errors
    /// The first guard's error (a module problem with its own code).
    async fn residency_guard(
        &self,
        ctx: &TenantContext,
        request: &MoveInRequest,
    ) -> Result<(), ApiError>;

    /// Runs every `on_resident_changed` after the core's change was committed.
    /// Failures are logged per instance and never abort the caller.
    async fn on_resident_changed(&self, ctx: &TenantContext, change: &ResidentChange);
}

/// A resident as modules see it. Contains no more personal data than needed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResidentSummary {
    /// Resident id.
    pub id: ResidentId,
    /// Display name (`nickname ?? first_name`).
    pub display_name: String,
    /// First day in the flat.
    pub entry_date: NaiveDate,
    /// Move-out day (the day itself is free); `None` while living there.
    pub exit_date: Option<NaiveDate>,
    /// Birthday, if known.
    pub birth_date: Option<NaiveDate>,
}

/// A decrypted secret. Its `Debug` output is redacted; there is no `Display`
/// and no serialization, so it cannot end up in logs or responses by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    /// Wraps a decrypted value (called by the core).
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The plain value. Handle with care; never log it.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue(<redacted>)")
    }
}

/// Event `instance.data_changed` for one module instance (RT6). Carries only an id (RT2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataChanged {
    /// The instance whose data changed.
    pub instance_id: InstanceId,
}

/// One audit event written by [`AuditRecorder`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditRecord {
    /// Stable action key `<area>.<entity>.<verb>`, e.g. `shopping.list.synced`.
    pub action: String,
    /// The module instance the write belongs to, if any.
    pub instance_id: Option<InstanceId>,
    /// The affected entity.
    pub entity_id: Option<Uuid>,
    /// The resident the action was performed for (person-related actions).
    pub subject: Option<ResidentId>,
}

/// `true` if `action` has the form `<area>.<entity>.<verb>` in `[a-z0-9_]`.
///
/// ```
/// use flur_module_api::is_valid_audit_action;
/// assert!(is_valid_audit_action("shopping.list.synced"));
/// assert!(!is_valid_audit_action("completed"));
/// ```
#[must_use]
pub fn is_valid_audit_action(action: &str) -> bool {
    let parts: Vec<&str> = action.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_debug_is_redacted() {
        let secret = SecretValue::new("hunter2");
        assert!(!format!("{secret:?}").contains("hunter2"));
        assert_eq!(secret.expose(), "hunter2");
    }

    #[test]
    fn audit_action_format() {
        assert!(is_valid_audit_action("shopping.list.synced"));
        assert!(!is_valid_audit_action("shopping.list"));
        assert!(!is_valid_audit_action("Shopping.list.synced"));
        assert!(!is_valid_audit_action("a..b"));
    }

    #[test]
    fn cache_keys_follow_the_convention() {
        assert_eq!(cache_key(&["mvg", "de:09162:130"]), "flur:mvg:de:09162:130");
    }
}
