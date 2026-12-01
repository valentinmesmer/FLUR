// SPDX-License-Identifier: MIT

//! Module type `bring`: a Bring! shopping list (concept doc `module-bring`).
//!
//! The config ([`Config`], the password only as the `password` secret of the
//! instance), the Bring! API client
//! ([`BringClient`], [`BringConnection`]) with the login, the item operations
//! and the re-login on 401, and the routes with the list cache ([`routes`])
//! are wired into [`BringModule`].
//!
//! The Bring! session is cached encrypted (rule BR1) through the sealed methods
//! of [`CacheStore`](flur_module_api::CacheStore) (rule CA4).

pub mod config;
pub mod integration;
pub mod routes;

use flur_module_api::{HelperRoutes, Module, ModuleRoutes, ValidationCtx, ValidationErrors};
use sqlx::migrate::Migrator;

pub use config::{CONFIG_VERSION, Config};
pub use integration::{
    BRING_BASE_URL, BringClient, BringConnection, BringError, InvalidItemName,
    InvalidSpecification, Item, ItemName, ListContents, ListInfo, Session, join_specification,
    names_match, split_specification,
};
pub use routes::openapi;

/// The `bring` module type. It has no tables, hence no migrations.
#[derive(Debug, Clone, Copy)]
pub struct BringModule;

impl Module for BringModule {
    const TYPE: &'static str = "bring";
    const CONFIG_VERSION: u32 = CONFIG_VERSION;
    const SECRETS: &'static [&'static str] = &[routes::PASSWORD_SECRET];
    type Config = Config;

    /// Structural and shape rules of [`Config::validate`].
    async fn validate(cfg: &Config, _: &ValidationCtx) -> Result<(), ValidationErrors> {
        cfg.validate()
    }

    fn routes() -> ModuleRoutes<Self> {
        routes::instance_routes(BringClient::new())
    }

    fn config_helpers() -> Option<HelperRoutes> {
        Some(routes::helper_routes(BringClient::new()))
    }

    fn migrations() -> Migrator {
        Migrator::DEFAULT
    }
}
