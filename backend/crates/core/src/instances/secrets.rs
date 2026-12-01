// SPDX-License-Identifier: MIT

//! Secrets of one instance (concept doc `secrets`): the names come from the
//! module type (`Module::SECRETS`), the values are write-only.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use flur_module_api::{ApiError, ApiJson, AuditRecord, InstanceId};
use serde::Serialize;
use sqlx::PgConnection;
use utoipa::ToSchema;

use super::{Instances, parse_instance_id, store};
use crate::secrets::{PutSecret, Secrets};
use crate::tenancy::TenantCtx;

/// A secret slot of an instance as listed: never its value.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SecretItem {
    /// Secret name, declared by the module type.
    pub name: String,
    /// Whether a value is stored.
    pub set: bool,
    /// Last write; `null` while not set.
    pub updated_at: Option<DateTime<Utc>>,
}

/// The declared secret names of the instance's module type.
async fn declared(
    conn: &mut PgConnection,
    instances: &Instances,
    id: InstanceId,
) -> Result<&'static [&'static str], ApiError> {
    let row = store::get(conn, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let descriptor = instances
        .descriptor(&row.instance.module_type)
        .ok_or_else(ApiError::module_type_disabled)?;
    Ok(descriptor.secrets())
}

/// Like [`declared`], and `404` unless `name` is one of them.
async fn declared_name(
    conn: &mut PgConnection,
    instances: &Instances,
    id: InstanceId,
    name: &str,
) -> Result<(), ApiError> {
    if declared(conn, instances, id).await?.contains(&name) {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

/// The secrets of an instance: every name its module declares, with its state.
#[utoipa::path(
    get,
    path = "/api/v1/tenants/{tenant_id}/instances/{instance_id}/secrets", operation_id = "listInstanceSecrets",
    params(("tenant_id" = Uuid, Path, description = "Tenant id"), ("instance_id" = Uuid, Path, description = "Instance id")),
    responses(
        (status = 200, description = "Declared secrets without values", body = Vec<SecretItem>),
        (status = 404, description = "No such instance", body = flur_module_api::Problem),
    ),
    tag = "instances"
)]
pub async fn list_secrets(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    State(secrets): State<Secrets>,
    Path((_, raw_id)): Path<(String, String)>,
) -> Result<Json<Vec<SecretItem>>, ApiError> {
    let id = parse_instance_id(&raw_id)?;
    let mut conn = ctx.tx().await?;
    let names = declared(&mut conn, &instances, id).await?;
    let stored = secrets.list(&mut conn, id).await?;
    Ok(Json(
        names
            .iter()
            .map(|name| {
                let updated_at = stored
                    .iter()
                    .find(|(stored, _)| stored == name)
                    .map(|(_, updated_at)| *updated_at);
                SecretItem {
                    name: (*name).to_owned(),
                    set: updated_at.is_some(),
                    updated_at,
                }
            })
            .collect(),
    ))
}

/// Sets or replaces a secret of an instance; the response never contains the value.
#[utoipa::path(
    put,
    path = "/api/v1/tenants/{tenant_id}/instances/{instance_id}/secrets/{name}", operation_id = "putInstanceSecret",
    params(("tenant_id" = Uuid, Path, description = "Tenant id"), ("instance_id" = Uuid, Path, description = "Instance id"), ("name" = String, Path, description = "Secret name")),
    request_body = PutSecret,
    responses(
        (status = 200, description = "Stored", body = SecretItem),
        (status = 404, description = "No such instance or secret name", body = flur_module_api::Problem),
        (status = 422, description = "Invalid value", body = flur_module_api::Problem),
        (status = 503, description = "`secrets_unavailable`", body = flur_module_api::Problem),
    ),
    tag = "instances"
)]
pub async fn put_secret(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    State(secrets): State<Secrets>,
    Path((_, raw_id, name)): Path<(String, String, String)>,
    ApiJson(body): ApiJson<PutSecret>,
) -> Result<Json<SecretItem>, ApiError> {
    let id = parse_instance_id(&raw_id)?;
    let updated_at = {
        let mut conn = ctx.tx().await?;
        declared_name(&mut conn, &instances, id, &name).await?;
        secrets
            .put(&mut conn, ctx.tenant_id(), id, &name, &body.value)
            .await?
    };
    ctx.record_audit(AuditRecord {
        action: "secrets.secret.updated".to_owned(),
        instance_id: Some(id),
        entity_id: None,
        subject: None,
    })
    .await?;
    Ok(Json(SecretItem {
        name,
        set: true,
        updated_at: Some(updated_at),
    }))
}

/// Removes a secret of an instance.
#[utoipa::path(
    delete,
    path = "/api/v1/tenants/{tenant_id}/instances/{instance_id}/secrets/{name}", operation_id = "deleteInstanceSecret",
    params(("tenant_id" = Uuid, Path, description = "Tenant id"), ("instance_id" = Uuid, Path, description = "Instance id"), ("name" = String, Path, description = "Secret name")),
    responses(
        (status = 204, description = "Removed"),
        (status = 404, description = "No such instance, secret name or value", body = flur_module_api::Problem),
    ),
    tag = "instances"
)]
pub async fn delete_secret(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    State(secrets): State<Secrets>,
    Path((_, raw_id, name)): Path<(String, String, String)>,
) -> Result<StatusCode, ApiError> {
    let id = parse_instance_id(&raw_id)?;
    {
        let mut conn = ctx.tx().await?;
        declared_name(&mut conn, &instances, id, &name).await?;
        secrets.delete(&mut conn, id, &name).await?;
    }
    ctx.record_audit(AuditRecord {
        action: "secrets.secret.deleted".to_owned(),
        instance_id: Some(id),
        entity_id: None,
        subject: None,
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
