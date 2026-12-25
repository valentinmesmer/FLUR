// SPDX-License-Identifier: MIT

//! SQL of the module. Every statement runs in the request transaction (RLS active), so none
//! filters by tenant; they filter by instance only.

use chrono::NaiveDate;
use flur_module_api::{InstanceId, ResidentId, TenantId};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::domain::{Draft, Entry, Series};
use crate::kind::Kind;
use crate::recurrence::{Frequency, Recurrence};

/// A query that reads entries with the rule of their series (for an occurrence), plus `$tail`.
macro_rules! select_entries {
    ($tail:literal) => {
        concat!(
            "select e.id, e.kind, e.title, e.starts_on, e.ends_on, e.resident_id, ",
            "e.done_on, e.series_id, s.frequency, s.interval_count, s.until ",
            "from m_calendar_entry e left join m_calendar_series s on s.id = e.series_id ",
            $tail
        )
    };
}

/// One row of `m_calendar_entry` with the rule of its series.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Row {
    /// Entry id.
    pub id: Uuid,
    /// Key of the kind.
    pub kind: String,
    /// The text.
    pub title: Option<String>,
    /// First day.
    pub starts_on: NaiveDate,
    /// Last day.
    pub ends_on: NaiveDate,
    /// The resident it belongs to.
    pub resident_id: Option<ResidentId>,
    /// The day a todo was ticked off.
    pub done_on: Option<NaiveDate>,
    /// The series it is an occurrence of.
    pub series_id: Option<Uuid>,
    /// Key of the series' frequency.
    pub frequency: Option<String>,
    /// The series' interval.
    pub interval_count: Option<i16>,
    /// The series' last day.
    pub until: Option<NaiveDate>,
}

impl Row {
    /// The series of the row, `None` for a single entry.
    fn series(&self) -> Option<Series> {
        Some(Series {
            id: self.series_id?,
            rule: Recurrence {
                frequency: Frequency::from_key(self.frequency.as_deref()?)?,
                interval: u8::try_from(self.interval_count?).ok()?,
                until: self.until,
            },
        })
    }

    /// The entry, `None` when the row has a kind this version does not know.
    #[must_use]
    pub fn entry(&self) -> Option<Entry> {
        Some(Entry {
            id: Some(self.id),
            kind: Kind::from_key(&self.kind)?,
            title: self.title.clone(),
            starts_on: self.starts_on,
            ends_on: self.ends_on,
            resident: self.resident_id,
            age: None,
            done_on: self.done_on,
            recurrence: self.series(),
        })
    }
}

/// The entries of the given kinds that touch the days `from..=to`.
pub async fn list_between(
    conn: &mut PgConnection,
    instance: InstanceId,
    kinds: &[&str],
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<Row>, sqlx::Error> {
    let kinds: Vec<String> = kinds.iter().map(|kind| (*kind).to_owned()).collect();
    sqlx::query_as(select_entries!(
        "where e.instance_id = $1 and e.kind = any($2) \
           and e.starts_on <= $4 and e.ends_on >= $3 order by e.starts_on, e.id"
    ))
    .bind(instance)
    .bind(kinds)
    .bind(from)
    .bind(to)
    .fetch_all(conn)
    .await
}

/// One row of the instance.
pub async fn get(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
) -> Result<Option<Row>, sqlx::Error> {
    sqlx::query_as(select_entries!("where e.instance_id = $1 and e.id = $2"))
        .bind(instance)
        .bind(id)
        .fetch_optional(conn)
        .await
}

/// Stores the rule of a new series.
pub async fn insert_series(
    conn: &mut PgConnection,
    tenant: TenantId,
    instance: InstanceId,
    rule: Recurrence,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "insert into m_calendar_series (tenant_id, instance_id, frequency, interval_count, until) \
         values ($1, $2, $3, $4, $5) returning id",
    )
    .bind(tenant)
    .bind(instance)
    .bind(rule.frequency.key())
    .bind(i16::from(rule.interval))
    .bind(rule.until)
    .fetch_one(conn)
    .await
}

/// Stores a new entry, an occurrence when `series` is given.
pub async fn insert(
    conn: &mut PgConnection,
    tenant: TenantId,
    instance: InstanceId,
    draft: &Draft,
    series: Option<Uuid>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "insert into m_calendar_entry \
           (tenant_id, instance_id, kind, title, starts_on, ends_on, resident_id, series_id) \
         values ($1, $2, $3, $4, $5, $6, $7, $8) returning id",
    )
    .bind(tenant)
    .bind(instance)
    .bind(draft.kind.key())
    .bind(&draft.title)
    .bind(draft.starts_on)
    .bind(draft.ends_on)
    .bind(draft.resident)
    .bind(series)
    .fetch_one(conn)
    .await
}

/// Stores the further occurrences of a series, one single-day entry per day, shaped like `draft`.
pub async fn insert_occurrences(
    conn: &mut PgConnection,
    tenant: TenantId,
    instance: InstanceId,
    draft: &Draft,
    series: Uuid,
    days: &[NaiveDate],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into m_calendar_entry \
           (tenant_id, instance_id, kind, title, starts_on, ends_on, resident_id, series_id) \
         select $1, $2, $3, $4, day, day, $5, $6 from unnest($7::date[]) as day",
    )
    .bind(tenant)
    .bind(instance)
    .bind(draft.kind.key())
    .bind(&draft.title)
    .bind(draft.resident)
    .bind(series)
    .bind(days)
    .execute(conn)
    .await?;
    Ok(())
}

/// Replaces title, days and tick of an entry. `false` when it does not exist.
pub async fn update(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
    draft: &Draft,
    done_on: Option<NaiveDate>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "update m_calendar_entry set title = $3, starts_on = $4, ends_on = $5, done_on = $6 \
         where instance_id = $1 and id = $2",
    )
    .bind(instance)
    .bind(id)
    .bind(&draft.title)
    .bind(draft.starts_on)
    .bind(draft.ends_on)
    .bind(done_on)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Sets the title of the occurrences of a series from `from` on (all when `None`) and moves them
/// by `shift_days`. Ticks stay as they are.
pub async fn update_series(
    conn: &mut PgConnection,
    instance: InstanceId,
    series: Uuid,
    from: Option<NaiveDate>,
    title: Option<&str>,
    shift_days: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "update m_calendar_entry set title = $4, \
           starts_on = starts_on + $5::int, ends_on = ends_on + $5::int \
         where instance_id = $1 and series_id = $2 and ($3::date is null or starts_on >= $3)",
    )
    .bind(instance)
    .bind(series)
    .bind(from)
    .bind(title)
    .bind(shift_days)
    .execute(conn)
    .await?;
    Ok(())
}

/// Locks an entry until the request's transaction ends, so two ticks cannot both move a series.
pub async fn lock(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("select 1 from m_calendar_entry where instance_id = $1 and id = $2 for update")
        .bind(instance)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Moves the open occurrences of a series after `day` by `shift_days` (rule CA15), unless one of
/// them had already begun on the day of the tick: then a newer occurrence has taken over.
pub async fn shift_later(
    conn: &mut PgConnection,
    instance: InstanceId,
    series: Uuid,
    day: NaiveDate,
    ticked: NaiveDate,
    shift_days: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "update m_calendar_entry set \
           starts_on = starts_on + $5::int, ends_on = ends_on + $5::int \
         where instance_id = $1 and series_id = $2 and starts_on > $3 and done_on is null \
           and not exists (select 1 from m_calendar_entry begun \
             where begun.instance_id = $1 and begun.series_id = $2 \
               and begun.starts_on > $3 and begun.starts_on <= $4)",
    )
    .bind(instance)
    .bind(series)
    .bind(day)
    .bind(ticked)
    .bind(shift_days)
    .execute(conn)
    .await?;
    Ok(())
}

/// Removes an entry. `false` when it does not exist.
pub async fn delete(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("delete from m_calendar_entry where instance_id = $1 and id = $2")
        .bind(instance)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() == 1)
}

/// Removes the occurrences of a series from `from` on (all when `None`).
pub async fn delete_series(
    conn: &mut PgConnection,
    instance: InstanceId,
    series: Uuid,
    from: Option<NaiveDate>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "delete from m_calendar_entry \
         where instance_id = $1 and series_id = $2 and ($3::date is null or starts_on >= $3)",
    )
    .bind(instance)
    .bind(series)
    .bind(from)
    .execute(&mut *conn)
    .await?;
    prune_series(conn, instance).await
}

/// Drops the series that no occurrence points at any more.
pub async fn prune_series(
    conn: &mut PgConnection,
    instance: InstanceId,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "delete from m_calendar_series s where s.instance_id = $1 \
           and not exists (select 1 from m_calendar_entry e where e.series_id = s.id)",
    )
    .bind(instance)
    .execute(conn)
    .await?;
    Ok(())
}

/// Sets or clears the tick of one entry. `false` when it does not exist.
pub async fn set_done(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
    done_on: Option<NaiveDate>,
) -> Result<bool, sqlx::Error> {
    let result =
        sqlx::query("update m_calendar_entry set done_on = $3 where instance_id = $1 and id = $2")
            .bind(instance)
            .bind(id)
            .bind(done_on)
            .execute(conn)
            .await?;
    Ok(result.rows_affected() == 1)
}

/// Makes a single entry the first occurrence of a series. `false` when it does not exist.
pub async fn attach_series(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
    series: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "update m_calendar_entry set series_id = $3 where instance_id = $1 and id = $2",
    )
    .bind(instance)
    .bind(id)
    .bind(series)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() == 1)
}
