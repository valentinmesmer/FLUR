// SPDX-License-Identifier: MIT

//! Module type `calendar`: the flat's shared calendar (concept doc `module-calendar`).
//!
//! The calendar shows *kinds* of entries, and the administration chooses which kinds a calendar
//! offers. A kind is stored (todos, absences: people enter them, [`kind::Shape`] says which
//! fields) or derived (birthdays: computed from the residents, read-only). The pure rules are in
//! [`domain`] and [`derived`], the stored entries in [`store`], the HTTP surface in [`routes`].

pub mod config;
pub mod derived;
pub mod domain;
pub mod kind;
pub mod recurrence;
pub mod routes;
pub mod store;

use flur_module_api::{Module, ModuleRoutes, ValidationCtx, ValidationErrors};
use sqlx::migrate::Migrator;

pub use config::{CONFIG_VERSION, Config};
pub use kind::Kind;
pub use routes::openapi;

/// The `calendar` module type.
#[derive(Debug, Clone, Copy)]
pub struct CalendarModule;

impl Module for CalendarModule {
    const TYPE: &'static str = "calendar";
    const CONFIG_VERSION: u32 = CONFIG_VERSION;
    type Config = Config;

    async fn validate(cfg: &Config, _ctx: &ValidationCtx) -> Result<(), ValidationErrors> {
        cfg.validate()
    }

    fn routes() -> ModuleRoutes<Self> {
        routes::instance_routes()
    }

    fn migrations() -> Migrator {
        sqlx::migrate!("./migrations")
    }
}
