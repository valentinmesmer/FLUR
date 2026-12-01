// SPDX-License-Identifier: MIT

//! Module job dispatch (rule J4): implements the jobs area's
//! [`ModuleJobDispatcher`]. For every tenant the runner (which holds the job
//! lease) calls [`run`](ModuleJobDispatcher::run) with the job name; this runs
//! the job once for each enabled instance of the declaring module, each in its
//! own tenant transaction (rule J3), commits on success, rolls back on failure
//! and continues with the next instance.

use async_trait::async_trait;
use flur_module_api::{ApiError, Principal, TenantId, UserId};

use super::{Instances, store};
use crate::audit::AuditActor;
use crate::jobs::{JobDeclaration, JobScope, ModuleJobDispatcher, Schedule};
use crate::tenancy::JobCtx;

/// The principal of jobs: a user without any role, so nothing can be authorized
/// through it; audit rows of jobs are attributed to `system`.
fn job_principal() -> Principal {
    Principal::User {
        user_id: UserId::from_uuid(uuid::Uuid::nil()),
        global_admin: false,
        role: None,
        resident: None,
    }
}

#[async_trait]
impl ModuleJobDispatcher for Instances {
    fn declarations(&self) -> Vec<JobDeclaration> {
        self.registry
            .descriptors()
            .iter()
            .flat_map(|descriptor| descriptor.jobs())
            .map(|job| JobDeclaration {
                name: job.name(),
                schedule: Schedule::Every(job.interval()),
                lease_ttl: job.lease_ttl(),
                scope: JobScope::PerTenant,
            })
            .collect()
    }

    async fn run(&self, job_name: &str, tenant_id: TenantId, jobs: &JobCtx) -> anyhow::Result<()> {
        let (descriptor, job) = self
            .registry
            .descriptors()
            .iter()
            .find_map(|d| {
                d.jobs()
                    .iter()
                    .find(|j| j.name() == job_name)
                    .map(|j| (d, j))
            })
            .ok_or_else(|| anyhow::anyhow!("unknown module job `{job_name}`"))?;

        let timezone: String = sqlx::query_scalar("select timezone from tenant where id = $1")
            .bind(tenant_id)
            .fetch_one(&self.pool)
            .await?;
        let tz = Self::tenant_tz(&timezone, tenant_id).map_err(|e| anyhow::anyhow!("{e}"))?;

        let rows = {
            let tx = jobs
                .tenant_tx(tenant_id)
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let rows = {
                let mut conn = tx.conn().await.map_err(|e| anyhow::anyhow!("{e}"))?;
                store::enabled_of_types(&mut conn, &[descriptor.module_type().to_owned()]).await
            };
            let _ = tx.rollback().await; // read-only listing
            rows.map_err(|e: ApiError| anyhow::anyhow!("{e}"))?
        };

        for row in rows {
            let tx = jobs
                .tenant_tx(tenant_id)
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let context =
                self.factory
                    .build(tenant_id, job_principal(), tz, tx, AuditActor::System);
            let outcome = match self.env_for(descriptor, &row, &context.tenant) {
                Ok(env) => job.run(env).await.map_err(|e| format!("{e:#}")),
                Err(error) => Err(error.to_string()),
            };
            let outcome = match outcome {
                Ok(()) => self
                    .factory
                    .finish(&context, true)
                    .await
                    .map_err(|e| e.to_string()),
                Err(error) => {
                    let _ = self.factory.finish(&context, false).await;
                    Err(error)
                }
            };
            if let Err(error) = outcome {
                tracing::warn!(
                    %tenant_id, instance_id = %row.id, job = job_name, %error,
                    "module job failed"
                );
            }
        }
        Ok(())
    }
}
