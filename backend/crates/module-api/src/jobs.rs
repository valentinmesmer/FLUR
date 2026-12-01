// SPDX-License-Identifier: MIT

//! Scheduled jobs of a module (concept doc `scheduled-jobs`).
//!
//! A module declares jobs via `Module::jobs()`. The core runner invokes each
//! job once per enabled instance of the module, in its own transaction with the
//! tenant GUC set, and guards every run with a job lease so that only one
//! backend replica runs it at a time (J1–J4). Jobs must be idempotent (J2).

use std::future::Future;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Duration;

use crate::authz::BoxFuture;
use crate::context::InstanceCtx;
use crate::module::Module;

pub(crate) type JobFn<C> =
    dyn Fn(InstanceCtx<C>) -> BoxFuture<'static, anyhow::Result<()>> + Send + Sync;

/// Declaration of one scheduled job of module `M`.
pub struct JobSpec<M: Module> {
    pub(crate) name: &'static str,
    pub(crate) interval: Duration,
    pub(crate) lease_ttl: Duration,
    pub(crate) run: Arc<JobFn<M::Config>>,
    _module: PhantomData<fn() -> M>,
}

impl<M: Module> JobSpec<M> {
    /// Declares a job.
    ///
    /// * `name` – `<module type>.<job>` (e.g. `mvg.refresh_departures`); the
    ///   interval can be overridden with `FLUR_JOB_<NAME>_INTERVAL`;
    /// * `interval` – how often the job runs;
    /// * `lease_ttl` – lease duration; must exceed the expected run time;
    /// * `run` – the job body, called once per enabled instance.
    ///
    /// # Panics
    /// If `name` does not start with the module type followed by a dot.
    #[must_use]
    pub fn new<F, Fut>(name: &'static str, interval: Duration, lease_ttl: Duration, run: F) -> Self
    where
        F: Fn(InstanceCtx<M::Config>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = anyhow::Result<()>> + Send + 'static,
    {
        assert!(
            name.strip_prefix(M::TYPE)
                .is_some_and(|rest| rest.starts_with('.') && rest.len() > 1),
            "job name `{name}` must be `{}.<job>`",
            M::TYPE
        );
        Self {
            name,
            interval,
            lease_ttl,
            run: Arc::new(move |ctx| Box::pin(run(ctx))),
            _module: PhantomData,
        }
    }

    /// The job name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Run interval.
    #[must_use]
    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// Lease duration.
    #[must_use]
    pub fn lease_ttl(&self) -> Duration {
        self.lease_ttl
    }
}
