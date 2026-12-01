// SPDX-License-Identifier: MIT

//! Authentication: who is calling (concept docs `identity-and-onboarding`, `kiosk`).
//!
//! ```text
//! Authorization: Bearer <access token>   ──► OidcVerifier ──► app_user (JIT) ──► Identity::User
//! Authorization: Device <device token>   ──► kiosk_device (SHA-256) ─────────────► Identity::Device
//! ```
//!
//! [`Authenticator`] turns the header into an [`Identity`]; it answers `401`
//! for everything that is not a valid, enabled identity (rule P7). *Which
//! tenant* and *whether the action is allowed* are decided later by
//! [`crate::tenancy`] and [`crate::authz`].

pub mod ctx;
pub mod device;
pub mod me;
pub mod oidc;
pub mod token;
pub mod users;

use std::sync::Arc;

use axum::extract::{FromRef, FromRequestParts};
use axum::http::HeaderMap;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use flur_module_api::{ApiError, CacheStore, Clock, UserId};
use sqlx::PgPool;

use crate::cache::NoCache;

pub use ctx::UserCtx;
pub use device::DeviceIdentity;
pub use oidc::{OidcSettings, OidcVerifier, VerifiedClaims};

/// An authenticated human.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthUser {
    /// The `app_user` row.
    pub user_id: UserId,
    /// Member of the IdP group for global admins.
    pub global_admin: bool,
    /// E-mail address.
    pub email: Option<String>,
    /// The current token says the address is not verified.
    pub email_unverified: bool,
    /// Display name.
    pub display_name: Option<String>,
    /// Preferred UI language.
    pub locale: Option<String>,
}

/// The authenticated caller, before any tenant is involved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Identity {
    /// A user with a valid access token.
    User(AuthUser),
    /// A paired kiosk device.
    Device(DeviceIdentity),
}

struct Inner {
    pool: PgPool,
    verifier: Arc<OidcVerifier>,
    clock: Arc<dyn Clock>,
    cache: Arc<dyn CacheStore>,
}

/// Authenticates requests. Cheap to clone; lives in the application state.
#[derive(Clone)]
pub struct Authenticator(Arc<Inner>);

impl Authenticator {
    /// Creates the authenticator.
    #[must_use]
    pub fn new(pool: PgPool, settings: OidcSettings, clock: Arc<dyn Clock>) -> Self {
        let verifier = OidcVerifier::new(settings, Arc::clone(&clock));
        if !verifier.is_configured() {
            tracing::warn!(
                "OIDC_ISSUER and OIDC_AUDIENCE are not both set: every request will be rejected with 401"
            );
        }
        Self(Arc::new(Inner {
            pool,
            verifier: Arc::new(verifier),
            clock,
            cache: Arc::new(NoCache),
        }))
    }

    /// Uses `cache` (Redis in production) for the kiosk `last_seen_at` throttle
    /// (key `flur:throttle:kiosk_seen:{device_id}`). Without it the database
    /// time check alone applies.
    #[must_use]
    pub fn with_cache(self, cache: Arc<dyn CacheStore>) -> Self {
        Self(Arc::new(Inner {
            pool: self.0.pool.clone(),
            verifier: Arc::clone(&self.0.verifier),
            clock: Arc::clone(&self.0.clock),
            cache,
        }))
    }

    /// Authenticates the request headers.
    ///
    /// # Errors
    /// `401 unauthenticated` for a missing, malformed or invalid credential, a
    /// disabled user, a revoked device or an archived tenant.
    pub async fn authenticate(&self, headers: &HeaderMap) -> Result<Identity, ApiError> {
        let value = headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(ApiError::unauthenticated)?;
        let (scheme, credential) = value
            .split_once(' ')
            .map(|(s, c)| (s, c.trim()))
            .ok_or_else(ApiError::unauthenticated)?;
        if credential.is_empty() {
            return Err(ApiError::unauthenticated());
        }
        let now = self.0.clock.now();

        if scheme.eq_ignore_ascii_case("bearer") {
            let claims = self.0.verifier.verify(credential).await?;
            let user = users::provision(&self.0.pool, &claims, now).await?;
            if user.disabled_at.is_some() {
                return Err(ApiError::unauthenticated());
            }
            Ok(Identity::User(AuthUser {
                user_id: user.id,
                global_admin: claims.global_admin,
                email: user.email,
                email_unverified: claims.email_unverified,
                display_name: user.display_name,
                locale: user.locale,
            }))
        } else if scheme.eq_ignore_ascii_case("device") {
            device::authenticate(&self.0.pool, self.0.cache.as_ref(), credential, now)
                .await
                .map(Identity::Device)
        } else {
            Err(ApiError::unauthenticated())
        }
    }
}

impl<S> FromRequestParts<S> for Identity
where
    S: Send + Sync,
    Authenticator: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Authenticator::from_ref(state)
            .authenticate(&parts.headers)
            .await
    }
}
