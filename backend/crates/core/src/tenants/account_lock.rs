// SPDX-License-Identifier: MIT

//! Job `accounts.lock` (rule I11): accounts of moved-out residents are locked in the IdP.
//!
//! P9 closes the flat on the move-out day by itself; this job additionally deactivates the
//! login once nothing is left to log in for, and reactivates it when that changes. The state
//! lives in the IdP, so every run just compares it with the database (idempotent, J2).

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use chrono::{DateTime, NaiveDate, Utc};
use flur_module_api::{TenantId, TenantTz};
use sqlx::PgPool;

use super::idp::Idp;
use crate::jobs::{JobDeclaration, JobRun, JobRunner, JobScope, Schedule, tenant_ids};
use crate::tenancy::JobCtx;

/// Name of the job.
pub const ACCOUNTS_LOCK: &str = "accounts.lock";

/// Registers the job; without a configured IdP there is nothing to lock.
///
/// # Errors
/// An invalid `FLUR_JOB_ACCOUNTS_LOCK_INTERVAL` override.
pub fn register(runner: &mut JobRunner, idp: Idp, admin_group: String) -> anyhow::Result<()> {
    if !idp.is_configured() {
        return Ok(());
    }
    runner.register(
        JobDeclaration {
            name: ACCOUNTS_LOCK,
            schedule: Schedule::Every(Duration::from_secs(5 * 60)),
            lease_ttl: Duration::from_secs(5 * 60),
            scope: JobScope::Platform,
        },
        Arc::new(move |run| {
            let idp = idp.clone();
            let admin_group = admin_group.clone();
            Box::pin(async move { sync(run, &idp, &admin_group).await })
        }),
    )
}

/// What the database says about the accounts, by OIDC subject.
#[derive(Debug, Default, PartialEq, Eq)]
struct Accounts {
    /// Linked to a resident who has moved out.
    moved_out: HashSet<String>,
    /// Still needed: a flat they live in (or will), an admin without a resident, or an
    /// open invitation.
    needed: HashSet<String>,
}

impl Accounts {
    /// One membership. `exit` is `None` without a linked resident.
    fn add(&mut self, sub: String, admin: bool, exit: Option<Option<NaiveDate>>, today: NaiveDate) {
        match exit {
            Some(Some(exit)) if exit <= today => {
                self.moved_out.insert(sub);
            }
            Some(_) => {
                self.needed.insert(sub);
            }
            None if admin => {
                self.needed.insert(sub);
            }
            None => {}
        }
    }

    fn to_lock(&self) -> impl Iterator<Item = &String> {
        self.moved_out.difference(&self.needed)
    }
}

async fn accounts(pool: &PgPool, jobs: &JobCtx, now: DateTime<Utc>) -> anyhow::Result<Accounts> {
    let mut accounts = Accounts::default();
    // A failing flat fails the run: a partial picture could lock an account that is needed.
    for tenant_id in tenant_ids(pool).await? {
        add_flat(&mut accounts, pool, jobs, tenant_id, now)
            .await
            .with_context(|| format!("flat {tenant_id}"))?;
    }
    // Invitations are a platform table: someone invited again must be able to log in.
    let invited: Vec<String> = sqlx::query_scalar(
        "select u.oidc_sub from invitation i join app_user u on lower(u.email) = i.email \
         where i.used_at is null and i.revoked_at is null and i.expires_at > $1",
    )
    .bind(now)
    .fetch_all(pool)
    .await?;
    accounts.needed.extend(invited);
    Ok(accounts)
}

async fn add_flat(
    accounts: &mut Accounts,
    pool: &PgPool,
    jobs: &JobCtx,
    tenant_id: TenantId,
    now: DateTime<Utc>,
) -> anyhow::Result<()> {
    let zone: String = sqlx::query_scalar("select timezone from tenant where id = $1")
        .bind(tenant_id)
        .fetch_one(pool)
        .await?;
    let today = TenantTz::parse(&zone)?.local_date(now);
    let tx = jobs
        .tenant_tx(tenant_id)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let rows: Vec<(String, bool, bool, Option<NaiveDate>)> = {
        let mut conn = tx.conn().await.map_err(|e| anyhow::anyhow!("{e:?}"))?;
        // explicit tenant filter: membership is a platform table without RLS
        sqlx::query_as(
            "select u.oidc_sub, m.role = 'tenant_admin', r.id is not null, \
             (select s.exit_date from residency s where s.resident_id = r.id \
              order by s.entry_date desc limit 1) \
             from membership m join app_user u on u.id = m.user_id \
             left join resident r on r.id = m.resident_id where m.tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_all(&mut *conn)
        .await?
    };
    tx.commit().await?;
    for (sub, admin, linked, exit) in rows {
        accounts.add(sub, admin, linked.then_some(exit), today);
    }
    Ok(())
}

/// Brings the IdP in line with the database.
async fn sync(run: JobRun, idp: &Idp, admin_group: &str) -> anyhow::Result<()> {
    let accounts = accounts(&run.pool, &run.jobs, run.now).await?;
    let mut failures = Vec::new();
    for user in idp.locked().await? {
        let pk = user.pk;
        if accounts.needed.contains(&pk.to_string()) {
            match idp.unlock(user).await {
                Ok(()) => tracing::info!(idp_user = pk, "account unlocked"),
                Err(error) => failures.push(format!("{pk}: {error:#}")),
            }
        }
    }
    // The subject is the Authentik user id; other subjects belong to another IdP.
    for pk in accounts.to_lock().filter_map(|sub| sub.parse::<i64>().ok()) {
        match idp.lock(pk, admin_group).await {
            Ok(true) => tracing::info!(idp_user = pk, "account locked after move-out"),
            Ok(false) => {}
            Err(error) => failures.push(format!("{pk}: {error:#}")),
        }
    }
    anyhow::ensure!(
        failures.is_empty(),
        "locking accounts failed: {}",
        failures.join("; ")
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    type Membership = (bool, Option<Option<&'static str>>);

    #[test]
    fn an_account_is_locked_when_nothing_is_left_to_log_in_for() {
        let day = |d: &str| d.parse::<NaiveDate>().unwrap();
        let today = day("2026-11-26");
        let gone: Membership = (false, Some(Some("2026-11-26")));
        // (memberships as (admin, linked resident's exit), locked)
        let cases: [(&[Membership], bool); 8] = [
            (&[gone], true),
            (&[(true, Some(Some("2026-09-01")))], true),
            (&[(false, Some(Some("2026-11-27")))], false),
            (&[gone, (false, Some(None))], false),
            (&[gone, (true, None)], false),
            (&[gone, (false, None)], true),
            (&[(false, None)], false),
            (&[], false),
        ];
        for (memberships, locked) in cases {
            let mut accounts = Accounts::default();
            for (admin, exit) in memberships {
                accounts.add("7".into(), *admin, exit.map(|e| e.map(day)), today);
            }
            assert_eq!(accounts.to_lock().count() == 1, locked, "{memberships:?}");
        }
    }
}
