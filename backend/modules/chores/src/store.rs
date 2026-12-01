// SPDX-License-Identifier: MIT

//! SQL of the module. Every statement runs in the request transaction (RLS active), so none
//! filters by tenant; they filter by instance only.

use chrono::{DateTime, NaiveDate, Utc};
use flur_module_api::{InstanceId, ResidentId, TenantId};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::domain::{Planned, Round, Span};

/// One row of `m_chores_assignment`.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Row {
    /// Assignment id.
    pub id: Uuid,
    /// Key of the task in the config.
    pub task_key: String,
    /// First day of the round.
    pub period_start: NaiveDate,
    /// First day of the next round.
    pub period_end: NaiveDate,
    /// The resident who has to do it.
    pub resident_id: ResidentId,
    /// The day it was done.
    pub done_on: Option<NaiveDate>,
}

/// The stored rounds that started up to `up_to`, latest first: those of `m_chores_round` and
/// those known from their assignments only. A round ends with the latest end of its rows.
pub async fn periods(
    conn: &mut PgConnection,
    instance: InstanceId,
    up_to: NaiveDate,
) -> Result<Vec<Span>, sqlx::Error> {
    let rows: Vec<(NaiveDate, NaiveDate)> = sqlx::query_as(
        "select period_start, max(period_end) from ( \
           select period_start, period_end from m_chores_round \
           where instance_id = $1 and period_start <= $2 \
           union all \
           select period_start, period_end from m_chores_assignment \
           where instance_id = $1 and period_start <= $2 \
         ) as rounds group by period_start order by period_start desc",
    )
    .bind(instance)
    .bind(up_to)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(start, end)| Span { start, end })
        .collect())
}

/// Stores the dates of a materialized round, also of one without tasks. The first writer wins.
pub async fn insert_round(
    conn: &mut PgConnection,
    tenant: TenantId,
    instance: InstanceId,
    round: &Round,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into m_chores_round (tenant_id, instance_id, period_start, period_end) \
         values ($1, $2, $3, $4) on conflict (instance_id, period_start) do nothing",
    )
    .bind(tenant)
    .bind(instance)
    .bind(round.start)
    .bind(round.end)
    .execute(conn)
    .await?;
    Ok(())
}

/// Per task, the latest round it was handed out in up to `up_to`: `(task_key, period_start, resident)`.
pub async fn latest_per_task(
    conn: &mut PgConnection,
    instance: InstanceId,
    up_to: NaiveDate,
) -> Result<Vec<(String, NaiveDate, ResidentId)>, sqlx::Error> {
    sqlx::query_as(
        "select distinct on (task_key) task_key, period_start, resident_id \
         from m_chores_assignment where instance_id = $1 and period_start <= $2 \
         order by task_key, period_start desc",
    )
    .bind(instance)
    .bind(up_to)
    .fetch_all(conn)
    .await
}

/// How many tasks each resident has in the round.
pub async fn load_in_round(
    conn: &mut PgConnection,
    instance: InstanceId,
    period_start: NaiveDate,
) -> Result<Vec<(ResidentId, i64)>, sqlx::Error> {
    sqlx::query_as(
        "select resident_id, count(*) from m_chores_assignment \
         where instance_id = $1 and period_start = $2 group by resident_id",
    )
    .bind(instance)
    .bind(period_start)
    .fetch_all(conn)
    .await
}

/// Stores one planned task of a round. A concurrent request that planned the same round wins.
pub async fn insert(
    conn: &mut PgConnection,
    tenant: TenantId,
    instance: InstanceId,
    round: &Round,
    planned: &Planned,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into m_chores_assignment \
           (tenant_id, instance_id, task_key, period_start, period_end, resident_id) \
         values ($1, $2, $3, $4, $5, $6) \
         on conflict (instance_id, task_key, period_start) do nothing",
    )
    .bind(tenant)
    .bind(instance)
    .bind(&planned.task_key)
    .bind(round.start)
    .bind(round.end)
    .bind(planned.resident)
    .execute(conn)
    .await?;
    Ok(())
}

/// All rows of the round starting on `period_start`.
pub async fn list_round(
    conn: &mut PgConnection,
    instance: InstanceId,
    period_start: NaiveDate,
) -> Result<Vec<Row>, sqlx::Error> {
    sqlx::query_as(
        "select id, task_key, period_start, period_end, resident_id, done_on \
         from m_chores_assignment \
         where instance_id = $1 and period_start = $2 order by task_key",
    )
    .bind(instance)
    .bind(period_start)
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
        "select id, task_key, period_start, period_end, resident_id, done_on \
         from m_chores_assignment where instance_id = $1 and id = $2",
    )
    .bind(instance)
    .bind(id)
    .fetch_optional(conn)
    .await
}

/// Ticks the task off. `false` when it was done in the meantime.
pub async fn complete(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
    done_on: NaiveDate,
    done_at: DateTime<Utc>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "update m_chores_assignment set done_on = $3, done_at = $4 \
         where instance_id = $1 and id = $2 and done_on is null",
    )
    .bind(instance)
    .bind(id)
    .bind(done_on)
    .bind(done_at)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Takes the tick back. `false` when the task was not done.
pub async fn reopen(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "update m_chores_assignment set done_on = null, done_at = null \
         where instance_id = $1 and id = $2 and done_on is not null",
    )
    .bind(instance)
    .bind(id)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// One completed or open task of a stored round, for the history.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct HistoryRow {
    /// Key of the task in the config.
    pub task_key: String,
    /// First day of the round.
    pub period_start: NaiveDate,
    /// First day of the next round.
    pub period_end: NaiveDate,
    /// The resident who had to do it.
    pub resident_id: ResidentId,
    /// The day it was done.
    pub done_on: Option<NaiveDate>,
    /// The instant it was done.
    pub done_at: Option<DateTime<Utc>>,
}

/// Stored rounds that overlap `from..=to`, oldest first (at most `limit` rows).
pub async fn history(
    conn: &mut PgConnection,
    instance: InstanceId,
    from: NaiveDate,
    to: NaiveDate,
    limit: i64,
) -> Result<Vec<HistoryRow>, sqlx::Error> {
    sqlx::query_as(
        "select task_key, period_start, period_end, resident_id, done_on, done_at \
         from m_chores_assignment \
         where instance_id = $1 and period_start <= $3 and period_end > $2 \
         order by period_start, task_key limit $4",
    )
    .bind(instance)
    .bind(from)
    .bind(to)
    .bind(limit)
    .fetch_all(conn)
    .await
}
