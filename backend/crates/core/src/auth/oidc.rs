// SPDX-License-Identifier: MIT

//! OIDC access token verification (concept doc `identity-and-onboarding`,
//! "Token verification").
//!
//! * Signature: asymmetric only (RS256, ES256) via the JWKS the IdP publishes;
//!   the JWKS URL is discovered from `<issuer>/.well-known/openid-configuration`.
//! * The key set is cached; an **unknown `kid` triggers a refresh** (rate-limited,
//!   so a flood of random `kid`s cannot turn into a flood of IdP requests).
//! * Claims: `iss` equals the configured issuer, `aud` contains the configured
//!   audience, `exp` and `nbf` are checked with 60 s leeway, `sub` is required.
//! * The global-admin flag comes from the configured groups claim.
//!
//! Every failure is reported as the same `401 unauthenticated`; the reason is
//! only logged (at `debug`, never the token).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use flur_module_api::{ApiError, Clock};
use jsonwebtoken::jwk::Jwk;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::{Mutex, RwLock};

/// Leeway for `exp` / `nbf` (identity-and-onboarding).
const LEEWAY_SECONDS: u64 = 60;
/// Minimum time between two JWKS fetches.
const MIN_REFRESH_INTERVAL: chrono::Duration = chrono::Duration::seconds(10);
/// Keys are re-fetched at the latest after this time.
const MAX_KEY_AGE: chrono::Duration = chrono::Duration::hours(6);
/// Timeout for discovery and JWKS requests.
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);

/// OIDC settings of the backend (`OIDC_*` environment variables).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OidcSettings {
    /// Issuer URL (`OIDC_ISSUER`). Without it every token is rejected.
    pub issuer: Option<String>,
    /// Required audience (`OIDC_AUDIENCE`). Without it every token is rejected.
    pub audience: Option<String>,
    /// Claim containing the user's groups (`OIDC_GROUPS_CLAIM`).
    pub groups_claim: String,
    /// Group whose members are global admins (`OIDC_ADMIN_GROUP`).
    pub admin_group: String,
}

/// The identity asserted by a verified token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedClaims {
    /// Stable subject identifier (`sub`).
    pub sub: String,
    /// E-mail address, if the token carries one.
    pub email: Option<String>,
    /// `true` if the IdP says the address is not verified (`email_verified` is false).
    pub email_unverified: bool,
    /// Display name (`name`, falling back to `preferred_username`).
    pub display_name: Option<String>,
    /// `true` if the groups claim contains the admin group.
    pub global_admin: bool,
}

#[derive(Deserialize)]
struct RawClaims {
    sub: String,
    email: Option<String>,
    email_verified: Option<Value>,
    name: Option<String>,
    preferred_username: Option<String>,
    #[serde(flatten)]
    rest: HashMap<String, Value>,
}

#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    jwks_uri: String,
}

#[derive(Default)]
struct KeyCache {
    keys: HashMap<String, Arc<DecodingKey>>,
    /// Keys without `kid`; usable only when they are the single key of the set.
    unnamed: Vec<Arc<DecodingKey>>,
    fetched_at: Option<DateTime<Utc>>,
    jwks_uri: Option<String>,
}

impl KeyCache {
    fn find(&self, kid: Option<&str>) -> Option<Arc<DecodingKey>> {
        match kid {
            Some(kid) => self.keys.get(kid).cloned(),
            None if self.keys.is_empty() && self.unnamed.len() == 1 => {
                self.unnamed.first().cloned()
            }
            None => None,
        }
    }
}

/// Verifies access tokens against the IdP's published keys.
pub struct OidcVerifier {
    settings: OidcSettings,
    http: reqwest::Client,
    clock: Arc<dyn Clock>,
    cache: RwLock<KeyCache>,
    refresh_lock: Mutex<()>,
}

impl OidcVerifier {
    /// Creates a verifier. Nothing is fetched until the first token arrives.
    ///
    /// # Panics
    /// If the HTTP client cannot be built (TLS backend initialisation).
    #[must_use]
    pub fn new(settings: OidcSettings, clock: Arc<dyn Clock>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .expect("HTTP client for OIDC discovery");
        Self {
            settings,
            http,
            clock,
            cache: RwLock::new(KeyCache::default()),
            refresh_lock: Mutex::new(()),
        }
    }

    /// Whether issuer and audience are configured.
    #[must_use]
    pub fn is_configured(&self) -> bool {
        self.settings.issuer.is_some() && self.settings.audience.is_some()
    }

    /// Verifies `token` (a compact JWS) and returns the asserted identity.
    ///
    /// # Errors
    /// `401 unauthenticated` for every kind of failure.
    pub async fn verify(&self, token: &str) -> Result<VerifiedClaims, ApiError> {
        let (Some(issuer), Some(audience)) = (&self.settings.issuer, &self.settings.audience)
        else {
            tracing::error!("OIDC_ISSUER / OIDC_AUDIENCE are not configured; rejecting token");
            return Err(ApiError::unauthenticated());
        };
        let reject = |why: &str| {
            tracing::debug!(reason = why, "token rejected");
            ApiError::unauthenticated()
        };

        let header = decode_header(token).map_err(|_| reject("malformed header"))?;
        if !matches!(header.alg, Algorithm::RS256 | Algorithm::ES256) {
            return Err(reject("algorithm not allowed"));
        }
        let key = self
            .key_for(header.kid.as_deref())
            .await
            .ok_or_else(|| reject("unknown key"))?;

        let mut validation = Validation::new(header.alg);
        validation.leeway = LEEWAY_SECONDS;
        validation.validate_nbf = true;
        validation.set_issuer(&[issuer]);
        validation.set_audience(&[audience]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        let data = decode::<RawClaims>(token, &key, &validation).map_err(|e| {
            tracing::debug!(error = %e, "token rejected");
            ApiError::unauthenticated()
        })?;
        let claims = data.claims;
        if claims.sub.is_empty() {
            return Err(reject("empty sub"));
        }
        let global_admin = claim_contains(
            claims.rest.get(&self.settings.groups_claim),
            &self.settings.admin_group,
        );
        Ok(VerifiedClaims {
            sub: claims.sub,
            email: claims.email.filter(|e| !e.is_empty()),
            email_unverified: says_unverified(claims.email_verified.as_ref()),
            display_name: claims
                .name
                .filter(|n| !n.is_empty())
                .or(claims.preferred_username.filter(|n| !n.is_empty())),
            global_admin,
        })
    }

    async fn key_for(&self, kid: Option<&str>) -> Option<Arc<DecodingKey>> {
        let now = self.clock.now();
        {
            let cache = self.cache.read().await;
            let fresh = cache.fetched_at.is_some_and(|at| now - at < MAX_KEY_AGE);
            if fresh && let Some(key) = cache.find(kid) {
                return Some(key);
            }
        }
        self.refresh().await;
        self.cache.read().await.find(kid)
    }

    /// Fetches discovery (once) and the JWKS, unless fetched within [`MIN_REFRESH_INTERVAL`].
    async fn refresh(&self) {
        let _guard = self.refresh_lock.lock().await;
        let now = self.clock.now();
        let known_uri = {
            let cache = self.cache.read().await;
            if cache
                .fetched_at
                .is_some_and(|at| now - at < MIN_REFRESH_INTERVAL)
            {
                return;
            }
            cache.jwks_uri.clone()
        };
        match self.fetch_keys(known_uri).await {
            Ok((uri, keys, unnamed)) => {
                let mut cache = self.cache.write().await;
                *cache = KeyCache {
                    keys,
                    unnamed,
                    fetched_at: Some(now),
                    jwks_uri: Some(uri),
                };
            }
            Err(error) => {
                tracing::warn!(%error, "fetching the IdP signing keys failed");
                // Keep serving known keys; remember the attempt to throttle retries.
                self.cache.write().await.fetched_at = Some(now);
            }
        }
    }

    async fn fetch_keys(
        &self,
        known_uri: Option<String>,
    ) -> Result<
        (
            String,
            HashMap<String, Arc<DecodingKey>>,
            Vec<Arc<DecodingKey>>,
        ),
        String,
    > {
        let uri = match known_uri {
            Some(uri) => uri,
            None => self.discover().await?,
        };
        let body: Value = self
            .http
            .get(&uri)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| format!("JWKS request: {e}"))?
            .json()
            .await
            .map_err(|e| format!("JWKS body: {e}"))?;
        let mut keys = HashMap::new();
        let mut unnamed = Vec::new();
        for raw in body["keys"].as_array().map_or(&[][..], Vec::as_slice) {
            // A key we cannot parse (unknown algorithm, encryption key) is skipped, not fatal.
            let Ok(jwk) = serde_json::from_value::<Jwk>(raw.clone()) else {
                continue;
            };
            if raw["use"].as_str().is_some_and(|u| u != "sig") {
                continue;
            }
            let Ok(key) = DecodingKey::from_jwk(&jwk) else {
                continue;
            };
            match jwk.common.key_id {
                Some(kid) => {
                    keys.insert(kid, Arc::new(key));
                }
                None => unnamed.push(Arc::new(key)),
            }
        }
        Ok((uri, keys, unnamed))
    }

    async fn discover(&self) -> Result<String, String> {
        let issuer = self.settings.issuer.as_deref().unwrap_or_default();
        let url = format!(
            "{}/.well-known/openid-configuration",
            issuer.trim_end_matches('/')
        );
        let doc: Discovery = self
            .http
            .get(&url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| format!("discovery request: {e}"))?
            .json()
            .await
            .map_err(|e| format!("discovery body: {e}"))?;
        if doc.issuer.trim_end_matches('/') != issuer.trim_end_matches('/') {
            return Err("discovery document names a different issuer".to_owned());
        }
        Ok(doc.jwks_uri)
    }
}

/// `true` if `claim` (an array of strings, or a single string) contains `wanted`.
fn claim_contains(claim: Option<&Value>, wanted: &str) -> bool {
    match claim {
        Some(Value::Array(items)) => items.iter().any(|v| v.as_str() == Some(wanted)),
        Some(Value::String(single)) => single == wanted,
        _ => false,
    }
}

/// `true` if `email_verified` is explicitly false. An absent claim says nothing: the IdP then has
/// to guarantee the address (identity-and-onboarding, "Authentik reference setup").
fn says_unverified(claim: Option<&Value>) -> bool {
    match claim {
        Some(Value::Bool(verified)) => !verified,
        Some(Value::String(verified)) => verified.eq_ignore_ascii_case("false"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn group_claim_matching() {
        assert!(claim_contains(
            Some(&json!(["a", "flur-admins"])),
            "flur-admins"
        ));
        assert!(claim_contains(Some(&json!("flur-admins")), "flur-admins"));
        assert!(!claim_contains(Some(&json!(["a"])), "flur-admins"));
        assert!(!claim_contains(Some(&json!(7)), "flur-admins"));
        assert!(!claim_contains(None, "flur-admins"));
    }

    // ID14: only an explicit "false" marks the address as unverified.
    #[test]
    fn email_verified_claim() {
        assert!(says_unverified(Some(&json!(false))));
        assert!(says_unverified(Some(&json!("false"))));
        assert!(!says_unverified(Some(&json!(true))));
        assert!(!says_unverified(Some(&json!("true"))));
        assert!(!says_unverified(None));
    }
}
