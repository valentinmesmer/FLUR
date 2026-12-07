// SPDX-License-Identifier: MIT

//! Module type `shopping`: the flat's shopping list (concept doc `module-shopping`).
//!
//! Items are stored in the module's own table ([`store`]); the pure rules are in [`domain`] and
//! the HTTP surface in [`routes`]. The module has no settings ([`Config`]).

pub mod config;
pub mod domain;
pub mod routes;
pub mod store;

use flur_module_api::{Module, ModuleRoutes, ValidationCtx, ValidationErrors};
use sqlx::migrate::Migrator;

pub use config::{CONFIG_VERSION, Config};
pub use routes::openapi;

/// The `shopping` module type.
#[derive(Debug, Clone, Copy)]
pub struct ShoppingModule;

impl Module for ShoppingModule {
    const TYPE: &'static str = "shopping";
    const CONFIG_VERSION: u32 = CONFIG_VERSION;
    type Config = Config;

    async fn validate(_: &Config, _: &ValidationCtx) -> Result<(), ValidationErrors> {
        Ok(())
    }

    fn routes() -> ModuleRoutes<Self> {
        routes::instance_routes()
    }

    fn migrations() -> Migrator {
        sqlx::migrate!("./migrations")
    }
}
