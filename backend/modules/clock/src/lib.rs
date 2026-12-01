// SPDX-License-Identifier: MIT

//! Module type `clock`: date and time in the tenant time zone.
//!
//! The smallest complete module and the **reference implementation** of the
//! module contract (concept docs `module-clock`, `module-development`): a
//! typed [`Config`], an [`impl Module`](flur_module_api::Module), no routes,
//! no migrations, no jobs. The time is rendered in the browser; the backend
//! part only exercises the contract (schema, defaults, validation, registration).
//!
//! Register it in `flur-server` with
//! `.register::<flur_module_clock::ClockModule>()`.

mod config;

pub use config::{CONFIG_VERSION, Config};

use flur_module_api::{Module, ModuleRoutes, ValidationCtx, ValidationErrors};
use sqlx::migrate::Migrator;

/// The `clock` module type.
#[derive(Debug, Clone, Copy)]
pub struct ClockModule;

impl Module for ClockModule {
    const TYPE: &'static str = "clock";
    const CONFIG_VERSION: u32 = CONFIG_VERSION;
    type Config = Config;

    /// No semantic rules beyond the schema (concept doc: "Validation: none").
    async fn validate(_: &Config, _: &ValidationCtx) -> Result<(), ValidationErrors> {
        Ok(())
    }

    /// The clock has no endpoints; the widget needs no data.
    fn routes() -> ModuleRoutes<Self> {
        ModuleRoutes::empty()
    }

    /// The clock has no tables, hence an empty migrator.
    fn migrations() -> Migrator {
        Migrator::DEFAULT
    }
}
