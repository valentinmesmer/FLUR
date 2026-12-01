// SPDX-License-Identifier: MIT

//! Core jobs of the inventory (concept doc `scheduled-jobs`, "Inventory").
//!
//! * `audit.prune` – daily 03:30 UTC; deletes audit events older than 12 months
//!   (audit-log rule A4), platform events and every tenant's events.
//! * `kiosk.prune_pairing` – hourly; clears expired, unused pairing codes.
//! * `invitations.prune` – daily 03:45 UTC; deletes invitations expired or revoked more than 30 days ago.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use chrono::{DateTime, Months, Utc};
use flur_module_api::ApiError;
use sqlx::PgConnection;

use super::{JobBody, JobDeclaration, JobRun, JobRunner, JobScope, Schedule, tenant_ids};

/// Name of the audit retention job.
pub const AUDIT_PRUNE: &str = "audit.prune";

/// Name of the pairing-code cleanup job.
pub const KIOSK_PRUNE_PAIRING: &str = "kiosk.prune_pairing";

/// Name of the invitation cleanup job.
pub const INVITATIONS_PRUNE: &str = "invitations.prune";

/// Audit retention in months (audit-log rule A4).
pub const AUDIT_RETENTION_MONTHS: u32 = 12;

/// Registers the core jobs with `runner`.
///
/// # Errors
/// An invalid `FLUR_JOB_<NAME>_INTERVAL` override.
pub fn register(runner: &mut JobRunner) -> anyhow::Result<()> {
    runner.register(
        JobDeclaration {
            name: AUDIT_PRUNE,
            schedule: Schedule::DailyAt {
                hour: 3,
                minute: 30,
            },
            lease_ttl: Duration::from_secs(30 * 60),
            scope: JobScope::Platform,
        },
        body(prune_audit),
    )?;
    runner.register(
        JobDeclaration {
            name: KIOSK_PRUNE_PAIRING,
            schedule: Schedule::Every(Duration::from_secs(3600)),
            lease_ttl: Duration::from_secs(5 * 60),
            scope: JobScope::Platform,
        },
        body(prune_pairing_codes),
    )?;
    runner.register(
        JobDeclaration {
            name: INVITATIONS_PRUNE,
            schedule: Schedule::DailyAt {
                hour: 3,
                minute: 45,
            },
            lease_ttl: Duration::from_secs(5 * 60),
            scope: JobScope::Platform,
        },
        body(prune_invitations),
    )?;
    Ok(())
}

fn body<F, Fut>(run: F) -> JobBody
where
    F: Fn(JobRun) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = anyhow::Result<()>> + Send + 'static,
{
    Arc::new(move |job_run| Box::pin(run(job_run)))
}

/// The retention cut-off: `now` minus twelve months.
#[must_use]
pub fn audit_cutoff(now: DateTime<Utc>) -> DateTime<Utc> {
    now.checked_sub_months(Months::new(AUDIT_RETENTION_MONTHS))
        .unwrap_or(DateTime::<Utc>::MIN_UTC)
}

/// Deletes audit events older than the retention period. Idempotent (J2).
///
/// # Errors
/// The first failing tenant or platform statement; other tenants are still pruned.
pub async fn prune_audit(run: JobRun) -> anyhow::Result<()> {
    let cutoff = audit_cutoff(run.now);
    // Platform events (tenant_id is null) are visible only without tenant context.
    sqlx::query("delete from audit_event where tenant_id is null and created_at < $1")
        .bind(cutoff)
        .execute(&run.pool)
        .await
        .context("pruning platform audit events")?;

    let mut failures = Vec::new();
    for tenant_id in tenant_ids(&run.pool).await? {
        let outcome: anyhow::Result<u64> = async {
            let tx = run.jobs.tenant_tx(tenant_id).await.map_err(api_error)?;
            let deleted = {
                let mut conn = tx.conn().await.map_err(api_error)?;
                delete_audit_before(&mut conn, cutoff).await?
            };
            tx.commit().await?;
            Ok(deleted)
        }
        .await;
        match outcome {
            Ok(deleted) => tracing::info!(tenant = %tenant_id, deleted, "audit events pruned"),
            Err(error) => failures.push(format!("{tenant_id}: {error:#}")),
        }
    }
    anyhow::ensure!(
        failures.is_empty(),
        "audit pruning failed: {}",
        failures.join("; ")
    );
    Ok(())
}

async fn delete_audit_before(
    conn: &mut PgConnection,
    cutoff: DateTime<Utc>,
) -> anyhow::Result<u64> {
    let result = sqlx::query("delete from audit_event where created_at < $1")
        .bind(cutoff)
        .execute(conn)
        .await?;
    Ok(result.rows_affected())
}

/// Deletes invitations that expired or were revoked long ago. Idempotent (J2).
///
/// # Errors
/// Database errors.
pub async fn prune_invitations(run: JobRun) -> anyhow::Result<()> {
    let removed = crate::tenants::invitations::prune(&run.pool)
        .await
        .map_err(api_error)?;
    tracing::info!(removed, "old invitations removed");
    Ok(())
}

/// Clears pairing codes whose validity ended without use (kiosk rule K1).
///
/// # Errors
/// Database errors.
pub async fn prune_pairing_codes(run: JobRun) -> anyhow::Result<()> {
    // Platform table (kiosk_device has no RLS): no tenant transaction needed.
    let cleared = sqlx::query(
        "update kiosk_device set pairing_code_hash = null, pairing_expires_at = null \
         where pairing_code_hash is not null and pairing_expires_at < $1",
    )
    .bind(run.now)
    .execute(&run.pool)
    .await?
    .rows_affected();
    tracing::info!(cleared, "expired pairing codes cleared");
    Ok(())
}

fn api_error(error: ApiError) -> anyhow::Error {
    anyhow::anyhow!("{error:?}")
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn retention_is_twelve_months() {
        let now = Utc.with_ymd_and_hms(2026, 11, 12, 3, 30, 0).unwrap();
        assert_eq!(
            audit_cutoff(now),
            Utc.with_ymd_and_hms(2025, 11, 12, 3, 30, 0).unwrap()
        );
    }
}
