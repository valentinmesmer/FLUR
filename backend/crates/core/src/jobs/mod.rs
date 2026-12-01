// SPDX-License-Identifier: MIT

//! Scheduled jobs (concept doc `scheduled-jobs`; rules J1–J5, SC2).
//!
//! ```text
//! every instance: one loop per job
//!   sleep until due ─► try_acquire(job_lease) ──no──► skip (another instance runs it)
//!                              │ yes
//!                              ▼
//!   Platform jobs:  body(JobRun { tenant_id: None })
//!   PerTenant jobs: for each non-archived tenant:
//!                     body(JobRun { tenant_id: Some(t) })   errors logged, next tenant
//!                              ▼
//!   release lease, record last_run_at
//! ```
//!
//! The lease row (`job_lease`, platform table) is the only shared state. A run
//! is guarded twice: the lease excludes concurrent runs, and `last_run_at`
//! excludes a second run within the same schedule window (so instances whose
//! timers are offset do not repeat a run). A crashed holder releases the lease
//! by expiry. Jobs must be idempotent anyway (J2).
//!
//! Module jobs are declared by modules and reach the runner through
//! [`ModuleJobDispatcher`]; core jobs live in [`builtin`].

pub mod builtin;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Days, NaiveTime, Utc};
use flur_module_api::{BoxFuture, Clock, TenantId};
use sqlx::PgPool;
use tokio::sync::watch;

use crate::tenancy::JobCtx;

/// When a job runs (UTC).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    /// Immediately at start, then every interval.
    Every(Duration),
    /// Once a day at `hour:minute` UTC.
    DailyAt {
        /// Hour (0–23).
        hour: u32,
        /// Minute (0–59).
        minute: u32,
    },
}

impl Schedule {
    /// The first due time, given the current time.
    #[must_use]
    pub fn first_due(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        match self {
            Self::Every(_) => now,
            Self::DailyAt { .. } => self.next_after(now),
        }
    }

    /// The next due time after a run that started at `now`.
    #[must_use]
    pub fn next_due(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        match self {
            Self::Every(interval) => {
                now + chrono::Duration::from_std(*interval).unwrap_or_default()
            }
            Self::DailyAt { .. } => self.next_after(now),
        }
    }

    /// The first occurrence strictly after `now` (daily schedules).
    fn next_after(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        let Self::DailyAt { hour, minute } = *self else {
            return now;
        };
        let time = NaiveTime::from_hms_opt(hour, minute, 0).unwrap_or(NaiveTime::MIN);
        let today = now.date_naive().and_time(time).and_utc();
        if today > now {
            today
        } else {
            today.checked_add_days(Days::new(1)).unwrap_or(today)
        }
    }

    /// Minimum time between two runs by different instances (`last_run_at` guard).
    #[must_use]
    pub fn min_gap(&self) -> chrono::Duration {
        match self {
            Self::Every(interval) => {
                chrono::Duration::from_std(interval.mul_f64(0.75)).unwrap_or_default()
            }
            Self::DailyAt { .. } => chrono::Duration::hours(12),
        }
    }
}

/// Whether a job runs once for the platform or once per tenant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobScope {
    /// Runs once per schedule with `JobRun::tenant_id == None`. Tenant data is
    /// reached through `JobRun::jobs` inside the body.
    Platform,
    /// Runs once per non-archived tenant (rule J3: each run in its own tenant transaction).
    PerTenant,
}

/// Declaration of one job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobDeclaration {
    /// `<area>.<job>`, e.g. `audit.prune`. Module jobs start with the module type.
    pub name: &'static str,
    /// When it runs; `FLUR_JOB_<NAME>_INTERVAL` replaces it with an interval.
    pub schedule: Schedule,
    /// Lease duration; must exceed the expected run time (J1).
    pub lease_ttl: Duration,
    /// Platform or per tenant.
    pub scope: JobScope,
}

/// What a job body receives for one run.
#[derive(Clone)]
pub struct JobRun {
    /// The application pool (platform tables only; tenant data goes through `jobs`).
    pub pool: PgPool,
    /// The tenant-transaction factory (rule J3).
    pub jobs: JobCtx,
    /// The tenant of a per-tenant run, `None` for platform runs.
    pub tenant_id: Option<TenantId>,
    /// The run's start time (from the injected clock).
    pub now: DateTime<Utc>,
}

/// A job body: called once per run (per tenant for [`JobScope::PerTenant`]).
pub type JobBody = Arc<dyn Fn(JobRun) -> BoxFuture<'static, anyhow::Result<()>> + Send + Sync>;

/// The bridge to the module jobs (interface used by the module tasks).
///
/// The server implements it on top of the module registry and the instance
/// tables: for every tenant it runs the job once for each enabled instance of
/// the declaring module, each in its own tenant transaction (J4).
#[async_trait]
pub trait ModuleJobDispatcher: Send + Sync {
    /// The jobs declared by the compiled-in modules (all `PerTenant`).
    fn declarations(&self) -> Vec<JobDeclaration>;

    /// Runs `job` for the enabled instances of its module in `tenant_id`.
    ///
    /// # Errors
    /// Failures of the tenant as a whole; per-instance failures are logged by the implementation.
    async fn run(&self, job: &str, tenant_id: TenantId, jobs: &JobCtx) -> anyhow::Result<()>;
}

/// Result of one [`JobRunner::run_once`] call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    /// Another instance holds the lease or ran the job within its window.
    Skipped,
    /// The job ran; `failed` counts bodies that returned an error.
    Ran {
        /// Number of failed runs (tenants for per-tenant jobs).
        failed: usize,
    },
}

struct Registered {
    declaration: JobDeclaration,
    body: JobBody,
}

/// Runs the registered jobs on every instance. Shared with the server.
pub struct JobRunner {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    owner: String,
    jobs: Vec<Registered>,
}

impl JobRunner {
    /// A runner. `owner` identifies this process in the lease (`locked_by`).
    #[must_use]
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, owner: impl Into<String>) -> Self {
        Self {
            pool,
            clock,
            owner: owner.into(),
            jobs: Vec::new(),
        }
    }

    /// Registers a job, applying the `FLUR_JOB_<NAME>_INTERVAL` override from the environment.
    ///
    /// # Errors
    /// An override that is not a duration (`900`, `15m`, `2h`, `1d`).
    pub fn register(&mut self, declaration: JobDeclaration, body: JobBody) -> anyhow::Result<()> {
        self.register_with(declaration, body, |key| std::env::var(key).ok())
    }

    /// [`register`](Self::register) with an explicit environment lookup.
    ///
    /// # Errors
    /// See [`register`](Self::register).
    pub fn register_with(
        &mut self,
        mut declaration: JobDeclaration,
        body: JobBody,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> anyhow::Result<()> {
        if let Some(interval) = interval_override(declaration.name, &lookup)? {
            declaration.schedule = Schedule::Every(interval);
        }
        assert!(
            self.jobs
                .iter()
                .all(|job| job.declaration.name != declaration.name),
            "job `{}` registered twice",
            declaration.name
        );
        self.jobs.push(Registered { declaration, body });
        Ok(())
    }

    /// Registers every job of a module dispatcher (all per tenant).
    ///
    /// # Errors
    /// See [`register`](Self::register).
    pub fn register_module_jobs(
        &mut self,
        dispatcher: Arc<dyn ModuleJobDispatcher>,
    ) -> anyhow::Result<()> {
        for declaration in dispatcher.declarations() {
            let name = declaration.name;
            let dispatcher = Arc::clone(&dispatcher);
            let body: JobBody = Arc::new(move |run: JobRun| {
                let dispatcher = Arc::clone(&dispatcher);
                Box::pin(async move {
                    let tenant_id = run
                        .tenant_id
                        .ok_or_else(|| anyhow::anyhow!("module job `{name}` needs a tenant"))?;
                    dispatcher.run(name, tenant_id, &run.jobs).await
                })
            });
            self.register(declaration, body)?;
        }
        Ok(())
    }

    /// The declarations of the registered jobs (after overrides).
    #[must_use]
    pub fn declarations(&self) -> Vec<JobDeclaration> {
        self.jobs
            .iter()
            .map(|job| job.declaration.clone())
            .collect()
    }

    /// Runs `name` once if this instance wins the lease.
    ///
    /// # Errors
    /// Database errors on the lease or the tenant listing. Failures of job
    /// bodies are counted in the outcome and logged, not returned.
    ///
    /// # Panics
    /// If `name` is not registered (a programming error).
    pub async fn run_once(&self, name: &str) -> anyhow::Result<RunOutcome> {
        let job = self
            .jobs
            .iter()
            .find(|job| job.declaration.name == name)
            .unwrap_or_else(|| panic!("job `{name}` is not registered"));
        let now = self.clock.now();
        if !self.try_acquire(&job.declaration, now).await? {
            return Ok(RunOutcome::Skipped);
        }
        let failed = self.execute(job, now).await;
        self.release(&job.declaration, now).await?;
        Ok(RunOutcome::Ran { failed })
    }

    async fn execute(&self, job: &Registered, now: DateTime<Utc>) -> usize {
        let jobs = JobCtx::new(self.pool.clone());
        let run = |tenant_id| JobRun {
            pool: self.pool.clone(),
            jobs: jobs.clone(),
            tenant_id,
            now,
        };
        match job.declaration.scope {
            JobScope::Platform => match (job.body)(run(None)).await {
                Ok(()) => 0,
                Err(error) => {
                    tracing::error!(job = job.declaration.name, error = %error, "job failed");
                    1
                }
            },
            JobScope::PerTenant => {
                let tenants = match tenant_ids(&self.pool).await {
                    Ok(tenants) => tenants,
                    Err(error) => {
                        tracing::error!(job = job.declaration.name, %error, "listing tenants failed");
                        return 1;
                    }
                };
                let mut failed = 0;
                for tenant_id in tenants {
                    if let Err(error) = (job.body)(run(Some(tenant_id))).await {
                        failed += 1;
                        tracing::error!(
                            job = job.declaration.name,
                            tenant = %tenant_id,
                            error = %error,
                            "job failed for tenant, continuing"
                        );
                    }
                }
                failed
            }
        }
    }

    /// Takes the lease unless it is held, or the job ran within its gap.
    async fn try_acquire(&self, job: &JobDeclaration, now: DateTime<Utc>) -> anyhow::Result<bool> {
        let ttl = chrono::Duration::from_std(job.lease_ttl)?;
        let gap_start = now - job.schedule.min_gap();
        let acquired: Option<String> = sqlx::query_scalar(
            "insert into job_lease (job_name, locked_until, locked_by) values ($1, $2, $3) \
             on conflict (job_name) do update \
             set locked_until = excluded.locked_until, locked_by = excluded.locked_by \
             where job_lease.locked_until < $4 \
               and (job_lease.last_run_at is null or job_lease.last_run_at <= $5) \
             returning job_name",
        )
        .bind(job.name)
        .bind(now + ttl)
        .bind(&self.owner)
        .bind(now)
        .bind(gap_start)
        .fetch_optional(&self.pool)
        .await?;
        Ok(acquired.is_some())
    }

    /// Releases the lease and records the run.
    async fn release(&self, job: &JobDeclaration, now: DateTime<Utc>) -> anyhow::Result<()> {
        sqlx::query(
            "update job_lease set locked_until = $3, last_run_at = $3 \
             where job_name = $1 and locked_by = $2",
        )
        .bind(job.name)
        .bind(&self.owner)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Runs every registered job on its schedule until `shutdown` is set.
    /// Spawn it as a task; lease conflicts make concurrent instances safe.
    pub async fn run(self: Arc<Self>, shutdown: watch::Receiver<bool>) {
        let mut loops = Vec::new();
        for job in &self.jobs {
            let runner = Arc::clone(&self);
            let name = job.declaration.name;
            let shutdown = shutdown.clone();
            loops.push(tokio::spawn(async move {
                runner.job_loop(name, shutdown).await;
            }));
        }
        for handle in loops {
            let _ = handle.await;
        }
    }

    async fn job_loop(self: Arc<Self>, name: &'static str, mut shutdown: watch::Receiver<bool>) {
        let Some(schedule) = self
            .jobs
            .iter()
            .find(|job| job.declaration.name == name)
            .map(|job| job.declaration.schedule)
        else {
            return;
        };
        let mut due = schedule.first_due(self.clock.now());
        loop {
            if *shutdown.borrow() {
                return;
            }
            let wait = (due - self.clock.now()).to_std().unwrap_or(Duration::ZERO);
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        return;
                    }
                    continue;
                }
            }
            match self.run_once(name).await {
                Ok(RunOutcome::Ran { failed }) => {
                    tracing::info!(job = name, failed, "job run finished");
                }
                Ok(RunOutcome::Skipped) => {
                    tracing::debug!(job = name, "job skipped, another instance runs it");
                }
                Err(error) => tracing::error!(job = name, error = %error, "job run failed"),
            }
            due = schedule.next_due(self.clock.now());
        }
    }
}

/// Non-archived tenants, ordered by id.
///
/// # Errors
/// Database errors.
pub async fn tenant_ids(pool: &PgPool) -> Result<Vec<TenantId>, sqlx::Error> {
    // explicit tenant filter: platform table without RLS (listing tenants is not tenant data)
    sqlx::query_scalar("select id from tenant where archived_at is null order by id")
        .fetch_all(pool)
        .await
}

/// The environment variable that overrides a job's interval:
/// `audit.prune` → `FLUR_JOB_AUDIT_PRUNE_INTERVAL`.
#[must_use]
pub fn interval_env_key(job: &str) -> String {
    format!(
        "FLUR_JOB_{}_INTERVAL",
        job.to_ascii_uppercase().replace(['.', '-'], "_")
    )
}

/// Reads the interval override of `job`, if set.
///
/// # Errors
/// A value that is not a duration.
pub fn interval_override(
    job: &str,
    lookup: &impl Fn(&str) -> Option<String>,
) -> anyhow::Result<Option<Duration>> {
    let key = interval_env_key(job);
    match lookup(&key) {
        None => Ok(None),
        Some(raw) if raw.trim().is_empty() => Ok(None),
        Some(raw) => parse_duration(raw.trim()).map(Some).ok_or_else(|| {
            anyhow::anyhow!("{key} must be seconds or a duration like 15m, 2h, 1d (got `{raw}`)")
        }),
    }
}

/// Parses `900`, `30s`, `15m`, `2h` or `1d`.
#[must_use]
pub fn parse_duration(raw: &str) -> Option<Duration> {
    let (digits, factor) = match raw.chars().last()? {
        's' => (&raw[..raw.len() - 1], 1),
        'm' => (&raw[..raw.len() - 1], 60),
        'h' => (&raw[..raw.len() - 1], 3_600),
        'd' => (&raw[..raw.len() - 1], 86_400),
        c if c.is_ascii_digit() => (raw, 1),
        _ => return None,
    };
    let value: u64 = digits.parse().ok()?;
    if value == 0 {
        return None;
    }
    Some(Duration::from_secs(value.checked_mul(factor)?))
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn at(hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 12, hour, minute, 0).unwrap()
    }

    #[test]
    fn daily_schedule_picks_the_next_occurrence() {
        let daily = Schedule::DailyAt {
            hour: 3,
            minute: 30,
        };
        assert_eq!(daily.first_due(at(1, 0)), at(3, 30));
        assert_eq!(
            daily.first_due(at(4, 0)),
            at(3, 30) + chrono::Duration::days(1)
        );
        assert_eq!(
            daily.next_due(at(3, 30)),
            at(3, 30) + chrono::Duration::days(1)
        );
    }

    #[test]
    fn interval_schedule_runs_now_then_every_interval() {
        let hourly = Schedule::Every(Duration::from_secs(3600));
        assert_eq!(hourly.first_due(at(10, 0)), at(10, 0));
        assert_eq!(hourly.next_due(at(10, 0)), at(11, 0));
    }

    #[test]
    fn durations_parse() {
        assert_eq!(parse_duration("900"), Some(Duration::from_secs(900)));
        assert_eq!(parse_duration("15m"), Some(Duration::from_secs(900)));
        assert_eq!(parse_duration("2h"), Some(Duration::from_secs(7200)));
        assert_eq!(parse_duration("1d"), Some(Duration::from_secs(86_400)));
        assert_eq!(parse_duration("0"), None);
        assert_eq!(parse_duration("soon"), None);
        assert_eq!(parse_duration(""), None);
    }

    #[test]
    fn override_key_follows_the_convention() {
        assert_eq!(
            interval_env_key("audit.prune"),
            "FLUR_JOB_AUDIT_PRUNE_INTERVAL"
        );
        assert_eq!(
            interval_env_key("kiosk.prune_pairing"),
            "FLUR_JOB_KIOSK_PRUNE_PAIRING_INTERVAL"
        );
    }

    #[test]
    fn override_is_read_and_validated() {
        let set = |value: &'static str| {
            move |key: &str| (key == "FLUR_JOB_AUDIT_PRUNE_INTERVAL").then(|| value.to_owned())
        };
        assert_eq!(
            interval_override("audit.prune", &set("30m")).unwrap(),
            Some(Duration::from_secs(1800))
        );
        assert!(interval_override("audit.prune", &set("nope")).is_err());
        assert_eq!(
            interval_override("kiosk.prune_pairing", &set("30m")).unwrap(),
            None
        );
    }
}
