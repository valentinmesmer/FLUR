// SPDX-License-Identifier: MIT

//! Redis access: the shared cache, throttles and rate limits (concept docs
//! `caching` and `scalability`; rules CA5, SC4, SC7).
//!
//! Redis is the only cache and the only shared counter store. Every call has a
//! timeout of [`REDIS_TIMEOUT`]. Errors and timeouts are logged at `warn` and
//! answered as cache misses ([`CacheStore`]), as "no marker" ([`acquire_throttle`])
//! or as "allowed" ([`ratelimit::RateLimiter`]), so Redis being down never fails
//! a request. The connection is established lazily: a process starts and serves
//! while Redis is unreachable and reconnects on later calls.
//!
//! Why `redis` 1.x with `tokio-comp` and `connection-manager`: it is the
//! maintained reference client, the connection manager reconnects by itself,
//! and the feature set is the smallest that covers pub/sub and Lua scripts.

pub mod keys;
pub mod ratelimit;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use flur_module_api::CacheStore;
use redis::FromRedisValue;
use redis::aio::{ConnectionManager, PubSubStream};
use tokio::sync::OnceCell;

/// Timeout of every Redis call (rule SC7).
pub const REDIS_TIMEOUT: Duration = Duration::from_secs(1);

/// After a failed connection attempt, no new attempt is made for this long, so
/// a dead Redis does not add a timeout to every request.
const RECONNECT_BACKOFF: Duration = Duration::from_secs(5);

/// A handle to Redis. Cheap to clone; shared by the application state.
#[derive(Clone)]
pub struct Redis(Arc<Inner>);

struct Inner {
    client: redis::Client,
    connection: OnceCell<ConnectionManager>,
    retry_after: Mutex<Option<Instant>>,
}

impl std::fmt::Debug for Redis {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The URL may contain a password: never print it.
        f.write_str("Redis(<configured>)")
    }
}

impl Redis {
    /// Validates the URL. No connection is opened here.
    ///
    /// # Errors
    /// A malformed URL.
    pub fn new(url: &str) -> Result<Self, redis::RedisError> {
        Ok(Self(Arc::new(Inner {
            client: redis::Client::open(url)?,
            connection: OnceCell::new(),
            retry_after: Mutex::new(None),
        })))
    }

    /// A multiplexed connection, or `None` while Redis is unavailable.
    async fn connection(&self) -> Option<ConnectionManager> {
        if let Some(connection) = self.0.connection.get() {
            return Some(connection.clone());
        }
        {
            let retry_after = self
                .0
                .retry_after
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if retry_after.is_some_and(|until| Instant::now() < until) {
                return None;
            }
        }
        match tokio::time::timeout(REDIS_TIMEOUT, self.0.client.get_connection_manager()).await {
            Ok(Ok(connection)) => {
                let _ = self.0.connection.set(connection.clone());
                Some(connection)
            }
            Ok(Err(error)) => {
                self.back_off();
                tracing::warn!(%error, "redis unavailable, treating as cache miss");
                None
            }
            Err(_) => {
                self.back_off();
                tracing::warn!("redis connection timed out, treating as cache miss");
                None
            }
        }
    }

    fn back_off(&self) {
        let mut retry_after = self
            .0
            .retry_after
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *retry_after = Some(Instant::now() + RECONNECT_BACKOFF);
    }

    /// Runs one Redis operation with the call timeout. `None` on any failure.
    pub(crate) async fn run<T, F, Fut>(&self, operation: &'static str, call: F) -> Option<T>
    where
        F: FnOnce(ConnectionManager) -> Fut,
        Fut: std::future::Future<Output = redis::RedisResult<T>>,
    {
        let connection = self.connection().await?;
        match tokio::time::timeout(REDIS_TIMEOUT, call(connection)).await {
            Ok(Ok(value)) => Some(value),
            Ok(Err(error)) => {
                tracing::warn!(operation, %error, "redis command failed");
                None
            }
            Err(_) => {
                tracing::warn!(operation, "redis command timed out");
                None
            }
        }
    }

    /// `PING`. `true` when Redis answers.
    pub async fn ping(&self) -> bool {
        self.run("ping", |mut connection| async move {
            redis::cmd("PING")
                .query_async::<String>(&mut connection)
                .await
        })
        .await
        .is_some()
    }

    /// Reads a key.
    pub async fn get_bytes(&self, key: &str) -> Option<Vec<u8>> {
        let key = key.to_owned();
        self.run("get", |mut connection| async move {
            redis::cmd("GET")
                .arg(&key)
                .query_async::<Option<Vec<u8>>>(&mut connection)
                .await
        })
        .await
        .flatten()
    }

    /// Writes a key with a time to live. `false` on failure.
    pub async fn set_with_ttl(&self, key: &str, value: &[u8], ttl: Duration) -> bool {
        let key = key.to_owned();
        let value = value.to_vec();
        let millis = u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX).max(1);
        self.run("set", |mut connection| async move {
            redis::cmd("SET")
                .arg(&key)
                .arg(value)
                .arg("PX")
                .arg(millis)
                .query_async::<()>(&mut connection)
                .await
        })
        .await
        .is_some()
    }

    /// Deletes a key. `false` on failure.
    pub async fn delete_key(&self, key: &str) -> bool {
        let key = key.to_owned();
        self.run("del", |mut connection| async move {
            redis::cmd("DEL")
                .arg(&key)
                .query_async::<i64>(&mut connection)
                .await
        })
        .await
        .is_some()
    }

    /// Publishes a payload on a channel. `false` on failure (the caller falls
    /// back to local delivery).
    pub async fn publish(&self, channel: &str, payload: &[u8]) -> bool {
        let channel = channel.to_owned();
        let payload = payload.to_vec();
        self.run("publish", |mut connection| async move {
            redis::cmd("PUBLISH")
                .arg(&channel)
                .arg(payload)
                .query_async::<i64>(&mut connection)
                .await
        })
        .await
        .is_some()
    }

    /// Runs a Lua script with keys and arguments. `None` on failure.
    pub(crate) async fn script<T: FromRedisValue>(
        &self,
        script: &redis::Script,
        keys: &[String],
        args: &[String],
    ) -> Option<T> {
        let script = script.clone();
        let keys = keys.to_vec();
        let args = args.to_vec();
        self.run("script", |mut connection| async move {
            let mut invocation = script.prepare_invoke();
            for key in &keys {
                invocation.key(key);
            }
            for arg in &args {
                invocation.arg(arg);
            }
            invocation.invoke_async::<T>(&mut connection).await
        })
        .await
    }

    /// Opens a dedicated subscription to `channel`. `None` on failure.
    pub async fn subscribe(&self, channel: &str) -> Option<PubSubStream> {
        let attempt = async {
            let mut pubsub = self.0.client.get_async_pubsub().await?;
            pubsub.subscribe(channel).await?;
            Ok::<_, redis::RedisError>(pubsub.into_on_message())
        };
        match tokio::time::timeout(REDIS_TIMEOUT, attempt).await {
            Ok(Ok(stream)) => Some(stream),
            Ok(Err(error)) => {
                tracing::warn!(%error, "redis subscription failed");
                None
            }
            Err(_) => {
                tracing::warn!("redis subscription timed out");
                None
            }
        }
    }
}

#[async_trait]
impl CacheStore for Redis {
    async fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.get_bytes(key).await
    }

    async fn set(&self, key: &str, value: &[u8], ttl: Duration) {
        self.set_with_ttl(key, value, ttl).await;
    }

    async fn delete(&self, key: &str) {
        self.delete_key(key).await;
    }
}

/// The cache used when Redis is not configured: every read is a miss.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoCache;

#[async_trait]
impl CacheStore for NoCache {
    async fn get(&self, _key: &str) -> Option<Vec<u8>> {
        None
    }

    async fn set(&self, _key: &str, _value: &[u8], _ttl: Duration) {}

    async fn delete(&self, _key: &str) {}
}

/// Marks `key` for `ttl` and tells the caller whether it may act now.
///
/// Returns `true` when no marker existed (the caller acts and the marker
/// suppresses further actions for `ttl`), `false` while a marker exists. With
/// Redis unavailable the marker cannot be read, so the caller acts: throttles
/// fail open, and the database-side condition still bounds the work.
pub async fn acquire_throttle(cache: &dyn CacheStore, key: &str, ttl: Duration) -> bool {
    if cache.get(key).await.is_some() {
        return false;
    }
    cache.set(key, b"1", ttl).await;
    true
}

/// Adds the sealed methods of [`CacheStore`] to any cache (rule CA4):
/// secret-derived values are encrypted with the tenant secrets key
/// (XChaCha20-Poly1305, associated data = tenant id + cache key) before they
/// reach the inner store, laid out as `nonce || ciphertext`. Without a key the
/// sealed methods store and return nothing: such values are then never cached.
pub struct SealedCache {
    inner: Arc<dyn CacheStore>,
    key: Option<crate::secrets::SecretsKey>,
}

impl SealedCache {
    /// Wraps `inner`; `key` is the `SECRETS_KEY`, if configured.
    #[must_use]
    pub fn new(inner: Arc<dyn CacheStore>, key: Option<crate::secrets::SecretsKey>) -> Self {
        Self { inner, key }
    }
}

impl std::fmt::Debug for SealedCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SealedCache")
    }
}

#[async_trait]
impl CacheStore for SealedCache {
    async fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.inner.get(key).await
    }

    async fn set(&self, key: &str, value: &[u8], ttl: Duration) {
        self.inner.set(key, value, ttl).await;
    }

    async fn delete(&self, key: &str) {
        self.inner.delete(key).await;
    }

    async fn set_sealed(
        &self,
        tenant: flur_module_api::TenantId,
        key: &str,
        value: &str,
        ttl: Duration,
    ) {
        let Some(secrets_key) = &self.key else {
            return;
        };
        let (nonce, ciphertext) = secrets_key.encrypt(tenant, key, value);
        let mut stored = nonce.to_vec();
        stored.extend_from_slice(&ciphertext);
        self.inner.set(key, &stored, ttl).await;
    }

    async fn get_sealed(&self, tenant: flur_module_api::TenantId, key: &str) -> Option<String> {
        let secrets_key = self.key.as_ref()?;
        let stored = self.inner.get(key).await?;
        let (nonce, ciphertext) = stored.split_at_checked(crate::secrets::NONCE_LEN)?;
        secrets_key.decrypt(tenant, key, nonce, ciphertext).ok()
    }
}

#[cfg(test)]
mod sealed_tests {
    use std::collections::HashMap;

    use super::*;
    use crate::secrets::SecretsKey;
    use flur_module_api::TenantId;

    /// Keeps whatever it is given; lets the tests look at the stored bytes.
    #[derive(Default)]
    struct Memory(Mutex<HashMap<String, Vec<u8>>>);

    #[async_trait]
    impl CacheStore for Memory {
        async fn get(&self, key: &str) -> Option<Vec<u8>> {
            self.0.lock().unwrap().get(key).cloned()
        }
        async fn set(&self, key: &str, value: &[u8], _ttl: Duration) {
            self.0
                .lock()
                .unwrap()
                .insert(key.to_owned(), value.to_vec());
        }
        async fn delete(&self, key: &str) {
            self.0.lock().unwrap().remove(key);
        }
    }

    fn key() -> SecretsKey {
        SecretsKey::from_base64("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=").unwrap()
    }

    const TTL: Duration = Duration::from_secs(60);

    #[tokio::test]
    async fn sealed_values_round_trip_and_are_not_stored_in_plain() {
        let inner = Arc::new(Memory::default());
        let cache = SealedCache::new(inner.clone(), Some(key()));
        let tenant = TenantId::new();
        cache
            .set_sealed(tenant, "flur:x:1", "secret-token", TTL)
            .await;
        let stored = inner.get("flur:x:1").await.unwrap();
        assert!(!String::from_utf8_lossy(&stored).contains("secret-token"));
        assert_eq!(
            cache.get_sealed(tenant, "flur:x:1").await.as_deref(),
            Some("secret-token")
        );
    }

    #[tokio::test]
    async fn sealed_values_are_bound_to_tenant_and_key_and_tamper_proof() {
        let inner = Arc::new(Memory::default());
        let cache = SealedCache::new(inner.clone(), Some(key()));
        let tenant = TenantId::new();
        cache
            .set_sealed(tenant, "flur:x:1", "secret-token", TTL)
            .await;
        assert_eq!(cache.get_sealed(TenantId::new(), "flur:x:1").await, None);
        let stored = inner.get("flur:x:1").await.unwrap();
        inner.set("flur:x:2", &stored, TTL).await;
        assert_eq!(cache.get_sealed(tenant, "flur:x:2").await, None);
        let mut broken = stored;
        *broken.last_mut().unwrap() ^= 1;
        inner.set("flur:x:1", &broken, TTL).await;
        assert_eq!(cache.get_sealed(tenant, "flur:x:1").await, None);
        inner.set("flur:x:1", b"short", TTL).await;
        assert_eq!(cache.get_sealed(tenant, "flur:x:1").await, None);
    }

    #[tokio::test]
    async fn without_a_key_nothing_sealed_is_cached() {
        let inner = Arc::new(Memory::default());
        let cache = SealedCache::new(inner.clone(), None);
        let tenant = TenantId::new();
        cache
            .set_sealed(tenant, "flur:x:1", "secret-token", TTL)
            .await;
        assert!(inner.get("flur:x:1").await.is_none());
        assert_eq!(cache.get_sealed(tenant, "flur:x:1").await, None);
    }
}
