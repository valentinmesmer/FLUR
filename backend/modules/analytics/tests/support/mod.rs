// SPDX-License-Identifier: MIT

//! Stub services: residents, a recording of what the peers were asked, canned peer answers.

#![allow(dead_code, missing_docs)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{NaiveDate, TimeZone, Utc};
use flur_module_api::*;
use serde_json::{Value, json};
use uuid::Uuid;

pub fn mira() -> ResidentId {
    ResidentId::from(Uuid::from_u128(1))
}

pub fn alt() -> ResidentId {
    ResidentId::from(Uuid::from_u128(3))
}

pub fn tobi() -> ResidentId {
    ResidentId::from(Uuid::from_u128(2))
}

struct Stub {
    /// Module types the tenant has an instance of.
    present: Vec<&'static str>,
    asked: Mutex<Vec<String>>,
}

#[async_trait]
impl ResidentsReader for Stub {
    async fn list(&self) -> Result<Vec<ResidentSummary>, ApiError> {
        let resident = |id, name: &str, entry: (i32, u32, u32)| ResidentSummary {
            id,
            display_name: name.to_owned(),
            entry_date: NaiveDate::from_ymd_opt(entry.0, entry.1, entry.2).unwrap(),
            exit_date: None,
            birth_date: None,
        };
        Ok(vec![
            resident(mira(), "Mira", (2025, 1, 1)),
            resident(tobi(), "Tobi", (2026, 10, 1)),
            ResidentSummary {
                exit_date: NaiveDate::from_ymd_opt(2026, 10, 31),
                ..resident(alt(), "Alt", (2025, 1, 1))
            },
        ])
    }
    async fn active_on(&self, date: NaiveDate) -> Result<Vec<ResidentSummary>, ApiError> {
        Ok(self
            .list()
            .await?
            .into_iter()
            .filter(|r| r.entry_date <= date && r.exit_date.is_none_or(|exit| date < exit))
            .collect())
    }
    async fn get(&self, _: ResidentId) -> Result<Option<ResidentSummary>, ApiError> {
        Ok(None)
    }
}

#[async_trait]
impl SecretsReader for Stub {
    async fn get(&self, _: InstanceId, _: &str) -> Result<Option<SecretValue>, ApiError> {
        Ok(None)
    }
}

impl EventPublisher for Stub {
    fn publish(&self, _: DataChanged) {}
}

#[async_trait]
impl AuditRecorder for Stub {
    async fn record(&self, _: AuditRecord) -> Result<(), ApiError> {
        Ok(())
    }
}

#[async_trait]
impl CacheStore for Stub {
    async fn get(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
    async fn set(&self, _: &str, _: &[u8], _: Duration) {}
    async fn delete(&self, _: &str) {}
}

impl Authorizer for Stub {
    fn authorize(&self, _: &Principal, _: &Action) -> Result<(), AuthzError> {
        Ok(())
    }
}

#[async_trait]
impl PeerReader for Stub {
    async fn get(
        &self,
        _: &TenantContext,
        _: InstanceId,
        peer_type: &str,
        path: &str,
    ) -> Result<Option<Value>, ApiError> {
        self.asked
            .lock()
            .unwrap()
            .push(format!("{peer_type} {path}"));
        let (mira, tobi, alt) = (mira().to_string(), tobi().to_string(), alt().to_string());
        Ok(match peer_type {
            // One finished round (2.–8.11.): Mira did the kitchen at 14:30 UTC (15:30 local),
            // Tobi left the bath open.
            "chores" => Some(
                json!({ "today": "2026-11-21", "catch_up_days": 2, "items": [
                    { "task_key": "kitchen", "task_name": "Küche", "resident_id": mira,
                      "period_start": "2026-11-02", "last_day": "2026-11-08",
                      "done_on": "2026-11-03", "done_at": "2026-11-03T14:30:00Z" },
                    { "task_key": "bath", "task_name": "Bad", "resident_id": tobi,
                      "period_start": "2026-11-02", "last_day": "2026-11-08",
                      "done_on": null, "done_at": null },
                    // Somebody who moved out on 31.10. but is still in the stored round.
                    { "task_key": "attic", "task_name": "Zzz Dachboden", "resident_id": alt,
                      "period_start": "2026-11-02", "last_day": "2026-11-08",
                      "done_on": "2026-11-04", "done_at": "2026-11-04T08:00:00Z" },
                ]}),
            ),
            "calendar" => Some(json!({ "today": "2026-11-21", "kinds": [], "entries": [
                { "kind": "absence", "starts_on": "2026-11-02", "ends_on": "2026-11-08",
                  "resident_id": tobi },
                { "kind": "todo", "starts_on": "2026-11-03", "ends_on": "2026-11-03",
                  "resident_id": null },
            ]})),
            _ => None,
        })
    }

    async fn exists(&self, _: &TenantContext, peer_type: &str) -> Result<bool, ApiError> {
        Ok(self.present.contains(&peer_type))
    }
}

pub struct Setup {
    pub tenant: TenantContext,
    stub: Arc<Stub>,
}

impl Setup {
    /// What the module asked its peers, in order.
    pub fn asked(&self) -> Vec<String> {
        self.stub.asked.lock().unwrap().clone()
    }
}

/// A tenant context on 2026-11-21 (Europe/Berlin) whose tenant has instances of `present`.
pub fn setup(present: &[&'static str]) -> Setup {
    let stub = Arc::new(Stub {
        present: present.to_vec(),
        asked: Mutex::new(Vec::new()),
    });
    let tenant = TenantContext::new(TenantContextParts {
        tenant_id: TenantId::new(),
        principal: Principal::User {
            user_id: UserId::new(),
            global_admin: false,
            role: Some(TenantRole::TenantAdmin),
            resident: None,
        },
        time_zone: TenantTz::parse("Europe/Berlin").unwrap(),
        clock: Arc::new(FakeClock::new(
            Utc.with_ymd_and_hms(2026, 11, 21, 10, 0, 0).unwrap(),
        )),
        tx: TenantTx::detached(),
        residents: stub.clone(),
        secrets: stub.clone(),
        events: stub.clone(),
        audit: stub.clone(),
        cache: stub.clone(),
        authorizer: stub.clone(),
    })
    .with_peers(stub.clone());
    Setup { tenant, stub }
}
