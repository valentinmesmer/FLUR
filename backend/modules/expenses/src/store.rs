// SPDX-License-Identifier: MIT

//! SQL of the module. Every statement runs in the request transaction (RLS active), so none
//! filters by tenant; they filter by instance only.

use chrono::NaiveDate;
use flur_module_api::{InstanceId, ResidentId, TenantId};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::domain::{Category, Draft, EntryShare, Flow, Kind, Split};

/// One row of `m_expenses_entry`.
#[derive(Debug, Clone, sqlx::FromRow)]
struct EntryRow {
    id: Uuid,
    kind: String,
    title: Option<String>,
    amount_cents: i64,
    payer_id: ResidentId,
    spent_on: NaiveDate,
    split: String,
    category: Option<String>,
}

/// One row of `m_expenses_share`.
#[derive(Debug, Clone, sqlx::FromRow)]
struct ShareRow {
    entry_id: Uuid,
    resident_id: ResidentId,
    amount_cents: i64,
    weight: Option<i32>,
}

/// A stored entry with its shares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Entry id.
    pub id: Uuid,
    /// Expense or transfer.
    pub kind: Kind,
    /// The text.
    pub title: Option<String>,
    /// The whole amount in minor units.
    pub amount_cents: i64,
    /// Who paid.
    pub payer_id: ResidentId,
    /// The day.
    pub spent_on: NaiveDate,
    /// How it was split.
    pub split: Split,
    /// The category, if any.
    pub category: Option<Category>,
    /// The shares, ordered by resident id.
    pub shares: Vec<EntryShare>,
}

/// A query that reads entries, plus `$tail`.
macro_rules! select_entries {
    ($tail:literal) => {
        concat!(
            "select id, kind, title, amount_cents, payer_id, spent_on, split, category ",
            "from m_expenses_entry ",
            $tail
        )
    };
}

/// Joins rows to entries; a row with a kind or split this version does not know is left out.
fn assemble(rows: Vec<EntryRow>, shares: Vec<ShareRow>) -> Vec<Entry> {
    rows.into_iter()
        .filter_map(|row| {
            Some(Entry {
                id: row.id,
                kind: Kind::from_key(&row.kind)?,
                title: row.title,
                amount_cents: row.amount_cents,
                payer_id: row.payer_id,
                spent_on: row.spent_on,
                split: Split::from_key(&row.split)?,
                category: row.category.as_deref().and_then(Category::from_key),
                shares: shares
                    .iter()
                    .filter(|share| share.entry_id == row.id)
                    .map(|share| EntryShare {
                        resident_id: share.resident_id,
                        amount_cents: share.amount_cents,
                        weight: share.weight,
                    })
                    .collect(),
            })
        })
        .collect()
}

async fn shares_of(conn: &mut PgConnection, ids: &[Uuid]) -> Result<Vec<ShareRow>, sqlx::Error> {
    sqlx::query_as(
        "select entry_id, resident_id, amount_cents, weight from m_expenses_share \
         where entry_id = any($1) order by entry_id, resident_id",
    )
    .bind(ids)
    .fetch_all(conn)
    .await
}

/// Number of entries of the instance.
pub async fn count(conn: &mut PgConnection, instance: InstanceId) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("select count(*) from m_expenses_entry where instance_id = $1")
        .bind(instance)
        .fetch_one(conn)
        .await
}

/// One page of entries, newest first (rule EX11).
pub async fn list(
    conn: &mut PgConnection,
    instance: InstanceId,
    limit: i64,
    offset: i64,
) -> Result<Vec<Entry>, sqlx::Error> {
    let rows: Vec<EntryRow> = sqlx::query_as(select_entries!(
        "where instance_id = $1 order by spent_on desc, created_at desc, id desc limit $2 offset $3"
    ))
    .bind(instance)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let shares = shares_of(conn, &ids).await?;
    Ok(assemble(rows, shares))
}

/// One entry of the instance.
pub async fn get(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
) -> Result<Option<Entry>, sqlx::Error> {
    let rows: Vec<EntryRow> = sqlx::query_as(select_entries!("where instance_id = $1 and id = $2"))
        .bind(instance)
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
    let shares = shares_of(conn, &[id]).await?;
    Ok(assemble(rows, shares).into_iter().next())
}

async fn insert_shares(
    conn: &mut PgConnection,
    tenant: TenantId,
    entry: Uuid,
    shares: &[EntryShare],
) -> Result<(), sqlx::Error> {
    let residents: Vec<Uuid> = shares
        .iter()
        .map(|share| share.resident_id.as_uuid())
        .collect();
    let amounts: Vec<i64> = shares.iter().map(|share| share.amount_cents).collect();
    let weights: Vec<Option<i32>> = shares.iter().map(|share| share.weight).collect();
    sqlx::query(
        "insert into m_expenses_share (tenant_id, entry_id, resident_id, amount_cents, weight) \
         select $1, $2, resident, amount, weight \
         from unnest($3::uuid[], $4::bigint[], $5::int[]) as s(resident, amount, weight)",
    )
    .bind(tenant)
    .bind(entry)
    .bind(residents)
    .bind(amounts)
    .bind(weights)
    .execute(conn)
    .await?;
    Ok(())
}

/// Stores a new entry with its shares and returns its id.
pub async fn insert(
    conn: &mut PgConnection,
    tenant: TenantId,
    instance: InstanceId,
    draft: &Draft,
) -> Result<Uuid, sqlx::Error> {
    let id: Uuid = sqlx::query_scalar(
        "insert into m_expenses_entry \
           (tenant_id, instance_id, kind, title, amount_cents, payer_id, spent_on, split, category) \
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9) returning id",
    )
    .bind(tenant)
    .bind(instance)
    .bind(draft.kind.key())
    .bind(&draft.title)
    .bind(draft.amount_cents)
    .bind(draft.payer)
    .bind(draft.spent_on)
    .bind(draft.split.key())
    .bind(draft.category.map(Category::key))
    .fetch_one(&mut *conn)
    .await?;
    insert_shares(conn, tenant, id, &draft.shares).await?;
    Ok(id)
}

/// Replaces an entry completely, shares included (rule EX10). `false` when it does not exist.
pub async fn replace(
    conn: &mut PgConnection,
    tenant: TenantId,
    instance: InstanceId,
    id: Uuid,
    draft: &Draft,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "update m_expenses_entry set title = $3, amount_cents = $4, payer_id = $5, spent_on = $6, \
           split = $7, category = $8, updated_at = now() where instance_id = $1 and id = $2",
    )
    .bind(instance)
    .bind(id)
    .bind(&draft.title)
    .bind(draft.amount_cents)
    .bind(draft.payer)
    .bind(draft.spent_on)
    .bind(draft.split.key())
    .bind(draft.category.map(Category::key))
    .execute(&mut *conn)
    .await?;
    if result.rows_affected() != 1 {
        return Ok(false);
    }
    sqlx::query("delete from m_expenses_share where entry_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    insert_shares(conn, tenant, id, &draft.shares).await?;
    Ok(true)
}

/// Removes an entry and its shares (they cascade). `false` when it does not exist.
pub async fn delete(
    conn: &mut PgConnection,
    instance: InstanceId,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("delete from m_expenses_entry where instance_id = $1 and id = $2")
        .bind(instance)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() == 1)
}

#[derive(sqlx::FromRow)]
struct FlowRow {
    resident_id: ResidentId,
    kind: String,
    paid: i64,
    owed: i64,
}

/// What every resident with an entry paid and owes per kind of entry, in one aggregate query
/// (rule EX7); [`crate::domain::balances`] turns it into balances and statistics.
pub async fn flows(
    conn: &mut PgConnection,
    instance: InstanceId,
) -> Result<Vec<Flow>, sqlx::Error> {
    let rows: Vec<FlowRow> = sqlx::query_as(
        "select resident_id, kind, sum(paid)::bigint as paid, sum(owed)::bigint as owed from ( \
           select payer_id as resident_id, kind, amount_cents as paid, 0::bigint as owed \
             from m_expenses_entry where instance_id = $1 \
           union all \
           select s.resident_id, e.kind, 0::bigint, s.amount_cents \
             from m_expenses_share s join m_expenses_entry e on e.id = s.entry_id \
             where e.instance_id = $1 \
         ) flows group by resident_id, kind",
    )
    .bind(instance)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            Some(Flow {
                resident: row.resident_id,
                kind: Kind::from_key(&row.kind)?,
                paid: row.paid,
                owed: row.owed,
            })
        })
        .collect())
}

/// Sum of the expenses (not the transfers) of the instance.
pub async fn total_spent(
    conn: &mut PgConnection,
    instance: InstanceId,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "select coalesce(sum(amount_cents), 0)::bigint from m_expenses_entry \
         where instance_id = $1 and kind = 'expense'",
    )
    .bind(instance)
    .fetch_one(conn)
    .await
}
