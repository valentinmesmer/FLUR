// SPDX-License-Identifier: MIT

//! The [`Module`] trait and the type-erased registry (concept doc `module-system`).
//!
//! A module type is a crate implementing [`Module`]. The server lists all
//! module crates in exactly one place (`backend/crates/server/src/modules.rs`):
//!
//! ```ignore
//! pub fn registry() -> ModuleRegistry {
//!     ModuleRegistry::new()
//!         .register::<flur_module_mvg::MvgModule>()
//!         .register::<flur_module_weather::WeatherModule>()
//! }
//! ```
//!
//! `register::<M>()` builds a [`ModuleDescriptor`]: everything the core needs
//! (schema, default config, routers, validator, migrator, jobs, hooks) without
//! knowing `M`.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use sqlx::migrate::Migrator;

use crate::authz::BoxFuture;
use crate::context::{InstanceCtx, InstanceEnv, ValidationCtx};
use crate::error::ApiError;
use crate::hooks::{Hooks, MoveInRequest, ResidentChange};
use crate::jobs::JobSpec;
use crate::router::{HelperRoutes, ModuleRoutes, RouteInfo};
use crate::validation::ValidationErrors;

/// The contract every module type implements.
///
/// Everything a module does goes through this trait and the contexts it hands
/// out; modules depend on `flur-module-api` only – never on `flur-core` or on
/// another module (MS1, MS2).
pub trait Module: Send + Sync + 'static {
    /// Stable identifier of the module type (`"mvg"`), lowercase `[a-z][a-z0-9_]*`. Never changes.
    const TYPE: &'static str;

    /// Version of [`Self::Config`]. Bump on incompatible changes and add a
    /// [`migrate_config`](Self::migrate_config) step with a test (rule C7).
    const CONFIG_VERSION: u32;

    /// Names of the secrets one instance holds (`["password"]`), lowercase
    /// `[a-z][a-z0-9_]{0,31}`. The tenant admin sets them per instance; they never
    /// appear in the config. Read them with [`InstanceCtx::secret`].
    const SECRETS: &'static [&'static str] = &[];

    /// Module types this module needs (MS2a), for example `&["chores", "calendar"]`. The module
    /// reads their data only through [`InstanceCtx::peer_get`]; the server refuses to start when a
    /// required type is not registered, and the UI offers the module only to tenants that have an
    /// instance of every required type.
    const REQUIRES: &'static [&'static str] = &[];

    /// The typed instance configuration (rules C1–C3: `deny_unknown_fields`,
    /// English doc comments, a valid `Default`).
    type Config: Serialize + DeserializeOwned + JsonSchema + Default + Send + Sync + 'static;

    /// Semantic validation (rule C4): unique keys, referenced residents
    /// residents exist, … Structural validation (deserialization into
    /// [`Self::Config`]) has already happened.
    fn validate(
        cfg: &Self::Config,
        ctx: &ValidationCtx,
    ) -> impl Future<Output = Result<(), ValidationErrors>> + Send;

    /// Migrates a stored config from version `from` to [`Self::CONFIG_VERSION`] (one step per call chain).
    ///
    /// # Errors
    /// If the config cannot be migrated.
    fn migrate_config(from: u32, cfg: Value) -> anyhow::Result<Value> {
        let _ = from;
        Ok(cfg)
    }

    /// Routes mounted under `/api/v1/tenants/{tenant_id}/instances/{instance_id}/`.
    fn routes() -> ModuleRoutes<Self>
    where
        Self: Sized;

    /// Config helper routes mounted under `/module-types/{TYPE}/helpers/` (always `Manage`).
    fn config_helpers() -> Option<HelperRoutes> {
        None
    }

    /// The module's migrations (`m_<type>_*` tables, FORCE RLS; template in
    /// `sql/rls_template.sql`), usually `sqlx::migrate!("./migrations")`.
    fn migrations() -> Migrator;

    /// Scheduled jobs, run per enabled instance.
    fn jobs() -> Vec<JobSpec<Self>>
    where
        Self: Sized,
    {
        Vec::new()
    }

    /// Core hooks.
    fn hooks() -> Hooks<Self>
    where
        Self: Sized,
    {
        Hooks::default()
    }
}

type ValidateFn =
    for<'a> fn(&'a Value, &'a ValidationCtx) -> BoxFuture<'a, Result<(), ValidationErrors>>;
type MigrateFn = fn(u32, Value) -> anyhow::Result<Value>;
type ErasedJobFn = dyn Fn(InstanceEnv) -> BoxFuture<'static, anyhow::Result<()>> + Send + Sync;
type ErasedGuardFn =
    dyn Fn(InstanceEnv, MoveInRequest) -> BoxFuture<'static, Result<(), ApiError>> + Send + Sync;
type ErasedResidentFn =
    dyn Fn(InstanceEnv, ResidentChange) -> BoxFuture<'static, Result<(), ApiError>> + Send + Sync;

/// A scheduled job of a module, type-erased.
#[derive(Clone)]
pub struct JobDescriptor {
    name: &'static str,
    interval: Duration,
    lease_ttl: Duration,
    run: Arc<ErasedJobFn>,
}

impl JobDescriptor {
    /// `<module type>.<job>`.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Default run interval.
    #[must_use]
    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// Lease duration.
    #[must_use]
    pub fn lease_ttl(&self) -> Duration {
        self.lease_ttl
    }

    /// Runs the job for one instance (the core supplies the environment inside its own tenant transaction).
    ///
    /// # Errors
    /// The job's error; the runner logs it and continues with the next instance.
    pub fn run(&self, env: InstanceEnv) -> BoxFuture<'static, anyhow::Result<()>> {
        (self.run)(env)
    }
}

/// Everything the core needs to know about a registered module type, without
/// knowing the module's Rust type.
pub struct ModuleDescriptor {
    module_type: &'static str,
    config_version: u32,
    secrets: &'static [&'static str],
    requires: &'static [&'static str],
    config_schema: Value,
    default_config: Value,
    router: Router,
    inventory: Vec<RouteInfo>,
    helpers: Option<(Router, Vec<RouteInfo>)>,
    validate: ValidateFn,
    migrate: MigrateFn,
    migrator: Migrator,
    jobs: Vec<JobDescriptor>,
    residency_guard: Option<Arc<ErasedGuardFn>>,
    on_resident_changed: Option<Arc<ErasedResidentFn>>,
}

impl ModuleDescriptor {
    fn of<M: Module>() -> Self {
        let routes = M::routes();
        let (router, inventory) = routes.into_parts();
        let helpers = M::config_helpers().map(|helpers| {
            let inventory = helpers.inventory().to_vec();
            (helpers.into_router(), inventory)
        });

        let schema = SchemaSettings::draft07()
            .into_generator()
            .into_root_schema_for::<M::Config>();
        let config_schema = serde_json::to_value(schema).unwrap_or(Value::Null);
        let default_config = serde_json::to_value(M::Config::default()).unwrap_or(Value::Null);

        let jobs = M::jobs()
            .into_iter()
            .map(|spec: JobSpec<M>| {
                let run = Arc::clone(&spec.run);
                JobDescriptor {
                    name: spec.name,
                    interval: spec.interval,
                    lease_ttl: spec.lease_ttl,
                    run: Arc::new(
                        move |env: InstanceEnv| -> BoxFuture<'static, anyhow::Result<()>> {
                            match InstanceCtx::<M::Config>::from_env(&env) {
                                Ok(ctx) => run(ctx),
                                Err(error) => {
                                    Box::pin(async move { Err(anyhow::anyhow!("{error}")) })
                                }
                            }
                        },
                    ),
                }
            })
            .collect();

        let hooks = M::hooks();
        let residency_guard = hooks.residency_guard.map(|hook| -> Arc<ErasedGuardFn> {
            Arc::new(
                move |env, request| match InstanceCtx::<M::Config>::from_env(&env) {
                    Ok(ctx) => hook(ctx, request),
                    Err(error) => Box::pin(async move { Err(error) }),
                },
            )
        });
        let on_resident_changed = hooks
            .on_resident_changed
            .map(|hook| -> Arc<ErasedResidentFn> {
                Arc::new(
                    move |env, change| match InstanceCtx::<M::Config>::from_env(&env) {
                        Ok(ctx) => hook(ctx, change),
                        Err(error) => Box::pin(async move { Err(error) }),
                    },
                )
            });

        Self {
            module_type: M::TYPE,
            config_version: M::CONFIG_VERSION,
            secrets: M::SECRETS,
            requires: M::REQUIRES,
            config_schema,
            default_config,
            router,
            inventory,
            helpers,
            validate: validate_erased::<M>,
            migrate: M::migrate_config,
            migrator: {
                // All migrators share `_sqlx_migrations`, so none may complain about
                // versions that belong to another migrator.
                let mut migrator = M::migrations();
                migrator.set_ignore_missing(true);
                migrator
            },
            jobs,
            residency_guard,
            on_resident_changed,
        }
    }

    /// The module type (`"mvg"`).
    #[must_use]
    pub fn module_type(&self) -> &'static str {
        self.module_type
    }

    /// Current config version.
    #[must_use]
    pub fn config_version(&self) -> u32 {
        self.config_version
    }

    /// The secret names an instance of this type holds ([`Module::SECRETS`]).
    #[must_use]
    pub fn secrets(&self) -> &'static [&'static str] {
        self.secrets
    }

    /// The module types this type requires ([`Module::REQUIRES`]).
    #[must_use]
    pub fn requires(&self) -> &'static [&'static str] {
        self.requires
    }

    /// JSON Schema (draft-07) of the config, served by `GET /module-types`.
    #[must_use]
    pub fn config_schema(&self) -> &Value {
        &self.config_schema
    }

    /// The serialized `Default` config new instances start from.
    #[must_use]
    pub fn default_config(&self) -> &Value {
        &self.default_config
    }

    /// The instance routes (clone; mount under `/instances/{instance_id}`).
    pub fn router(&self) -> Router {
        self.router.clone()
    }

    /// Declared instance routes with their actions.
    #[must_use]
    pub fn route_inventory(&self) -> &[RouteInfo] {
        &self.inventory
    }

    /// The config helper routes, if the module has any.
    #[must_use]
    pub fn helpers_router(&self) -> Option<Router> {
        self.helpers.as_ref().map(|(router, _)| router.clone())
    }

    /// Declared helper routes (all `Manage`).
    #[must_use]
    pub fn helper_inventory(&self) -> &[RouteInfo] {
        self.helpers
            .as_ref()
            .map_or(&[], |(_, inventory)| inventory)
    }

    /// The module's migrator (`ignore_missing` is forced on).
    #[must_use]
    pub fn migrator(&self) -> &Migrator {
        &self.migrator
    }

    /// Scheduled jobs.
    #[must_use]
    pub fn jobs(&self) -> &[JobDescriptor] {
        &self.jobs
    }

    /// Migrates a stored config from `from` to the current version.
    ///
    /// # Errors
    /// If the module cannot migrate the config.
    pub fn migrate_config(&self, from: u32, config: Value) -> anyhow::Result<Value> {
        (self.migrate)(from, config)
    }

    /// Structural then semantic validation of a config (rule C4).
    ///
    /// Structural problems (unknown field, missing field, wrong type) are
    /// reported with the offending top-level field as path where it can be
    /// determined (`unknown_field`, `required`), otherwise at the root with
    /// code `invalid`. The semantic step runs only on a structurally valid config.
    ///
    /// # Errors
    /// The collected validation errors.
    pub async fn validate(
        &self,
        config: &Value,
        ctx: &ValidationCtx,
    ) -> Result<(), ValidationErrors> {
        (self.validate)(config, ctx).await
    }

    /// Runs `residency_guard` of this module for one instance; `Ok` if the module has none.
    ///
    /// # Errors
    /// The module's rejection.
    pub async fn residency_guard(
        &self,
        env: &InstanceEnv,
        request: &MoveInRequest,
    ) -> Result<(), ApiError> {
        match &self.residency_guard {
            Some(hook) => hook(env.clone(), request.clone()).await,
            None => Ok(()),
        }
    }

    /// Runs `on_resident_changed` of this module for one instance; `Ok` if the module has none.
    ///
    /// # Errors
    /// The hook's error (the dispatcher logs it).
    pub async fn on_resident_changed(
        &self,
        env: &InstanceEnv,
        change: &ResidentChange,
    ) -> Result<(), ApiError> {
        match &self.on_resident_changed {
            Some(hook) => hook(env.clone(), change.clone()).await,
            None => Ok(()),
        }
    }

    /// `true` if the module registers any hook.
    #[must_use]
    pub fn has_hooks(&self) -> bool {
        self.residency_guard.is_some() || self.on_resident_changed.is_some()
    }
}

fn validate_erased<'a, M: Module>(
    config: &'a Value,
    ctx: &'a ValidationCtx,
) -> BoxFuture<'a, Result<(), ValidationErrors>> {
    Box::pin(async move {
        let typed: M::Config = serde_json::from_value(config.clone())
            .map_err(|error| structural_errors(&error.to_string()))?;
        M::validate(&typed, ctx).await
    })
}

/// Maps a serde deserialization message to a `(path, code)` pair.
fn structural_errors(message: &str) -> ValidationErrors {
    fn between_backticks(message: &str, marker: &str) -> Option<String> {
        let rest = message.strip_prefix(marker)?;
        rest.split('`').next().map(str::to_owned)
    }
    if let Some(field) = between_backticks(message, "unknown field `") {
        ValidationErrors::single(field, "unknown_field")
    } else if let Some(field) = between_backticks(message, "missing field `") {
        ValidationErrors::single(field, "required")
    } else {
        ValidationErrors::single("", "invalid")
    }
}

/// The set of compiled-in module types.
///
/// Built once at startup in `flur-server`; cheap to clone.
#[derive(Clone, Default)]
pub struct ModuleRegistry {
    descriptors: Vec<Arc<ModuleDescriptor>>,
}

impl std::fmt::Debug for ModuleRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModuleRegistry")
            .field("types", &self.types())
            .finish()
    }
}

impl ModuleRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers module type `M`.
    ///
    /// # Panics
    /// If `M::TYPE` is malformed (not `[a-z][a-z0-9_]*`) or already registered –
    /// both are programmer errors caught at startup.
    #[must_use]
    pub fn register<M: Module>(mut self) -> Self {
        let valid = M::TYPE.starts_with(|c: char| c.is_ascii_lowercase())
            && M::TYPE
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        assert!(
            valid,
            "module type `{}` must match [a-z][a-z0-9_]*",
            M::TYPE
        );
        assert!(
            self.get(M::TYPE).is_none(),
            "module type `{}` registered twice",
            M::TYPE
        );
        self.descriptors.push(Arc::new(ModuleDescriptor::of::<M>()));
        self
    }

    /// Keeps only the descriptors accepted by `keep` (e.g. `FLUR_ENABLED_MODULES`).
    #[must_use]
    pub fn retain(mut self, keep: impl Fn(&ModuleDescriptor) -> bool) -> Self {
        self.descriptors.retain(|descriptor| keep(descriptor));
        self
    }

    /// Checks that every required module type is registered.
    ///
    /// # Errors
    /// `(module, required)` pairs of the first unmet requirement.
    pub fn check_requirements(&self) -> Result<(), (&'static str, &'static str)> {
        for descriptor in &self.descriptors {
            if let Some(missing) = descriptor
                .requires()
                .iter()
                .find(|required| self.get(required).is_none())
            {
                return Err((descriptor.module_type(), missing));
            }
        }
        Ok(())
    }

    /// All descriptors in registration order.
    #[must_use]
    pub fn descriptors(&self) -> &[Arc<ModuleDescriptor>] {
        &self.descriptors
    }

    /// The descriptor of a module type.
    #[must_use]
    pub fn get(&self, module_type: &str) -> Option<&Arc<ModuleDescriptor>> {
        self.descriptors
            .iter()
            .find(|descriptor| descriptor.module_type == module_type)
    }

    /// All registered module type names.
    #[must_use]
    pub fn types(&self) -> Vec<&'static str> {
        self.descriptors.iter().map(|d| d.module_type).collect()
    }

    /// Number of registered types.
    #[must_use]
    pub fn len(&self) -> usize {
        self.descriptors.len()
    }

    /// `true` if no module type is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.descriptors.is_empty()
    }
}

/// Minimal module used by doc tests; not part of the contract.
#[doc(hidden)]
pub mod doc_support {
    use schemars::JsonSchema;
    use serde::{Deserialize, Serialize};
    use sqlx::migrate::Migrator;

    use super::{Module, ModuleRoutes, ValidationCtx, ValidationErrors};

    /// Config of [`DocModule`].
    #[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    pub struct DocConfig {
        /// A sample value.
        #[serde(default)]
        pub label: String,
    }

    /// A module without behaviour.
    pub struct DocModule;

    impl Module for DocModule {
        const TYPE: &'static str = "doc";
        const CONFIG_VERSION: u32 = 1;
        type Config = DocConfig;

        async fn validate(_: &DocConfig, _: &ValidationCtx) -> Result<(), ValidationErrors> {
            Ok(())
        }

        fn routes() -> ModuleRoutes<Self> {
            ModuleRoutes::empty()
        }

        fn migrations() -> Migrator {
            Migrator::DEFAULT
        }
    }
}
