// SPDX-License-Identifier: MIT

//! SQL of the residency domain. Every function runs on the request transaction
//! (`TenantCtx::tx()` / `TenantContext::tx()`), so FORCE RLS scopes the rows;
//! none of them filter by `tenant_id` by hand (multi-tenancy rule M1).

use chrono::NaiveDate;
use flur_module_api::{ApiError, ResidentId, TenantId};
use sqlx::{FromRow, PgConnection};

use super::domain::Stay;

/// A resident row. `entry_date` is the first entry, `exit_date` the exit of the latest stay.
#[derive(Clone, Debug, FromRow)]
pub struct ResidentRow {
    /// Id.
    pub id: ResidentId,
    /// First name.
    pub first_name: String,
    /// Last name.
    pub last_name: String,
    /// Optional nickname (display name when set).
    pub nickname: Option<String>,
    /// Birthday, if known.
    pub birth_date: Option<NaiveDate>,
    /// First day in the flat.
    pub entry_date: NaiveDate,
    /// Move-out day (exclusive); `None` while living there.
    pub exit_date: Option<NaiveDate>,
}

impl ResidentRow {
    /// `nickname ?? first_name` (concept doc residents).
    #[must_use]
    pub fn display_name(&self) -> String {
        self.nickname
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| self.first_name.clone())
    }
}

/// Maps a database error to an internal error, keeping the SQLSTATE visible to callers that check it.
pub fn db_error(error: &sqlx::Error) -> ApiError {
    ApiError::internal(error)
}

// ---------------------------------------------------------------- residents

/// Residents in `(entry_date, id)` order; with `active_on`, only those living there on that day.
pub async fn list_residents(
    conn: &mut PgConnection,
    active_on: Option<NaiveDate>,
) -> Result<Vec<ResidentRow>, ApiError> {
    sqlx::query_as(
        "select r.id, r.first_name, r.last_name, r.nickname, r.birth_date, \
           (select min(s.entry_date) from residency s where s.resident_id = r.id) as entry_date, \
           (select s.exit_date from residency s where s.resident_id = r.id \
            order by s.entry_date desc limit 1) as exit_date \
         from resident r \
         where ($1::date is null or exists (select 1 from residency s where s.resident_id = r.id \
           and s.entry_date <= $1 and (s.exit_date is null or s.exit_date > $1))) \
         order by 6, r.id",
    )
    .bind(active_on)
    .fetch_all(conn)
    .await
    .map_err(|e| db_error(&e))
}

/// One resident, `None` if unknown in this tenant.
pub async fn get_resident(
    conn: &mut PgConnection,
    id: ResidentId,
) -> Result<Option<ResidentRow>, ApiError> {
    sqlx::query_as(
        "select r.id, r.first_name, r.last_name, r.nickname, r.birth_date, \
           (select min(s.entry_date) from residency s where s.resident_id = r.id) as entry_date, \
           (select s.exit_date from residency s where s.resident_id = r.id \
            order by s.entry_date desc limit 1) as exit_date \
         from resident r where r.id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(|e| db_error(&e))
}

/// One stay of a resident.
#[derive(Clone, Copy, Debug, FromRow)]
pub struct StayRow {
    /// The resident the stay belongs to.
    pub resident_id: ResidentId,
    /// First day of the stay.
    pub entry_date: NaiveDate,
    /// Move-out day (exclusive); `None` while living there.
    pub exit_date: Option<NaiveDate>,
}

impl StayRow {
    /// The stay as a pure domain value.
    #[must_use]
    pub fn stay(&self) -> Stay {
        Stay {
            entry: self.entry_date,
            exit: self.exit_date,
        }
    }
}

/// The stays of one resident (`Some`) or of all residents (`None`) in `(entry_date)` order.
pub async fn list_stays(
    conn: &mut PgConnection,
    resident: Option<ResidentId>,
) -> Result<Vec<StayRow>, ApiError> {
    sqlx::query_as(
        "select resident_id, entry_date, exit_date from residency \
         where $1::uuid is null or resident_id = $1 order by entry_date, id",
    )
    .bind(resident)
    .fetch_all(conn)
    .await
    .map_err(|e| db_error(&e))
}

/// A resident to insert.
#[derive(Clone, Copy, Debug)]
pub struct NewResident<'a> {
    /// Id, chosen by the caller (the move-in guard already saw it).
    pub id: ResidentId,
    /// First name.
    pub first_name: &'a str,
    /// Last name.
    pub last_name: &'a str,
    /// Nickname.
    pub nickname: Option<&'a str>,
    /// Birthday.
    pub birth_date: Option<NaiveDate>,
    /// First residency.
    pub stay: &'a Stay,
}

/// Inserts a resident with their first stay.
pub async fn insert_resident(
    conn: &mut PgConnection,
    tenant: TenantId,
    new: NewResident<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into resident (tenant_id, id, first_name, last_name, nickname, birth_date) \
         values ($1, $2, $3, $4, $5, $6)",
    )
    .bind(tenant)
    .bind(new.id)
    .bind(new.first_name)
    .bind(new.last_name)
    .bind(new.nickname)
    .bind(new.birth_date)
    .execute(&mut *conn)
    .await?;
    insert_stay(conn, tenant, new.id, new.stay).await
}

/// Adds a stay to a resident.
pub async fn insert_stay(
    conn: &mut PgConnection,
    tenant: TenantId,
    resident: ResidentId,
    stay: &Stay,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into residency (tenant_id, resident_id, entry_date, exit_date) \
         values ($1, $2, $3, $4)",
    )
    .bind(tenant)
    .bind(resident)
    .bind(stay.entry)
    .bind(stay.exit)
    .execute(conn)
    .await
    .map(|_| ())
}

/// Replaces all stays of a resident (E6).
pub async fn replace_stays(
    conn: &mut PgConnection,
    tenant: TenantId,
    resident: ResidentId,
    stays: &[Stay],
) -> Result<(), sqlx::Error> {
    sqlx::query("delete from residency where resident_id = $1")
        .bind(resident)
        .execute(&mut *conn)
        .await?;
    for stay in stays {
        insert_stay(&mut *conn, tenant, resident, stay).await?;
    }
    Ok(())
}

/// Writes the exit day of the latest stay of a resident.
pub async fn set_exit(
    conn: &mut PgConnection,
    id: ResidentId,
    exit: NaiveDate,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "update residency set exit_date = $2 where id = (select id from residency \
         where resident_id = $1 order by entry_date desc limit 1)",
    )
    .bind(id)
    .bind(exit)
    .execute(conn)
    .await
    .map(|_| ())
}

/// Locks the resident row, so two concurrent residency changes of one person run one after another.
pub async fn lock_resident(conn: &mut PgConnection, id: ResidentId) -> Result<bool, ApiError> {
    sqlx::query_scalar("select true from resident where id = $1 for update")
        .bind(id)
        .fetch_optional(conn)
        .await
        .map(|found: Option<bool>| found.is_some())
        .map_err(|e| db_error(&e))
}

/// Writes the profile fields of a resident (E6: dates are not part of it).
pub async fn set_profile(
    conn: &mut PgConnection,
    id: ResidentId,
    first_name: &str,
    last_name: &str,
    nickname: Option<&str>,
    birth_date: Option<NaiveDate>,
) -> Result<(), ApiError> {
    sqlx::query(
        "update resident set first_name = $2, last_name = $3, nickname = $4, birth_date = $5 where id = $1",
    )
    .bind(id)
    .bind(first_name)
    .bind(last_name)
    .bind(nickname)
    .bind(birth_date)
    .execute(conn)
    .await
    .map(|_| ())
    .map_err(|e| db_error(&e))
}
