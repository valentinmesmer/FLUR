// SPDX-License-Identifier: MIT

//! Module instances (concept docs `module-system`, `module-config`).
//!
//! ```text
//! registry (compiled in) ─► platform_module_type (enabled flag, startup upsert)
//!                                   │
//! tenant admin ─► POST /instances ──┴─► config pipeline ─► module_instance (jsonb + version)
//!
//! /tenants/{t}/instances/{id}/…  ─► resolve instance (enabled? type enabled? compiled in?)
//!                                   ─► migrate config ─► InstanceEnv ─► module router
//! ```
//!
//! * [`Instances`] is the service in the application state: registry access,
//!   context construction, startup sync, hook dispatch and module job runs.
//! * [`routes`] declares the core endpoints (module types, instance CRUD,
//!   admin module types, the secrets of an instance) and the two mount points that dispatch into module
//!   routers; [`module_route_inventory`] lists the mounted module routes with
//!   their actions for the generated isolation and role tests.

pub mod config;
pub mod context;
mod jobs;
mod mount;
mod peers;
pub mod routes;
pub mod secrets;
pub(crate) mod store;

use std::sync::Arc;

use flur_module_api::{
    ApiError, Clock, InstanceEnv, InstanceId, ModuleDescriptor, ModuleHooksDispatcher,
    ModuleRegistry, RouteInfo, TenantContext, TenantId, TenantTz,
};
use serde_json::Value;
use sqlx::PgPool;

use crate::events::EventHub;
use crate::hooks::RegistryHooksDispatcher;
use crate::secrets::Secrets;
pub use context::{ContextFactory, CoreServices, RequestContext, ServiceScope, TenantServices};
pub use routes::routes;
pub use store::{InstanceDto, InstanceRow};

/// The instance service. Cheap to clone; lives in the application state.
#[derive(Clone)]
pub struct Instances {
    pub(crate) pool: PgPool,
    pub(crate) registry: ModuleRegistry,
    pub(crate) factory: ContextFactory,
}

impl Instances {
    /// Creates the service.
    #[must_use]
    pub fn new(
        pool: PgPool,
        registry: ModuleRegistry,
        clock: Arc<dyn Clock>,
        secrets: Secrets,
        services: Arc<dyn TenantServices>,
        hub: EventHub,
    ) -> Self {
        Self {
            pool,
            registry: registry.clone(),
            factory: ContextFactory::new(
                clock,
                secrets,
                services,
                hub,
                Arc::new(peers::RegistryPeers::new(registry)),
            ),
        }
    }

    /// The registry (compiled in and enabled by `FLUR_ENABLED_MODULES`).
    #[must_use]
    pub fn registry(&self) -> &ModuleRegistry {
        &self.registry
    }

    /// The context factory (hooks, jobs and other areas that run module code).
    #[must_use]
    pub fn factory(&self) -> &ContextFactory {
        &self.factory
    }

    /// Upserts every registered module type into `platform_module_type`
    /// (startup). New types start enabled; flags of existing rows are kept.
    ///
    /// # Errors
    /// Database errors.
    pub async fn sync_module_types(&self) -> Result<(), sqlx::Error> {
        for descriptor in self.registry.descriptors() {
            sqlx::query(
                "insert into platform_module_type (module_type) values ($1) \
                 on conflict (module_type) do nothing",
            )
            .bind(descriptor.module_type())
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    /// The real hook dispatcher (guards in the caller's transaction, `on_*` after commit).
    #[must_use]
    pub fn hooks_dispatcher(&self) -> Arc<dyn ModuleHooksDispatcher> {
        Arc::new(RegistryHooksDispatcher::new(self.clone()))
    }

    pub(crate) fn descriptor(&self, module_type: &str) -> Option<&Arc<ModuleDescriptor>> {
        self.registry.get(module_type)
    }

    /// The environment a module sees for `row`: migrated config + tenant context.
    ///
    /// # Errors
    /// Internal errors for configs that cannot be migrated.
    pub(crate) fn env_for(
        &self,
        descriptor: &ModuleDescriptor,
        row: &InstanceRow,
        tenant: &TenantContext,
    ) -> Result<InstanceEnv, ApiError> {
        let config = config::migrate(descriptor, row.config_version, row.config.clone())?;
        Ok(InstanceEnv {
            tenant: tenant.clone(),
            instance_id: row.id,
            config: Arc::new(config),
        })
    }

    pub(crate) fn tenant_tz(raw: &str, tenant_id: TenantId) -> Result<TenantTz, ApiError> {
        TenantTz::parse(raw).map_err(|e| ApiError::internal(&format!("tenant {tenant_id}: {e}")))
    }

    /// Config of an instance as the API presents it (migrated to the current version).
    pub(crate) fn present(&self, row: store::InstanceWithType) -> Result<InstanceDto, ApiError> {
        let descriptor = self.descriptor(&row.instance.module_type);
        let available = descriptor.is_some() && row.type_enabled;
        let (config, version): (Value, u32) = match descriptor {
            Some(descriptor) => (
                config::migrate(
                    descriptor,
                    row.instance.config_version,
                    row.instance.config.clone(),
                )?,
                descriptor.config_version(),
            ),
            None => (
                row.instance.config.clone(),
                u32::try_from(row.instance.config_version).unwrap_or(0),
            ),
        };
        Ok(InstanceDto {
            id: row.instance.id,
            module_type: row.instance.module_type,
            name: row.instance.name,
            enabled: row.instance.enabled,
            available,
            config,
            config_version: version,
            created_at: row.instance.created_at,
            updated_at: row.instance.updated_at,
        })
    }
}

/// The instance id of a mounted route's path parameter.
pub(crate) fn parse_instance_id(raw: &str) -> Result<InstanceId, ApiError> {
    raw.parse().map_err(|_| ApiError::not_found())
}

/// Prefix under which module instance routes are mounted (relative to `/api/v1`).
pub const INSTANCE_MOUNT: &str = "/tenants/{tenant_id}/instances/{instance_id}";

/// Prefix under which module config helpers are mounted (relative to `/api/v1`).
pub const HELPER_MOUNT: &str = "/tenants/{tenant_id}/module-types/{module_type}/helpers";

/// The routes modules declared, with full (mounted) paths and their actions,
/// for the generated isolation and role tests. Helpers are listed with `Manage`.
#[must_use]
pub fn module_route_inventory(registry: &ModuleRegistry) -> Vec<RouteInfo> {
    let mut out = Vec::new();
    for descriptor in registry.descriptors() {
        let helper_prefix = HELPER_MOUNT.replace("{module_type}", descriptor.module_type());
        for (prefix, routes) in [
            (INSTANCE_MOUNT.to_owned(), descriptor.route_inventory()),
            (helper_prefix, descriptor.helper_inventory()),
        ] {
            out.extend(routes.iter().map(|route| RouteInfo {
                method: route.method.clone(),
                path: format!("{prefix}{}", route.path),
                action: route.action,
            }));
        }
    }
    out
}
