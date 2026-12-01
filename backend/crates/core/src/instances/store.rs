// SPDX-License-Identifier: MIT

//! Database access of the instance area. Every statement runs in the request's
//! (or job's) tenant transaction; RLS filters `module_instance`, so there is
//! no hand-written tenant filter. `platform_module_type` is a platform table.

use chrono::{DateTime, Utc};
use flur_module_api::{ApiError, InstanceId};
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use utoipa::ToSchema;

/// A `module_instance` row.
#[derive(Debug, Clone, FromRow)]
pub struct InstanceRow {
    /// Primary key.
    pub id: InstanceId,
    /// Module type.
    pub module_type: String,
    /// Display name, unique per tenant.
    pub name: String,
    /// Enabled flag.
    pub enabled: bool,
    /// Stored configuration.
    pub config: Value,
    /// Version of the stored configuration.
    pub config_version: i32,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// Last change.
    pub updated_at: DateTime<Utc>,
}

/// A row with the platform flag of its type.
#[derive(Debug, Clone)]
pub struct InstanceWithType {
    /// The instance.
    pub instance: InstanceRow,
    /// `platform_module_type.enabled` (`false` when the type has no row).
    pub type_enabled: bool,
}

#[derive(FromRow)]
struct JoinedRow {
    #[sqlx(flatten)]
    instance: InstanceRow,
    type_enabled: bool,
}

impl From<JoinedRow> for InstanceWithType {
    fn from(row: JoinedRow) -> Self {
        Self {
            instance: row.instance,
            type_enabled: row.type_enabled,
        }
    }
}

/// An instance as the API presents it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InstanceDto {
    /// Instance id.
    pub id: InstanceId,
    /// Module type.
    pub module_type: String,
    /// Display name.
    pub name: String,
    /// Disabled instances keep their data but are not routable and not shown.
    pub enabled: bool,
    /// `false` when the module type is not compiled in or disabled by the platform.
    pub available: bool,
    /// The configuration, migrated to the module's current version.
    #[schema(value_type = Object)]
    pub config: Value,
    /// Current config version of the module.
    pub config_version: u32,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// Last change.
    pub updated_at: DateTime<Utc>,
}

macro_rules! select_instances {
    ($tail:literal) => {
        concat!(
            "select i.id, i.module_type, i.name, i.enabled, i.config, i.config_version, \
             i.created_at, i.updated_at, coalesce(t.enabled, false) as type_enabled \
             from module_instance i left join platform_module_type t \
               on t.module_type = i.module_type ",
            $tail
        )
    };
}

fn db(error: &sqlx::Error) -> ApiError {
    ApiError::internal(error)
}

pub async fn list(conn: &mut PgConnection) -> Result<Vec<InstanceWithType>, ApiError> {
    let rows: Vec<JoinedRow> = sqlx::query_as(select_instances!("order by i.name, i.id"))
        .fetch_all(conn)
        .await
        .map_err(|e| db(&e))?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub async fn get(
    conn: &mut PgConnection,
    id: InstanceId,
) -> Result<Option<InstanceWithType>, ApiError> {
    let row: Option<JoinedRow> = sqlx::query_as(select_instances!("where i.id = $1"))
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(|e| db(&e))?;
    Ok(row.map(Into::into))
}

/// `Some(enabled)` for a known type row.
pub async fn type_enabled(
    conn: &mut PgConnection,
    module_type: &str,
) -> Result<Option<bool>, ApiError> {
    sqlx::query_scalar("select enabled from platform_module_type where module_type = $1")
        .bind(module_type)
        .fetch_optional(conn)
        .await
        .map_err(|e| db(&e))
}

pub async fn insert(
    conn: &mut PgConnection,
    tenant_id: flur_module_api::TenantId,
    module_type: &str,
    name: &str,
    enabled: bool,
    config: &Value,
    version: u32,
) -> Result<InstanceRow, sqlx::Error> {
    sqlx::query_as(
        "insert into module_instance (tenant_id, module_type, name, enabled, config, config_version) \
         values ($1, $2, $3, $4, $5, $6) \
         returning id, module_type, name, enabled, config, config_version, created_at, updated_at",
    )
    .bind(tenant_id)
    .bind(module_type)
    .bind(name)
    .bind(enabled)
    .bind(config)
    .bind(i32::try_from(version).unwrap_or(i32::MAX))
    .fetch_one(conn)
    .await
}

pub async fn update(
    conn: &mut PgConnection,
    id: InstanceId,
    name: &str,
    enabled: bool,
    config: &Value,
    version: u32,
) -> Result<InstanceRow, sqlx::Error> {
    sqlx::query_as(
        "update module_instance set name = $2, enabled = $3, config = $4, config_version = $5, \
           updated_at = now() where id = $1 \
         returning id, module_type, name, enabled, config, config_version, created_at, updated_at",
    )
    .bind(id)
    .bind(name)
    .bind(enabled)
    .bind(config)
    .bind(i32::try_from(version).unwrap_or(i32::MAX))
    .fetch_one(conn)
    .await
}

pub async fn delete(conn: &mut PgConnection, id: InstanceId) -> Result<bool, ApiError> {
    let affected = sqlx::query("delete from module_instance where id = $1")
        .bind(id)
        .execute(conn)
        .await
        .map_err(|e| db(&e))?
        .rows_affected();
    Ok(affected > 0)
}

/// Enabled instances of the given types (for hooks and jobs).
pub async fn enabled_of_types(
    conn: &mut PgConnection,
    module_types: &[String],
) -> Result<Vec<InstanceRow>, ApiError> {
    sqlx::query_as(
        "select i.id, i.module_type, i.name, i.enabled, i.config, i.config_version, \
           i.created_at, i.updated_at \
         from module_instance i join platform_module_type t on t.module_type = i.module_type \
         where i.enabled and t.enabled and i.module_type = any($1) \
         order by i.created_at, i.id",
    )
    .bind(module_types)
    .fetch_all(conn)
    .await
    .map_err(|e| db(&e))
}

/// `true` if the error is the unique violation of `(tenant_id, name)`.
pub fn is_name_conflict(error: &sqlx::Error) -> bool {
    error.as_database_error().is_some_and(|e| {
        e.is_unique_violation() && e.constraint().is_some_and(|c| c.contains("name"))
    })
}
