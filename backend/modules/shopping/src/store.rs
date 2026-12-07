// SPDX-License-Identifier: MIT

//! SQL of the module. Every statement runs in the request transaction (RLS active), so none
//! filters by tenant; they filter by instance only.

use chrono::NaiveDate;
use flur_module_api::{InstanceId, ResidentId, TenantId};
use sqlx::PgConnection;
use uuid::Uuid;

/// One row of `m_shopping_item`.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Row {
    /// Item id.
    pub id: Uuid,
    /// The name.
    pub name: String,
    /// The day the item was ticked off.
    pub done_on: Option<NaiveDate>,
    /// The resident that ticked it off, if known.
    pub bought_by: Option<ResidentId>,
}

/// The items still to buy and those ticked off on `today`, alphabetical.
pub async fn list(
    conn: &mut PgConnection,
    instance: InstanceId,
    today: NaiveDate,
) -> Result<Vec<Row>, sqlx::Error> {
    sqlx::query_as(
        "select id, name, done_on, bought_by from m_shopping_item \
         where instance_id = $1 and (done_on is null or done_on >= $2) \
         order by lower(name), id",
    )
    .bind(instance)
    .bind(today)
    .fetch_all(conn)
    .await
}

/// One row of the instance.
pub async fn get(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
) -> Result<Option<Row>, sqlx::Error> {
    sqlx::query_as(
        "select id, name, done_on, bought_by from m_shopping_item where instance_id = $1 and id = $2",
    )
    .bind(instance)
    .bind(id)
    .fetch_optional(conn)
    .await
}

/// The item still to buy that has `name`, compared case-insensitively.
pub async fn find_open(
    conn: &mut PgConnection,
    instance: InstanceId,
    name: &str,
) -> Result<Option<Row>, sqlx::Error> {
    sqlx::query_as(
        "select id, name, done_on, bought_by from m_shopping_item \
         where instance_id = $1 and done_on is null and lower(name) = lower($2) \
         order by created_at limit 1",
    )
    .bind(instance)
    .bind(name)
    .fetch_optional(conn)
    .await
}

/// Stores a new item.
pub async fn insert(
    conn: &mut PgConnection,
    tenant: TenantId,
    instance: InstanceId,
    name: &str,
) -> Result<Row, sqlx::Error> {
    sqlx::query_as(
        "insert into m_shopping_item (tenant_id, instance_id, name) values ($1, $2, $3) \
         returning id, name, done_on, bought_by",
    )
    .bind(tenant)
    .bind(instance)
    .bind(name)
    .fetch_one(conn)
    .await
}

/// Ticks an item off on `done_on` by `bought_by` or back (`None`). `None` when it does not exist.
pub async fn set_done(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
    done_on: Option<NaiveDate>,
    bought_by: Option<ResidentId>,
) -> Result<Option<Row>, sqlx::Error> {
    sqlx::query_as(
        "update m_shopping_item set done_on = $3, bought_by = $4 where instance_id = $1 and id = $2 \
         returning id, name, done_on, bought_by",
    )
    .bind(instance)
    .bind(id)
    .bind(done_on)
    .bind(bought_by)
    .fetch_optional(conn)
    .await
}

/// Deletes an item. `false` when it does not exist.
pub async fn delete(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("delete from m_shopping_item where instance_id = $1 and id = $2")
        .bind(instance)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Deletes the items ticked off before `today` (rule SH3).
pub async fn prune(
    conn: &mut PgConnection,
    instance: InstanceId,
    today: NaiveDate,
) -> Result<(), sqlx::Error> {
    sqlx::query("delete from m_shopping_item where instance_id = $1 and done_on < $2")
        .bind(instance)
        .bind(today)
        .execute(conn)
        .await?;
    Ok(())
}
