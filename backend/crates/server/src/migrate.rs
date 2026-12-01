// SPDX-License-Identifier: MIT

//! Migration runner: the core migrator, then every module migrator.
//!
//! All migrators share the `_sqlx_migrations` table, so each runs with
//! `ignore_missing = true` (it does not know the other migrators' versions).
//! Module migrations use timestamp versions (`20261112120000_init.sql`), which
//! makes version collisions practically impossible (concept doc `module-system`).
//! Migrations run as the owner role (`DATABASE_MIGRATION_URL`); the app role
//! never migrates. sqlx takes an advisory lock, so concurrent replicas are safe.

use std::collections::HashSet;

use anyhow::Context;
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;

use flur_module_api::ModuleRegistry;

/// The core migrator followed by the migrators of all registered modules.
pub struct Migrators {
    core: Migrator,
    modules: ModuleRegistry,
}

impl Migrators {
    /// Collects the core migrator (`backend/migrations`) and the module migrators.
    #[must_use]
    pub fn new(registry: &ModuleRegistry) -> Self {
        let mut core = sqlx::migrate!("../../migrations");
        core.set_ignore_missing(true);
        Self {
            core,
            modules: registry.clone(),
        }
    }

    /// All migrators in execution order: core first.
    pub fn iter(&self) -> impl Iterator<Item = &Migrator> {
        std::iter::once(&self.core).chain(self.modules.descriptors().iter().map(|d| d.migrator()))
    }
}

/// Applies all pending migrations using the migration role.
///
/// # Errors
/// Connection or migration failures.
pub async fn run(migration_url: &str, migrators: &Migrators) -> anyhow::Result<()> {
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(migration_url)
        .await
        .context("connecting with the migration role")?;
    for migrator in migrators.iter() {
        migrator.run(&pool).await.context("running migrations")?;
    }
    pool.close().await;
    Ok(())
}

/// Versions known to `migrators` that are not (successfully) applied yet.
///
/// # Errors
/// Database errors other than the missing `_sqlx_migrations` table (which
/// simply means nothing is applied).
pub async fn pending(pool: &PgPool, migrators: &Migrators) -> Result<Vec<i64>, sqlx::Error> {
    let table_exists: bool =
        sqlx::query_scalar("select to_regclass('_sqlx_migrations') is not null")
            .fetch_one(pool)
            .await?;
    let applied: HashSet<i64> = if table_exists {
        sqlx::query_scalar("select version from _sqlx_migrations where success")
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect()
    } else {
        HashSet::new()
    };
    let mut missing: Vec<i64> = migrators
        .iter()
        .flat_map(|migrator| migrator.iter())
        .filter(|migration| !migration.migration_type.is_down_migration())
        .map(|migration| migration.version)
        .filter(|version| !applied.contains(version))
        .collect();
    missing.sort_unstable();
    Ok(missing)
}
