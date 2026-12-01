// SPDX-License-Identifier: MIT

//! Module type `transit`: departures outside Munich via Transitous (concept doc `module-transit`).
//!
//! The config ([`Config`], semantic validation), the pure departure logic
//! ([`domain`]: filters, delays), the API client
//! ([`TransitClient`]), the routes and the Redis cache with stale-on-error
//! ([`routes`], rule TR5) are wired into [`TransitModule`].
//!
//! Security: request URLs are built in code from a validated [`StopId`]
//! only (rule TR1); there is no way to pass a URL to the client.

pub mod config;
pub mod domain;
pub mod integration;
pub mod routes;

use flur_module_api::{HelperRoutes, Module, ModuleRoutes, ValidationCtx, ValidationErrors};
use sqlx::migrate::Migrator;

pub use config::{CONFIG_VERSION, Config, Station, TransportType};
pub use domain::{Departure, DepartureView, select_departures};
pub use integration::{
    InvalidStationQuery, InvalidStopId, Station as StationHit, StationQuery, StopId,
    TRANSITOUS_BASE_URL, TransitClient, TransitError,
};
pub use routes::openapi;

/// The `transit` module type. It has no tables, hence no migrations.
#[derive(Debug, Clone, Copy)]
pub struct TransitModule;

impl Module for TransitModule {
    const TYPE: &'static str = "transit";
    const CONFIG_VERSION: u32 = CONFIG_VERSION;
    type Config = Config;

    /// Semantic rules of [`Config::validate`]; the stop id is checked again by the routes (TR1).
    async fn validate(cfg: &Config, _ctx: &ValidationCtx) -> Result<(), ValidationErrors> {
        cfg.validate()
    }

    /// v1 -> v2: polling floor of 60 s for `refresh_seconds` ([`config::migrate`]).
    fn migrate_config(from: u32, cfg: serde_json::Value) -> anyhow::Result<serde_json::Value> {
        Ok(config::migrate(from, cfg))
    }

    fn routes() -> ModuleRoutes<Self> {
        routes::instance_routes(TransitClient::new())
    }

    fn config_helpers() -> Option<HelperRoutes> {
        Some(routes::helper_routes(TransitClient::new()))
    }

    fn migrations() -> Migrator {
        Migrator::DEFAULT
    }
}
