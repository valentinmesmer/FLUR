// SPDX-License-Identifier: MIT

//! Server configuration from environment variables only (documented in `.env.example`).
//!
//! | Variable | Meaning | Default |
//! |---|---|---|
//! | `DATABASE_URL` | app role connection (no ownership, no `BYPASSRLS`) | required |
//! | `DATABASE_MIGRATION_URL` | migration owner role | `DATABASE_URL` |
//! | `DATABASE_POOL_SIZE` | max pool connections | `10` |
//! | `REDIS_URL` | cache, pub/sub (used from T09) | unset |
//! | `OIDC_ISSUER`, `OIDC_AUDIENCE`, `OIDC_GROUPS_CLAIM`, `OIDC_ADMIN_GROUP` | token verification (used from T04) | unset / `groups` / `flur-admins` |
//! | `AUTHENTIK_API_TOKEN` | creates IdP registration links for invitations | unset |
//! | `SECRETS_KEY` | 32 bytes, base64, AEAD for tenant secrets (used from T12) | unset |
//! | `PUBLIC_URL` | invitation links, CSRF origin | unset |
//! | `FLUR_ENABLED_MODULES` | comma-separated subset of compiled-in modules | all |
//! | `FLUR_LOG_FORMAT` | `json` or `pretty` | `pretty` |
//! | `FLUR_BIND` | listen address | `0.0.0.0:8080` |
//!
//! Secret-bearing values are redacted in `Debug` output.

use std::fmt;
use std::net::SocketAddr;

/// Log output format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogFormat {
    /// Structured JSON lines (production).
    Json,
    /// Human-readable (development).
    Pretty,
}

/// OIDC settings (consumed by the auth task).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OidcConfig {
    /// Issuer URL.
    pub issuer: Option<String>,
    /// Expected audience.
    pub audience: Option<String>,
    /// Claim containing group names.
    pub groups_claim: String,
    /// Group whose members are global admins.
    pub admin_group: String,
}

/// A string that never shows its content in `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Redacted(String);

impl Redacted {
    /// The plain value.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Redacted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// The validated server configuration.
#[derive(Clone, Debug)]
pub struct Config {
    /// App-role database URL (contains credentials; redacted).
    pub database_url: Redacted,
    /// Migration-role database URL (contains credentials; redacted).
    pub database_migration_url: Redacted,
    /// Maximum pool connections.
    pub database_pool_size: u32,
    /// Redis URL (redacted); used from T09.
    pub redis_url: Option<Redacted>,
    /// OIDC settings.
    pub oidc: OidcConfig,
    /// Token of the IdP's invitation API (redacted).
    pub authentik_api_token: Option<Redacted>,
    /// Base64 secrets key (redacted); used from T12.
    pub secrets_key: Option<Redacted>,
    /// Public base URL.
    pub public_url: Option<String>,
    /// Restriction of compiled-in modules; `None` = all.
    pub enabled_modules: Option<Vec<String>>,
    /// Log format.
    pub log_format: LogFormat,
    /// Listen address.
    pub bind: SocketAddr,
}

/// Configuration problems, all reported at once.
#[derive(Debug, thiserror::Error)]
#[error("invalid configuration: {}", .0.join("; "))]
pub struct ConfigError(pub Vec<String>);

impl Config {
    /// Reads the process environment.
    ///
    /// # Errors
    /// [`ConfigError`] listing every missing or malformed variable.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Reads configuration through `lookup` (testable without touching the environment).
    ///
    /// # Errors
    /// [`ConfigError`] listing every missing or malformed variable.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let mut problems = Vec::new();
        let get = |key: &str| lookup(key).filter(|v| !v.trim().is_empty());

        let database_url = get("DATABASE_URL");
        if database_url.is_none() {
            problems.push("DATABASE_URL is required".to_owned());
        }
        let database_migration_url = get("DATABASE_MIGRATION_URL").or_else(|| database_url.clone());

        let database_pool_size = match get("DATABASE_POOL_SIZE") {
            None => 10,
            Some(raw) => match raw.parse::<u32>() {
                Ok(n) if n >= 1 => n,
                _ => {
                    problems.push("DATABASE_POOL_SIZE must be a positive integer".to_owned());
                    10
                }
            },
        };

        let log_format = match get("FLUR_LOG_FORMAT").as_deref() {
            None | Some("pretty") => LogFormat::Pretty,
            Some("json") => LogFormat::Json,
            Some(_) => {
                problems.push("FLUR_LOG_FORMAT must be `json` or `pretty`".to_owned());
                LogFormat::Pretty
            }
        };

        let bind = match get("FLUR_BIND") {
            None => SocketAddr::from(([0, 0, 0, 0], 8080)),
            Some(raw) => raw.parse().unwrap_or_else(|_| {
                problems.push("FLUR_BIND must be a socket address like 0.0.0.0:8080".to_owned());
                SocketAddr::from(([0, 0, 0, 0], 8080))
            }),
        };

        let enabled_modules = get("FLUR_ENABLED_MODULES").map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        });

        if !problems.is_empty() {
            return Err(ConfigError(problems));
        }

        Ok(Self {
            database_url: Redacted(database_url.unwrap_or_default()),
            database_migration_url: Redacted(database_migration_url.unwrap_or_default()),
            database_pool_size,
            redis_url: get("REDIS_URL").map(Redacted),
            oidc: OidcConfig {
                issuer: get("OIDC_ISSUER"),
                audience: get("OIDC_AUDIENCE"),
                groups_claim: get("OIDC_GROUPS_CLAIM").unwrap_or_else(|| "groups".to_owned()),
                admin_group: get("OIDC_ADMIN_GROUP").unwrap_or_else(|| "flur-admins".to_owned()),
            },
            authentik_api_token: get("AUTHENTIK_API_TOKEN").map(Redacted),
            secrets_key: get("SECRETS_KEY").map(Redacted),
            public_url: get("PUBLIC_URL"),
            enabled_modules,
            log_format,
            bind,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn minimal_configuration_uses_defaults() {
        let config =
            Config::from_lookup(lookup(&[("DATABASE_URL", "postgres://app@db/flur")])).unwrap();
        assert_eq!(config.database_pool_size, 10);
        assert_eq!(
            config.database_migration_url.expose(),
            "postgres://app@db/flur"
        );
        assert_eq!(config.log_format, LogFormat::Pretty);
        assert_eq!(config.bind.port(), 8080);
        assert_eq!(config.oidc.groups_claim, "groups");
        assert_eq!(config.oidc.admin_group, "flur-admins");
        assert!(config.enabled_modules.is_none());
    }

    #[test]
    fn reads_all_documented_variables() {
        let config = Config::from_lookup(lookup(&[
            ("DATABASE_URL", "postgres://app@db/flur"),
            ("DATABASE_MIGRATION_URL", "postgres://owner@db/flur"),
            ("DATABASE_POOL_SIZE", "25"),
            ("REDIS_URL", "redis://cache:6379"),
            ("OIDC_ISSUER", "https://idp"),
            ("OIDC_AUDIENCE", "flur"),
            ("OIDC_GROUPS_CLAIM", "roles"),
            ("OIDC_ADMIN_GROUP", "ops"),
            ("SECRETS_KEY", "c2VjcmV0"),
            ("PUBLIC_URL", "https://flur.example"),
            ("FLUR_ENABLED_MODULES", "shopping, mvg ,"),
            ("FLUR_LOG_FORMAT", "json"),
            ("FLUR_BIND", "127.0.0.1:9000"),
        ]))
        .unwrap();
        assert_eq!(
            config.database_migration_url.expose(),
            "postgres://owner@db/flur"
        );
        assert_eq!(config.database_pool_size, 25);
        assert_eq!(config.oidc.admin_group, "ops");
        assert_eq!(config.log_format, LogFormat::Json);
        assert_eq!(
            config.enabled_modules,
            Some(vec!["shopping".to_owned(), "mvg".to_owned()])
        );
        assert_eq!(config.bind.to_string(), "127.0.0.1:9000");
    }

    #[test]
    fn reports_every_problem_at_once() {
        let error = Config::from_lookup(lookup(&[
            ("DATABASE_POOL_SIZE", "0"),
            ("FLUR_LOG_FORMAT", "xml"),
            ("FLUR_BIND", "nope"),
        ]))
        .unwrap_err();
        assert_eq!(error.0.len(), 4, "{error}");
    }

    #[test]
    fn debug_output_redacts_secrets() {
        let config = Config::from_lookup(lookup(&[
            ("DATABASE_URL", "postgres://app:hunter2@db/flur"),
            ("SECRETS_KEY", "topsecretkey"),
            ("AUTHENTIK_API_TOKEN", "idptoken"),
            ("REDIS_URL", "redis://:hunter3@cache"),
        ]))
        .unwrap();
        let debug = format!("{config:?}");
        for leaked in ["hunter2", "topsecretkey", "hunter3", "idptoken"] {
            assert!(!debug.contains(leaked), "{leaked} leaked: {debug}");
        }
    }
}
