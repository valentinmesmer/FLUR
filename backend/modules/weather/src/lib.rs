// SPDX-License-Identifier: MIT

//! Module type `weather`: current weather, forecast and official warnings from the open data of
//! the Deutscher Wetterdienst via Bright Sky (concept doc `module-weather`).
//!
//! The config ([`Config`], semantic validation), the pure view logic ([`domain`]: hours, days,
//! warnings), the API client ([`WeatherClient`]) and the routes with the Redis cache and
//! stale-on-error ([`routes`], rule WE3) are wired into [`WeatherModule`].
//!
//! The config form finds a place by name through a config helper ([`routes::helper_routes`],
//! rule WE7), so nobody has to type coordinates.
//!
//! Security and privacy: request URLs are built in code from rounded, validated
//! [`Coordinates`] and a checked [`PlaceQuery`] only (rules WE1, WE7); the exact position of a
//! flat is never sent.

pub mod config;
pub mod domain;
pub mod integration;
pub mod routes;

use flur_module_api::{HelperRoutes, Module, ModuleRoutes, ValidationCtx, ValidationErrors};
use sqlx::migrate::Migrator;

pub use config::{CONFIG_VERSION, Config, Location};
pub use domain::{
    Alert, Condition, Current, Day, Hour, Severity, Snapshot, WeatherView, build_view,
};
pub use integration::{
    BRIGHT_SKY_BASE_URL, Coordinates, Fetched, GEOCODING_BASE_URL, InvalidCoordinates,
    InvalidPlaceQuery, Place, PlaceQuery, WeatherClient, WeatherError,
};
pub use routes::openapi;

/// The `weather` module type. It has no tables, hence no migrations.
#[derive(Debug, Clone, Copy)]
pub struct WeatherModule;

impl Module for WeatherModule {
    const TYPE: &'static str = "weather";
    const CONFIG_VERSION: u32 = CONFIG_VERSION;
    type Config = Config;

    /// Semantic rules of [`Config::validate`].
    async fn validate(cfg: &Config, _ctx: &ValidationCtx) -> Result<(), ValidationErrors> {
        cfg.validate()
    }

    fn routes() -> ModuleRoutes<Self> {
        routes::instance_routes(WeatherClient::new())
    }

    fn config_helpers() -> Option<HelperRoutes> {
        Some(routes::helper_routes(WeatherClient::new()))
    }

    fn migrations() -> Migrator {
        Migrator::DEFAULT
    }
}
