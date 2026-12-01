// SPDX-License-Identifier: MIT

//! Shared application state (append point).
//!
//! Each service provided by a task is added as one field in [`AppState`] and
//! one line in [`AppState::new`]. Handlers extract what they need via `FromRef`
//! implementations next to the service. No state here may affect correctness
//! when the process restarts or is replicated: shared state lives in
//! PostgreSQL or Redis.

use std::sync::Arc;

use axum::extract::FromRef;
use sqlx::PgPool;

use flur_core::auth::{Authenticator, OidcSettings};
use flur_core::cache::ratelimit::RateLimiter;
use flur_core::cache::{NoCache, Redis, SealedCache};
use flur_core::events::EventHub;
use flur_core::instances::{CoreServices, Instances};
use flur_core::residents::read::CoreResidents;
use flur_core::secrets::{Secrets, SecretsKey};
use flur_core::tenancy::Tenancy;
use flur_core::tenants::ResidentsProvider;
use flur_core::tenants::idp::Idp;
use flur_module_api::{CacheStore, Clock, ModuleRegistry, SystemClock};

use crate::config::Config;
use crate::migrate::Migrators;

/// State shared by all handlers; cheap to clone.
#[derive(Clone)]
pub struct AppState {
    /// Validated configuration.
    pub config: Arc<Config>,
    /// Application-role database pool.
    pub db: PgPool,
    /// Compiled-in and enabled module types.
    pub registry: ModuleRegistry,
    /// Core and module migrators (for the `/ready` check).
    pub migrators: Arc<Migrators>,
    /// Authentication (OIDC token verification, device tokens). Added by T04.
    pub auth: Authenticator,
    /// Tenant resolution and tenant-scoped transactions. Added by T04.
    pub tenancy: Tenancy,
    /// Redis handle; `None` when `REDIS_URL` is not set. Added by T09.
    pub redis: Option<Redis>,
    /// The shared cache: Redis, or a no-op cache without Redis. Added by T09.
    pub cache: Arc<dyn CacheStore>,
    /// Sliding-window rate limiter (Redis; admits everything without Redis). Added by T09, used by T10.
    pub rate_limiter: RateLimiter,
    /// Realtime hub of this instance (publish, subscriber, SSE fan-out). Added by T09.
    pub events: EventHub,
    /// Tenant secret store (XChaCha20-Poly1305, `SECRETS_KEY`). Added by T12.
    pub secrets: Secrets,
    /// Module instances: mounting, config pipeline, hooks, module jobs. Added by T12.
    pub instances: Instances,
    /// Residents of a flat for resident links of members and invitations. Added by T10, wired to T11.
    pub residents: Arc<dyn ResidentsProvider>,
    /// Registration links of the IdP; unconfigured without `AUTHENTIK_API_TOKEN`.
    pub idp: Idp,
    // <- append one field per provided service
}

impl AppState {
    /// Builds the state.
    #[must_use]
    pub fn new(
        config: Arc<Config>,
        db: PgPool,
        registry: ModuleRegistry,
        migrators: Migrators,
    ) -> Self {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let auth = Authenticator::new(
            db.clone(),
            OidcSettings {
                issuer: config.oidc.issuer.clone(),
                audience: config.oidc.audience.clone(),
                groups_claim: config.oidc.groups_claim.clone(),
                admin_group: config.oidc.admin_group.clone(),
            },
            Arc::clone(&clock),
        );
        let redis = config.redis_url.as_ref().and_then(|url| {
            match Redis::new(url.expose()) {
                Ok(redis) => Some(redis),
                Err(error) => {
                    tracing::error!(%error, "REDIS_URL is not a valid Redis URL; running without Redis");
                    None
                }
            }
        });
        let secrets_key = config
            .secrets_key
            .as_ref()
            .and_then(|key| SecretsKey::from_base64(key.expose()).ok());
        let inner: Arc<dyn CacheStore> = match &redis {
            Some(redis) => Arc::new(redis.clone()),
            None => Arc::new(NoCache),
        };
        let cache: Arc<dyn CacheStore> = Arc::new(SealedCache::new(inner, secrets_key.clone()));
        let auth = auth.with_cache(Arc::clone(&cache));
        let rate_limiter = RateLimiter::new(redis.clone(), Arc::clone(&clock));
        let tenancy = Tenancy::new(db.clone(), Arc::clone(&clock));
        let events = EventHub::new(db.clone(), redis.clone());
        let secrets = Secrets::new(secrets_key);
        let instances = Instances::new(
            db.clone(),
            registry.clone(),
            Arc::clone(&clock),
            secrets.clone(),
            Arc::new(CoreServices::new(Arc::clone(&cache))),
            events.clone(),
        );
        let idp = Idp::new(
            config.oidc.issuer.as_deref(),
            config.authentik_api_token.as_ref().map(|t| t.expose()),
        );
        Self {
            idp,
            config,
            db,
            registry,
            migrators: Arc::new(migrators),
            auth,
            tenancy,
            redis,
            cache,
            rate_limiter,
            events,
            secrets,
            instances,
            residents: Arc::new(CoreResidents),
            // <- append one constructor line per provided service
        }
    }
}

impl FromRef<AppState> for Idp {
    fn from_ref(state: &AppState) -> Idp {
        state.idp.clone()
    }
}

impl FromRef<AppState> for PgPool {
    fn from_ref(state: &AppState) -> PgPool {
        state.db.clone()
    }
}

impl FromRef<AppState> for ModuleRegistry {
    fn from_ref(state: &AppState) -> ModuleRegistry {
        state.registry.clone()
    }
}

impl FromRef<AppState> for Authenticator {
    fn from_ref(state: &AppState) -> Authenticator {
        state.auth.clone()
    }
}

impl FromRef<AppState> for Tenancy {
    fn from_ref(state: &AppState) -> Tenancy {
        state.tenancy.clone()
    }
}

impl FromRef<AppState> for RateLimiter {
    fn from_ref(state: &AppState) -> RateLimiter {
        state.rate_limiter.clone()
    }
}

impl FromRef<AppState> for EventHub {
    fn from_ref(state: &AppState) -> EventHub {
        state.events.clone()
    }
}

impl FromRef<AppState> for Secrets {
    fn from_ref(state: &AppState) -> Secrets {
        state.secrets.clone()
    }
}

impl FromRef<AppState> for Instances {
    fn from_ref(state: &AppState) -> Instances {
        state.instances.clone()
    }
}

impl FromRef<AppState> for Arc<dyn ResidentsProvider> {
    fn from_ref(state: &AppState) -> Arc<dyn ResidentsProvider> {
        Arc::clone(&state.residents)
    }
}
