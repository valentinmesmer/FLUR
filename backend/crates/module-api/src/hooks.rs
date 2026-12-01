// SPDX-License-Identifier: MIT

//! Core hooks (concept doc `module-system`, "Hooks").
//!
//! Modules never call each other (MS2). When a module must react to core data
//! (a move-in), it registers a hook; the core invokes it for every
//! enabled instance of the module.
//!
//! | Hook | When | Runs |
//! |---|---|---|
//! | `residency_guard` | before a move-in is accepted | inside the core's transaction; an `Err` aborts the move-in |
//! | `on_resident_changed` | after move-in/out | after commit; failures are logged, never propagated |
//!
//! Hooks receive the [`InstanceCtx`] of the instance they run for and an owned
//! copy of the event data.

use std::future::Future;
use std::sync::Arc;

use chrono::NaiveDate;

use crate::authz::BoxFuture;
use crate::context::InstanceCtx;
use crate::error::ApiError;
use crate::ids::ResidentId;
use crate::module::Module;

/// A move-in the core is about to accept; the input of `residency_guard`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveInRequest {
    /// The resident that would be created.
    pub resident_id: ResidentId,
    /// Their first day in the flat.
    pub entry_date: NaiveDate,
}

/// What happened to a resident.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResidentChangeKind {
    /// A resident moved in.
    MovedIn,
    /// A resident moved out.
    MovedOut,
}

/// A committed residency change; the input of `on_resident_changed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResidentChange {
    /// What happened.
    pub kind: ResidentChangeKind,
    /// The resident.
    pub resident_id: ResidentId,
    /// The day the change takes effect (entry day or exit day).
    pub effective_date: NaiveDate,
}

pub(crate) type GuardFn<C> =
    dyn Fn(InstanceCtx<C>, MoveInRequest) -> BoxFuture<'static, Result<(), ApiError>> + Send + Sync;
pub(crate) type ResidentFn<C> = dyn Fn(InstanceCtx<C>, ResidentChange) -> BoxFuture<'static, Result<(), ApiError>>
    + Send
    + Sync;

/// The hooks a module registers. Build with `Hooks::<Self>::default()` and the
/// builder methods; unset hooks are skipped.
///
/// ```ignore
/// fn hooks() -> Hooks<Self> {
///     Hooks::<Self>::default()
///         .residency_guard(|ctx, request| async move { check(&ctx, &request).await })
///         .on_resident_changed(|ctx, change| async move { resync(&ctx, &change).await })
/// }
/// ```
pub struct Hooks<M: Module> {
    pub(crate) residency_guard: Option<Arc<GuardFn<M::Config>>>,
    pub(crate) on_resident_changed: Option<Arc<ResidentFn<M::Config>>>,
}

impl<M: Module> Default for Hooks<M> {
    fn default() -> Self {
        Self {
            residency_guard: None,
            on_resident_changed: None,
        }
    }
}

impl<M: Module> Hooks<M> {
    /// Registers `residency_guard`: reject a move-in that breaks module rules.
    /// Return the module's own error (converted to [`ApiError`]) to reject.
    #[must_use]
    pub fn residency_guard<F, Fut>(mut self, hook: F) -> Self
    where
        F: Fn(InstanceCtx<M::Config>, MoveInRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), ApiError>> + Send + 'static,
    {
        self.residency_guard = Some(Arc::new(move |ctx, req| Box::pin(hook(ctx, req))));
        self
    }

    /// Registers `on_resident_changed`: react to move-in/out.
    #[must_use]
    pub fn on_resident_changed<F, Fut>(mut self, hook: F) -> Self
    where
        F: Fn(InstanceCtx<M::Config>, ResidentChange) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), ApiError>> + Send + 'static,
    {
        self.on_resident_changed = Some(Arc::new(move |ctx, change| Box::pin(hook(ctx, change))));
        self
    }

    /// `true` if no hook is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.residency_guard.is_none() && self.on_resident_changed.is_none()
    }
}
