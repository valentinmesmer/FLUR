// SPDX-License-Identifier: MIT

//! Module type `analytics` ("Auswertung"): evaluations of the cleaning plan and the calendar
//! (concept doc `module-analytics`).
//!
//! It **requires** `chores` and `calendar` ([`Module::REQUIRES`]) and reads their data through the
//! core, never from their tables. It stores nothing: periods are chosen per request and every
//! report is computed on the spot. The rules are in [`domain`], the HTTP surface in [`routes`].

pub mod config;
pub mod domain;
pub mod routes;

use flur_module_api::{Module, ModuleRoutes, ValidationCtx, ValidationErrors};
use sqlx::migrate::Migrator;

pub use config::{CONFIG_VERSION, Config, Period, Section};
pub use routes::openapi;

/// The `analytics` module type.
#[derive(Debug, Clone, Copy)]
pub struct AnalyticsModule;

impl Module for AnalyticsModule {
    const TYPE: &'static str = "analytics";
    const CONFIG_VERSION: u32 = CONFIG_VERSION;
    const REQUIRES: &'static [&'static str] = routes::REQUIRES;
    type Config = Config;

    /// The config's own rules, plus: an enabled instance needs its required modules (AN8).
    async fn validate(cfg: &Config, ctx: &ValidationCtx) -> Result<(), ValidationErrors> {
        let mut errors = cfg.validate().err().unwrap_or_default();
        for module_type in routes::REQUIRES {
            match ctx.peer_exists(module_type).await {
                Ok(true) => {}
                Ok(false) => errors.push("", format!("requires_{module_type}")),
                Err(_) => errors.push("", "requirement_check_failed"),
            }
        }
        errors.into_result()
    }

    fn routes() -> ModuleRoutes<Self> {
        routes::instance_routes()
    }

    /// Nothing is stored, hence an empty migrator.
    fn migrations() -> Migrator {
        Migrator::DEFAULT
    }
}
