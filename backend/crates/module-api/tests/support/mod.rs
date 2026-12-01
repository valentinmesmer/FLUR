// SPDX-License-Identifier: MIT

//! Stub services for tests of the contract crate.

#![allow(dead_code, missing_docs)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{NaiveDate, TimeZone, Utc};
use flur_module_api::*;

pub struct NoResidents;

#[async_trait]
impl ResidentsReader for NoResidents {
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

/// Secrets: only `token` is set.
pub struct OneSecret;

#[async_trait]
impl SecretsReader for OneSecret {
    async fn get(&self, _: InstanceId, name: &str) -> Result<Option<SecretValue>, ApiError> {
        Ok((name == "token").then(|| SecretValue::new("value")))
    }
}

#[derive(Default)]
pub struct RecordingEvents(pub Mutex<Vec<DataChanged>>);

impl EventPublisher for RecordingEvents {
    fn publish(&self, event: DataChanged) {
        self.0.lock().unwrap().push(event);
    }
}

#[derive(Default)]
pub struct RecordingAudit(pub Mutex<Vec<AuditRecord>>);

#[async_trait]
impl AuditRecorder for RecordingAudit {
    async fn record(&self, record: AuditRecord) -> Result<(), ApiError> {
        self.0.lock().unwrap().push(record);
        Ok(())
    }
}

pub struct NoCache;

#[async_trait]
impl CacheStore for NoCache {
    async fn get(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
    async fn set(&self, _: &str, _: &[u8], _: Duration) {}
    async fn delete(&self, _: &str) {}
}

/// Reference implementation of the permission matrix from the concept doc
/// (the real one lives in `flur-core`); good enough to exercise the router.
pub struct MatrixAuthorizer;

impl Authorizer for MatrixAuthorizer {
    fn authorize(&self, p: &Principal, a: &Action) -> Result<(), AuthzError> {
        use Action::*;
        use Principal::*;
        match (p, a) {
            (
                User {
                    global_admin: true, ..
                },
                _,
            ) => Ok(()),
            (_, Platform) => Err(AuthzError::Forbidden),
            (
                User {
                    role: Some(TenantRole::TenantAdmin),
                    ..
                },
                _,
            ) => Ok(()),
            (_, Manage) => Err(AuthzError::Forbidden),
            (_, Read | Act) => Ok(()),
        }
    }
}

pub fn member(resident: Option<ResidentId>) -> Principal {
    Principal::User {
        user_id: UserId::new(),
        global_admin: false,
        role: Some(TenantRole::Member),
        resident,
    }
}

pub fn tenant_admin() -> Principal {
    Principal::User {
        user_id: UserId::new(),
        global_admin: false,
        role: Some(TenantRole::TenantAdmin),
        resident: None,
    }
}

pub fn kiosk(tenant_id: TenantId) -> Principal {
    Principal::Kiosk {
        kiosk_id: KioskId::new(),
        tenant_id,
    }
}

pub struct Harness {
    pub tenant: TenantContext,
    pub events: Arc<RecordingEvents>,
    pub audit: Arc<RecordingAudit>,
}

pub fn harness(principal: Principal) -> Harness {
    let events = Arc::new(RecordingEvents::default());
    let audit = Arc::new(RecordingAudit::default());
    let tenant = TenantContext::new(TenantContextParts {
        tenant_id: TenantId::new(),
        principal,
        time_zone: TenantTz::parse("Europe/Berlin").unwrap(),
        clock: Arc::new(FakeClock::new(
            Utc.with_ymd_and_hms(2026, 11, 12, 8, 0, 0).unwrap(),
        )),
        tx: TenantTx::detached(),
        residents: Arc::new(NoResidents),
        secrets: Arc::new(OneSecret),
        events: events.clone(),
        audit: audit.clone(),
        cache: Arc::new(NoCache),
        authorizer: Arc::new(MatrixAuthorizer),
    });
    Harness {
        tenant,
        events,
        audit,
    }
}
