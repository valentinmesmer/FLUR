// SPDX-License-Identifier: MIT

//! Module type `mvg`: departures of Munich public transport (concept doc `module-mvg`).
//!
//! The config ([`Config`], semantic validation), the pure departure logic
//! ([`domain`]: filters, delays), the API client
//! ([`MvgClient`]), the routes and the Redis cache with stale-on-error
//! ([`routes`], rule MV5) are wired into [`MvgModule`].
//!
//! Security: request URLs are built in code from a validated [`GlobalId`]
//! only (rule MV1); there is no way to pass a URL to the client.

pub mod config;
pub mod domain;
pub mod integration;
pub mod routes;

use flur_module_api::{HelperRoutes, Module, ModuleRoutes, ValidationCtx, ValidationErrors};
use sqlx::migrate::Migrator;

pub use config::{CONFIG_VERSION, Config, Station, TransportType};
pub use domain::{Departure, DepartureView, select_departures};
pub use integration::{
    GlobalId, InvalidGlobalId, InvalidStationQuery, MVG_BASE_URL, MvgClient, MvgError,
    Station as StationHit, StationQuery,
};
pub use routes::openapi;

/// The `mvg` module type. It has no tables, hence no migrations.
#[derive(Debug, Clone, Copy)]
pub struct MvgModule;

impl Module for MvgModule {
    const TYPE: &'static str = "mvg";
    const CONFIG_VERSION: u32 = CONFIG_VERSION;
    type Config = Config;

    /// Semantic rules of [`Config::validate`]; the stop id is checked again by the routes (MV1).
    async fn validate(cfg: &Config, _ctx: &ValidationCtx) -> Result<(), ValidationErrors> {
        cfg.validate()
    }

    /// v1 -> v2: polling floor of 60 s for `refresh_seconds` ([`config::migrate`]).
    fn migrate_config(from: u32, cfg: serde_json::Value) -> anyhow::Result<serde_json::Value> {
        Ok(config::migrate(from, cfg))
    }

    fn routes() -> ModuleRoutes<Self> {
        routes::instance_routes(MvgClient::new())
    }

    fn config_helpers() -> Option<HelperRoutes> {
        Some(routes::helper_routes(MvgClient::new()))
    }

    fn migrations() -> Migrator {
        Migrator::DEFAULT
    }
}
