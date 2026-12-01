// SPDX-License-Identifier: MIT

//! Module type `expenses`: splitting shared costs (concept doc `module-expenses`).
//!
//! Everything is an entry: somebody paid an amount and the amount is split into shares of
//! residents (an expense, or a transfer that pays somebody back). The pure rules (splitting,
//! validation, balances, settlement) are in [`domain`], the SQL in [`store`], the HTTP surface in
//! [`routes`].

pub mod config;
pub mod domain;
pub mod routes;
pub mod store;

use flur_module_api::{Module, ModuleRoutes, ValidationCtx, ValidationErrors};
use sqlx::migrate::Migrator;

pub use config::{CONFIG_VERSION, Config};
pub use routes::openapi;

/// The `expenses` module type.
#[derive(Debug, Clone, Copy)]
pub struct ExpensesModule;

impl Module for ExpensesModule {
    const TYPE: &'static str = "expenses";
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
