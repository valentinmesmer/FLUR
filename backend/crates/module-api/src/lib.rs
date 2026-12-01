// SPDX-License-Identifier: MIT

//! # flur-module-api
//!
//! The **frozen contract** between the FLUR core and its modules. Core and
//! modules are built in parallel against this crate; modules depend on it and
//! on nothing from the core (concept doc `module-system`).
//!
//! | Area | Items |
//! |---|---|
//! | Identity | [`TenantId`], [`UserId`], [`ResidentId`], [`InstanceId`], [`KioskId`] |
//! | Authorization | [`Principal`], [`Actor`], [`TenantRole`], [`Action`], [`Authorizer`] |
//! | Errors | [`ApiError`] (RFC 7807), [`ModuleError`], [`ValidationErrors`], [`JsonPath`] |
//! | Time | [`Clock`], [`SystemClock`], [`FakeClock`], [`TenantTz`] |
//! | Module | [`Module`], [`ModuleRouter`], [`ModuleRoutes`], [`HelperRouter`], [`JobSpec`], [`Hooks`] |
//! | Contexts | [`InstanceCtx`], [`ValidationCtx`], [`HelperCtx`], [`TenantContext`], [`TenantTx`] |
//! | Services | [`ResidentsReader`], [`SecretsReader`], [`EventPublisher`], [`AuditRecorder`], [`CacheStore`], [`ModuleHooksDispatcher`] |
//! | Registry | [`ModuleRegistry`], [`ModuleDescriptor`] |
//! | HTTP | [`ApiJson`], [`ApiQuery`], [`Page`], [`PageParams`] |
//!
//! Module tables use the template in `sql/rls_template.sql`
//! ([`RLS_TEMPLATE_SQL`]).

pub mod authz;
pub mod context;
pub mod error;
pub mod hooks;
pub mod http;
pub mod ids;
pub mod jobs;
pub mod module;
pub mod router;
pub mod services;
pub mod time;
pub mod validation;

#[doc(hidden)]
pub use module::doc_support;

pub use authz::{Action, Actor, AuthzError, BoxFuture, Principal, TenantRole};
pub use context::{
    HelperCtx, InstanceCtx, InstanceEnv, TenantContext, TenantContextParts, TenantTx, TxGuard,
    ValidationCtx,
};
pub use error::{ApiError, ModuleError, PROBLEM_CONTENT_TYPE, Problem, codes};
pub use hooks::{Hooks, MoveInRequest, ResidentChange, ResidentChangeKind};
pub use http::{ApiJson, ApiQuery, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE, Page, PageParams};
pub use ids::{InstanceId, KioskId, ResidentId, TenantId, UserId};
pub use jobs::JobSpec;
pub use module::{JobDescriptor, Module, ModuleDescriptor, ModuleRegistry};
pub use router::{HelperRouter, HelperRoutes, ModuleRouter, ModuleRoutes, RouteInfo};
pub use services::{
    AuditRecord, AuditRecorder, Authorizer, CacheStore, CacheStoreExt, DataChanged, EventPublisher,
    ModuleHooksDispatcher, PeerReader, ResidentSummary, ResidentsReader, SecretValue,
    SecretsReader, cache_key, is_valid_audit_action,
};
pub use time::{Clock, FakeClock, SystemClock, TenantTz, UnknownTimeZone};
pub use validation::{FieldError, JsonPath, ValidationErrors};

/// SQL template for module tables: `tenant_id`, composite FK to
/// `module_instance`, FORCE RLS and the tenant-isolation policy.
pub const RLS_TEMPLATE_SQL: &str = include_str!("../sql/rls_template.sql");
