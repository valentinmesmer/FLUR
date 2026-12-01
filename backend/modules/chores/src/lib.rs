// SPDX-License-Identifier: MIT

//! Module type `chores`: a cleaning plan for the flat (concept doc `module-chores`).
//!
//! The plan (tasks and rhythm) is the instance config. Tasks are handed out in rounds of a
//! configurable number of days (for example Wednesday to Wednesday) and rotate through the
//! residents; each task has its own frequency and each person gets a limited number of tasks per
//! round. Tasks can be done late within a catch-up window. The pure rules are in
//! [`domain`], the stored rounds in [`store`] and [`materialize`], the HTTP surface in [`routes`].

pub mod config;
pub mod domain;
pub mod materialize;
pub mod routes;
pub mod store;

use flur_module_api::{Module, ModuleRoutes, ValidationCtx, ValidationErrors};
use sqlx::migrate::Migrator;

pub use config::{CONFIG_VERSION, Config};
pub use routes::openapi;

/// The `chores` module type.
#[derive(Debug, Clone, Copy)]
pub struct ChoresModule;

impl Module for ChoresModule {
    const TYPE: &'static str = "chores";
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
