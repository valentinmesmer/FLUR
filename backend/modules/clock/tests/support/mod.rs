// SPDX-License-Identifier: MIT

//! Stub services for building a `ValidationCtx` without the core.

#![allow(dead_code, missing_docs)]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{NaiveDate, TimeZone, Utc};
use flur_module_api::*;

struct Nothing;

#[async_trait]
impl ResidentsReader for Nothing {
    async fn list(&self) -> Result<Vec<ResidentSummary>, ApiError> {
        Ok(vec![])
    }
    async fn active_on(&self, _: NaiveDate) -> Result<Vec<ResidentSummary>, ApiError> {
        Ok(vec![])
    }
    async fn get(&self, _: ResidentId) -> Result<Option<ResidentSummary>, ApiError> {
        Ok(None)
    }
}

#[async_trait]
impl SecretsReader for Nothing {
    async fn get(&self, _: InstanceId, _: &str) -> Result<Option<SecretValue>, ApiError> {
        Ok(None)
    }
}

impl EventPublisher for Nothing {
    fn publish(&self, _: DataChanged) {}
}

#[async_trait]
impl AuditRecorder for Nothing {
    async fn record(&self, _: AuditRecord) -> Result<(), ApiError> {
        Ok(())
    }
}

#[async_trait]
impl CacheStore for Nothing {
    async fn get(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
    async fn set(&self, _: &str, _: &[u8], _: Duration) {}
    async fn delete(&self, _: &str) {}
}

impl Authorizer for Nothing {
    fn authorize(&self, _: &Principal, _: &Action) -> Result<(), AuthzError> {
        Ok(())
    }
}

/// A validation context for a tenant admin in `Europe/Berlin`.
pub fn validation_ctx() -> ValidationCtx {
    let nothing = Arc::new(Nothing);
    ValidationCtx::new(
        TenantContext::new(TenantContextParts {
            tenant_id: TenantId::new(),
            principal: Principal::User {
                user_id: UserId::new(),
                global_admin: false,
                role: Some(TenantRole::TenantAdmin),
                resident: None,
            },
            time_zone: TenantTz::parse("Europe/Berlin").unwrap(),
            clock: Arc::new(FakeClock::new(
                Utc.with_ymd_and_hms(2026, 11, 12, 8, 0, 0).unwrap(),
            )),
            tx: TenantTx::detached(),
            residents: nothing.clone(),
            secrets: nothing.clone(),
            events: nothing.clone(),
            audit: nothing.clone(),
            cache: nothing.clone(),
            authorizer: nothing,
        }),
        None,
    )
}
