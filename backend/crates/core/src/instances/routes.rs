// SPDX-License-Identifier: MIT

//! Endpoints of the instance area (concept doc `module-system`, "Endpoints").

use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, FromRef, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use flur_module_api::{
    Action, ApiError, ApiJson, ApiQuery, AuditRecord, InstanceId, ValidationCtx, ValidationErrors,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};

use super::context::RequestContext;
use super::mount;
use super::store::{self, InstanceDto};
use super::{Instances, config, parse_instance_id, secrets};
use crate::audit::write_event;
use crate::auth::{Authenticator, UserCtx};
use crate::authz::router::{CoreRouter, CoreRoutes};
use crate::events::EventKind;
use crate::secrets::Secrets;
use crate::tenancy::scope::RouteScope;
use crate::tenancy::{Tenancy, TenantCtx};
use crate::views;

/// A module type as offered to clients.
#[derive(Debug, Serialize, ToSchema)]
pub struct ModuleTypeDto {
    /// The type (`mvg`).
    pub module_type: String,
    /// Current config version.
    pub config_version: u32,
    /// JSON Schema (draft-07) of the config.
    #[schema(value_type = Object)]
    pub config_schema: Value,
    /// The config new instances start from.
    #[schema(value_type = Object)]
    pub default_config: Value,
    /// Names of the secrets an instance of this type holds (set per instance).
    pub secrets: Vec<String>,
    /// Module types this type needs: offered only to tenants that have an instance of each.
    pub requires: Vec<String>,
}

/// A module type as the platform operator sees it.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModuleTypeDto {
    /// The type.
    pub module_type: String,
    /// Enabled by the platform operator.
    pub enabled: bool,
    /// Compiled into (and not filtered out of) this server.
    pub compiled_in: bool,
    /// Current config version; `null` when not compiled in.
    pub config_version: Option<u32>,
}

/// Body of `PATCH /admin/module-types/{module_type}`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PatchModuleType {
    /// Enable or disable the type platform-wide.
    pub enabled: bool,
}

/// Body of `POST /tenants/{t}/instances`. The instance starts enabled with the
/// type's default config; secrets and config are set afterwards.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInstance {
    /// The module type.
    pub module_type: String,
    /// Display name, unique per tenant, 1 to 60 characters.
    pub name: String,
}

/// Body of `PUT /tenants/{t}/instances/{id}`; omitted fields stay unchanged.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInstance {
    /// New display name.
    pub name: Option<String>,
    /// Enable or disable (disabled instances keep their data).
    pub enabled: Option<bool>,
    /// The complete new configuration.
    #[schema(value_type = Option<Object>)]
    pub config: Option<Value>,
}

/// Query of the write endpoints.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct WriteQuery {
    /// Validate only; nothing is stored.
    #[serde(default)]
    pub dry_run: bool,
}

/// Answer of a successful dry run.
#[derive(Debug, Serialize, ToSchema)]
pub struct DryRunOk {
    /// Always `true`; problems are `422 validation_failed`.
    pub valid: bool,
}

fn validated_name(raw: &str) -> Result<String, ApiError> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(ApiError::from(ValidationErrors::single("name", "invalid")));
    }
    Ok(name.to_owned())
}

fn name_taken() -> ApiError {
    ApiError::from(ValidationErrors::single("name", "duplicate"))
}

impl Instances {
    /// The module-facing context of a core request (shares its transaction).
    pub(crate) async fn tenant_context(
        &self,
        ctx: &TenantCtx,
        scope: &RouteScope,
    ) -> Result<RequestContext, ApiError> {
        drop(ctx.tx().await?);
        let tx = scope
            .tx
            .get()
            .cloned()
            .ok_or_else(|| ApiError::internal("transaction was not opened"))?;
        Ok(self.factory.build(
            ctx.tenant_id(),
            ctx.principal().clone(),
            ctx.time_zone(),
            tx,
            ctx.actor(),
        ))
    }

    /// Queues `instance.changed` and commits: the event leaves only after the commit (RT1).
    async fn commit_changed(
        &self,
        request: &RequestContext,
        id: InstanceId,
    ) -> Result<(), ApiError> {
        request.push(EventKind::InstanceChanged { instance_id: id });
        self.factory.finish(request, true).await
    }
}

/// Module types the platform enabled, with schema and default config.
#[utoipa::path(
    get,
    path = "/api/v1/module-types", operation_id = "listModuleTypes",
    responses((status = 200, description = "Enabled module types", body = Vec<ModuleTypeDto>)),
    tag = "instances"
)]
pub async fn list_module_types(
    _ctx: UserCtx,
    State(instances): State<Instances>,
) -> Result<Json<Vec<ModuleTypeDto>>, ApiError> {
    let enabled: Vec<String> =
        sqlx::query_scalar("select module_type from platform_module_type where enabled")
            .fetch_all(&instances.pool)
            .await
            .map_err(|e| ApiError::internal(&e))?;
    Ok(Json(
        instances
            .registry
            .descriptors()
            .iter()
            .filter(|d| enabled.iter().any(|t| t == d.module_type()))
            .map(|d| ModuleTypeDto {
                module_type: d.module_type().to_owned(),
                config_version: d.config_version(),
                config_schema: d.config_schema().clone(),
                default_config: d.default_config().clone(),
                secrets: d.secrets().iter().map(|name| (*name).to_owned()).collect(),
                requires: d.requires().iter().map(|name| (*name).to_owned()).collect(),
            })
            .collect(),
    ))
}

async fn admin_types(instances: &Instances) -> Result<Vec<AdminModuleTypeDto>, ApiError> {
    let rows: Vec<(String, bool)> = sqlx::query_as(
        "select module_type, enabled from platform_module_type order by module_type",
    )
    .fetch_all(&instances.pool)
    .await
    .map_err(|e| ApiError::internal(&e))?;
    Ok(rows
        .into_iter()
        .map(|(module_type, enabled)| {
            let descriptor = instances.descriptor(&module_type);
            AdminModuleTypeDto {
                compiled_in: descriptor.is_some(),
                config_version: descriptor.map(|d| d.config_version()),
                module_type,
                enabled,
            }
        })
        .collect())
}

/// All module types known to the platform.
#[utoipa::path(
    get,
    path = "/api/v1/admin/module-types", operation_id = "adminListModuleTypes",
    responses((status = 200, description = "Module types", body = Vec<AdminModuleTypeDto>)),
    tag = "instances"
)]
pub async fn admin_list_module_types(
    _ctx: UserCtx,
    State(instances): State<Instances>,
) -> Result<Json<Vec<AdminModuleTypeDto>>, ApiError> {
    Ok(Json(admin_types(&instances).await?))
}

/// One module type of the platform.
#[utoipa::path(
    get,
    path = "/api/v1/admin/module-types/{module_type}", operation_id = "adminGetModuleType",
    params(("module_type" = String, Path, description = "Module type")),
    responses(
        (status = 200, description = "The type", body = AdminModuleTypeDto),
        (status = 404, description = "Unknown type", body = flur_module_api::Problem),
    ),
    tag = "instances"
)]
pub async fn admin_get_module_type(
    _ctx: UserCtx,
    State(instances): State<Instances>,
    Path(module_type): Path<String>,
) -> Result<Json<AdminModuleTypeDto>, ApiError> {
    admin_types(&instances)
        .await?
        .into_iter()
        .find(|t| t.module_type == module_type)
        .map(Json)
        .ok_or_else(ApiError::not_found)
}

/// Enables or disables a module type platform-wide.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/module-types/{module_type}", operation_id = "adminPatchModuleType",
    params(("module_type" = String, Path, description = "Module type")),
    request_body = PatchModuleType,
    responses(
        (status = 200, description = "Updated", body = AdminModuleTypeDto),
        (status = 404, description = "Unknown type", body = flur_module_api::Problem),
    ),
    tag = "instances"
)]
pub async fn admin_patch_module_type(
    ctx: UserCtx,
    State(instances): State<Instances>,
    Path(module_type): Path<String>,
    ApiJson(body): ApiJson<PatchModuleType>,
) -> Result<Json<AdminModuleTypeDto>, ApiError> {
    let mut tx = instances
        .pool
        .begin()
        .await
        .map_err(|e| ApiError::internal(&e))?;
    let updated =
        sqlx::query("update platform_module_type set enabled = $2 where module_type = $1")
            .bind(&module_type)
            .bind(body.enabled)
            .execute(&mut *tx)
            .await
            .map_err(|e| ApiError::internal(&e))?
            .rows_affected();
    if updated == 0 {
        return Err(ApiError::not_found());
    }
    // Platform event: written without tenant context (tenant_id null).
    write_event(
        &mut tx,
        None,
        ctx.actor(),
        &AuditRecord {
            action: "instances.module_type.updated".to_owned(),
            instance_id: None,
            entity_id: None,
            subject: None,
        },
    )
    .await?;
    tx.commit().await.map_err(|e| ApiError::internal(&e))?;
    admin_get_module_type(ctx, State(instances), Path(module_type)).await
}

/// The instances of a tenant (including disabled and unavailable ones).
#[utoipa::path(
    get,
    path = "/api/v1/tenants/{tenant_id}/instances", operation_id = "listInstances",
    params(("tenant_id" = Uuid, Path, description = "Tenant id")),
    responses((status = 200, description = "Instances ordered by name", body = Vec<InstanceDto>)),
    tag = "instances"
)]
pub async fn list_instances(
    ctx: TenantCtx,
    State(instances): State<Instances>,
) -> Result<Json<Vec<InstanceDto>>, ApiError> {
    let rows = {
        let mut conn = ctx.tx().await?;
        store::list(&mut conn).await?
    };
    rows.into_iter()
        .map(|row| instances.present(row))
        .collect::<Result<Vec<_>, _>>()
        .map(Json)
}

/// One instance.
#[utoipa::path(
    get,
    path = "/api/v1/tenants/{tenant_id}/instances/{instance_id}", operation_id = "getInstance",
    params(("tenant_id" = Uuid, Path, description = "Tenant id"), ("instance_id" = Uuid, Path, description = "Instance id")),
    responses(
        (status = 200, description = "The instance with its migrated config", body = InstanceDto),
        (status = 404, description = "No such instance", body = flur_module_api::Problem),
    ),
    tag = "instances"
)]
pub async fn get_instance(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Path((_, raw_id)): Path<(String, String)>,
) -> Result<Json<InstanceDto>, ApiError> {
    let id = parse_instance_id(&raw_id)?;
    let row = {
        let mut conn = ctx.tx().await?;
        store::get(&mut conn, id).await?
    };
    instances
        .present(row.ok_or_else(ApiError::not_found)?)
        .map(Json)
}

/// Creates an instance with the type's default config. Every instance starts enabled, whether or
/// not that config is complete yet; the first save of an enabled instance validates it (rule C10).
#[utoipa::path(
    post,
    path = "/api/v1/tenants/{tenant_id}/instances", operation_id = "createInstance",
    params(("tenant_id" = Uuid, Path, description = "Tenant id")),
    request_body = CreateInstance,
    responses(
        (status = 201, description = "Created", body = InstanceDto),
        (status = 404, description = "`module_type_disabled`", body = flur_module_api::Problem),
        (status = 422, description = "`validation_failed` (name, module type)", body = flur_module_api::Problem),
    ),
    tag = "instances"
)]
pub async fn create_instance(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    ApiJson(body): ApiJson<CreateInstance>,
) -> Result<Response, ApiError> {
    let name = validated_name(&body.name)?;
    let descriptor = instances
        .descriptor(&body.module_type)
        .cloned()
        .ok_or_else(|| ApiError::from(ValidationErrors::single("module_type", "unknown")))?;
    {
        let mut conn = ctx.tx().await?;
        match store::type_enabled(&mut conn, descriptor.module_type()).await? {
            Some(true) => {}
            _ => return Err(ApiError::module_type_disabled()),
        }
    }
    let tenant = instances.tenant_context(&ctx, &scope).await?;
    let row = {
        let mut conn = ctx.tx().await?;
        store::insert(
            &mut conn,
            ctx.tenant_id(),
            descriptor.module_type(),
            &name,
            true,
            descriptor.default_config(),
            descriptor.config_version(),
        )
        .await
        .map_err(|e| {
            if store::is_name_conflict(&e) {
                name_taken()
            } else {
                ApiError::internal(&e)
            }
        })?
    };
    ctx.record_audit(AuditRecord {
        action: "instances.instance.created".to_owned(),
        instance_id: Some(row.id),
        entity_id: Some(row.id.as_uuid()),
        subject: None,
    })
    .await?;
    instances.commit_changed(&tenant, row.id).await?;
    let dto = instances.present(store::InstanceWithType {
        instance: row,
        type_enabled: true,
    })?;
    Ok((StatusCode::CREATED, Json(dto)).into_response())
}

/// Updates name, enabled flag and/or config (`?dry_run=true` validates only).
#[utoipa::path(
    put,
    path = "/api/v1/tenants/{tenant_id}/instances/{instance_id}", operation_id = "updateInstance",
    params(("tenant_id" = Uuid, Path, description = "Tenant id"), ("instance_id" = Uuid, Path, description = "Instance id"), WriteQuery),
    request_body = UpdateInstance,
    responses(
        (status = 200, description = "Updated instance (or dry-run result)", body = InstanceDto),
        (status = 404, description = "No such instance", body = flur_module_api::Problem),
        (status = 422, description = "`validation_failed`", body = flur_module_api::Problem),
    ),
    tag = "instances"
)]
pub async fn update_instance(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    Path((_, raw_id)): Path<(String, String)>,
    ApiQuery(query): ApiQuery<WriteQuery>,
    ApiJson(body): ApiJson<UpdateInstance>,
) -> Result<Response, ApiError> {
    let id = parse_instance_id(&raw_id)?;
    let current = {
        let mut conn = ctx.tx().await?;
        store::get(&mut conn, id).await?
    }
    .ok_or_else(ApiError::not_found)?;
    let descriptor = instances.descriptor(&current.instance.module_type).cloned();
    let name = match &body.name {
        Some(raw) => validated_name(raw)?,
        None => current.instance.name.clone(),
    };
    let tenant = instances.tenant_context(&ctx, &scope).await?;

    // The config is migrated on every save, so the next PUT stores the current version (Y6).
    // A disabled instance may keep an unfinished or faulty config: it is validated only when the
    // result is enabled (saving an enabled instance, enabling it) and for a dry run (rule C10).
    let enabled = body.enabled.unwrap_or(current.instance.enabled);
    let (config, version) = match (&descriptor, body.config) {
        (Some(descriptor), supplied) => {
            if supplied.is_some() && !current.type_enabled {
                return Err(ApiError::module_type_disabled());
            }
            let config = match supplied {
                Some(config) => config,
                None => config::migrate(
                    descriptor,
                    current.instance.config_version,
                    current.instance.config.clone(),
                )?,
            };
            if enabled || query.dry_run {
                config::validate(
                    descriptor,
                    &config,
                    &ValidationCtx::new(tenant.tenant.clone(), Some(id)),
                )
                .await?;
            }
            (config, descriptor.config_version())
        }
        (None, None) => (
            current.instance.config.clone(),
            u32::try_from(current.instance.config_version).unwrap_or(1),
        ),
        (None, Some(_)) => return Err(ApiError::module_type_disabled()),
    };
    let preview = |row: store::InstanceRow| store::InstanceWithType {
        instance: row,
        type_enabled: current.type_enabled,
    };
    if query.dry_run {
        return Ok(Json(DryRunOk { valid: true }).into_response());
    }
    let row = {
        let mut conn = ctx.tx().await?;
        store::update(&mut conn, id, &name, enabled, &config, version)
            .await
            .map_err(|e| {
                if store::is_name_conflict(&e) {
                    name_taken()
                } else {
                    ApiError::internal(&e)
                }
            })?
    };
    ctx.record_audit(AuditRecord {
        action: "instances.instance.updated".to_owned(),
        instance_id: Some(id),
        entity_id: Some(id.as_uuid()),
        subject: None,
    })
    .await?;
    instances.commit_changed(&tenant, id).await?;
    instances
        .present(preview(row))
        .map(Json)
        .map(IntoResponse::into_response)
}

/// Deletes an instance with its module data; removes it from all views.
#[utoipa::path(
    delete,
    path = "/api/v1/tenants/{tenant_id}/instances/{instance_id}", operation_id = "deleteInstance",
    params(("tenant_id" = Uuid, Path, description = "Tenant id"), ("instance_id" = Uuid, Path, description = "Instance id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 404, description = "No such instance", body = flur_module_api::Problem),
    ),
    tag = "instances"
)]
pub async fn delete_instance(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    Path((_, raw_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let id = parse_instance_id(&raw_id)?;
    let tenant = instances.tenant_context(&ctx, &scope).await?;
    {
        let mut conn = ctx.tx().await?;
        if !store::delete(&mut conn, id).await? {
            return Err(ApiError::not_found());
        }
        views::remove_instance(&mut conn, id).await?;
    }
    ctx.record_audit(AuditRecord {
        action: "instances.instance.deleted".to_owned(),
        instance_id: Some(id),
        entity_id: Some(id.as_uuid()),
        subject: None,
    })
    .await?;
    instances.commit_changed(&tenant, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Routes of the instance area, including the mounts that dispatch into module routers.
#[must_use]
pub fn routes<S>() -> CoreRoutes<S>
where
    S: Clone + Send + Sync + 'static,
    Authenticator: FromRef<S>,
    Tenancy: FromRef<S>,
    Instances: FromRef<S>,
    Secrets: FromRef<S>,
{
    const INSTANCES: &str = "/tenants/{tenant_id}/instances";
    const INSTANCE: &str = "/tenants/{tenant_id}/instances/{instance_id}";
    const SECRETS: &str = "/tenants/{tenant_id}/instances/{instance_id}/secrets";
    const SECRET: &str = "/tenants/{tenant_id}/instances/{instance_id}/secrets/{name}";
    const MOUNT: &str = "/tenants/{tenant_id}/instances/{instance_id}/{*rest}";
    const HELPERS: &str = "/tenants/{tenant_id}/module-types/{module_type}/helpers/{*rest}";
    CoreRouter::new()
        .get("/module-types", Action::Read, list_module_types)
        .get(
            "/admin/module-types",
            Action::Platform,
            admin_list_module_types,
        )
        .get(
            "/admin/module-types/{module_type}",
            Action::Platform,
            admin_get_module_type,
        )
        .patch(
            "/admin/module-types/{module_type}",
            Action::Platform,
            admin_patch_module_type,
        )
        .get(INSTANCES, Action::Read, list_instances)
        .post(INSTANCES, Action::Manage, create_instance)
        .get(INSTANCE, Action::Read, get_instance)
        .put(INSTANCE, Action::Manage, update_instance)
        .delete(INSTANCE, Action::Manage, delete_instance)
        .get(SECRETS, Action::Manage, secrets::list_secrets)
        .put(SECRET, Action::Manage, secrets::put_secret)
        .delete(SECRET, Action::Manage, secrets::delete_secret)
        // Module routes authorize their own declared actions (ModuleRouter);
        // the mount only needs an authenticated principal of the tenant.
        .get(MOUNT, Action::Read, mount::instance_route)
        .post(MOUNT, Action::Read, mount::instance_route)
        .put(MOUNT, Action::Read, mount::instance_route)
        .patch(MOUNT, Action::Read, mount::instance_route)
        .delete(MOUNT, Action::Read, mount::instance_route)
        .get(HELPERS, Action::Manage, mount::helper_route)
        .post(HELPERS, Action::Manage, mount::helper_route)
        .build()
}
