// SPDX-License-Identifier: MIT

//! The real [`ModuleHooksDispatcher`] (concept doc `module-system`, "Hooks").
//!
//! The core never names a module type: it calls the dispatcher with the
//! request's [`TenantContext`], and the dispatcher runs the hook of every
//! *enabled instance* of every module that declares one.
//!
//! | Hook | Transaction | Failure |
//! |---|---|---|
//! | `residency_guard` | the caller's (the core's move-in transaction) | first rejection aborts the move-in |
//! | `on_resident_changed` | a fresh tenant transaction per instance, after the caller committed | logged, rolled back, others continue |

use async_trait::async_trait;
use flur_module_api::{ApiError, MoveInRequest, ResidentChange, TenantContext};

use crate::audit::AuditActor;
use crate::instances::{Instances, store};
use crate::tenancy::JobCtx;

/// Dispatches core hooks to module instances through the registry.
#[derive(Clone)]
pub struct RegistryHooksDispatcher {
    instances: Instances,
}

enum Event<'a> {
    Resident(&'a ResidentChange),
}

impl Event<'_> {
    fn name(&self) -> &'static str {
        match self {
            Self::Resident(_) => "on_resident_changed",
        }
    }
}

impl RegistryHooksDispatcher {
    /// Creates the dispatcher.
    #[must_use]
    pub fn new(instances: Instances) -> Self {
        Self { instances }
    }

    fn hook_types(&self) -> Vec<String> {
        self.instances
            .registry()
            .descriptors()
            .iter()
            .filter(|d| d.has_hooks())
            .map(|d| d.module_type().to_owned())
            .collect()
    }

    async fn after_commit(&self, ctx: &TenantContext, event: Event<'_>) {
        let types = self.hook_types();
        if types.is_empty() {
            return;
        }
        let tenant_id = ctx.tenant_id();
        let jobs = JobCtx::new(self.instances.pool.clone());
        let rows = match self.list_in_fresh_tx(&jobs, tenant_id, &types).await {
            Ok(rows) => rows,
            Err(error) => {
                tracing::warn!(%tenant_id, hook = event.name(), %error, "listing hook instances failed");
                return;
            }
        };
        for row in rows {
            let Some(descriptor) = self.instances.registry().get(&row.module_type) else {
                continue;
            };
            let tx = match jobs.tenant_tx(tenant_id).await {
                Ok(tx) => tx,
                Err(error) => {
                    tracing::warn!(%tenant_id, hook = event.name(), %error, "opening hook transaction failed");
                    continue;
                }
            };
            let context = self.instances.factory().build(
                tenant_id,
                ctx.principal().clone(),
                ctx.time_zone(),
                tx,
                AuditActor::from_principal(ctx.principal()),
            );
            let outcome = match self.instances.env_for(descriptor, &row, &context.tenant) {
                Ok(env) => match &event {
                    Event::Resident(change) => descriptor.on_resident_changed(&env, change).await,
                },
                Err(error) => Err(error),
            };
            let outcome = match outcome {
                Ok(()) => self.instances.factory().finish(&context, true).await,
                Err(error) => {
                    let _ = self.instances.factory().finish(&context, false).await;
                    Err(error)
                }
            };
            if let Err(error) = outcome {
                tracing::warn!(
                    %tenant_id, instance_id = %row.id, hook = event.name(), %error,
                    "module hook failed"
                );
            }
        }
    }

    async fn list_in_fresh_tx(
        &self,
        jobs: &JobCtx,
        tenant_id: flur_module_api::TenantId,
        types: &[String],
    ) -> Result<Vec<store::InstanceRow>, ApiError> {
        let tx = jobs.tenant_tx(tenant_id).await?;
        let rows = {
            let mut conn = tx.conn().await?;
            store::enabled_of_types(&mut conn, types).await
        };
        let _ = tx.rollback().await; // read-only listing
        rows
    }
}

#[async_trait]
impl flur_module_api::ModuleHooksDispatcher for RegistryHooksDispatcher {
    async fn residency_guard(
        &self,
        ctx: &TenantContext,
        request: &MoveInRequest,
    ) -> Result<(), ApiError> {
        let types = self.hook_types();
        if types.is_empty() {
            return Ok(());
        }
        let rows = {
            let mut conn = ctx.tx().await?;
            store::enabled_of_types(&mut conn, &types).await?
        };
        for row in rows {
            let Some(descriptor) = self.instances.registry().get(&row.module_type) else {
                continue;
            };
            let env = self.instances.env_for(descriptor, &row, ctx)?;
            descriptor.residency_guard(&env, request).await?;
        }
        Ok(())
    }

    async fn on_resident_changed(&self, ctx: &TenantContext, change: &ResidentChange) {
        self.after_commit(ctx, Event::Resident(change)).await;
    }
}
