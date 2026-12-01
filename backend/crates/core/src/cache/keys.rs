// SPDX-License-Identifier: MIT

//! Redis key builders (concept doc `caching`, key table).
//!
//! Every builder includes the tenant or instance id where the value is not
//! public, so a key can never serve data of another tenant.

use flur_module_api::{InstanceId, KioskId, TenantId, UserId, cache_key};

/// Pub/sub channel that carries all realtime events between instances.
pub const EVENTS_CHANNEL: &str = "flur:events";

/// `flur:membership:{tenant_id}:{user_id}` (60 s, evicted on membership change).
#[must_use]
pub fn membership(tenant_id: TenantId, user_id: UserId) -> String {
    cache_key(&["membership", &tenant_id.to_string(), &user_id.to_string()])
}

/// `flur:instance:{instance_id}` (60 s, evicted on instance change).
#[must_use]
pub fn instance(instance_id: InstanceId) -> String {
    cache_key(&["instance", &instance_id.to_string()])
}

/// `flur:ratelimit:{scope}:{key}` (sliding window, Lua script).
#[must_use]
pub fn ratelimit(scope: &str, key: &str) -> String {
    cache_key(&["ratelimit", scope, key])
}

/// `flur:throttle:kiosk_seen:{device_id}` (60 s marker for `last_seen_at`).
#[must_use]
pub fn kiosk_seen(kiosk_id: KioskId) -> String {
    cache_key(&["throttle", "kiosk_seen", &kiosk_id.to_string()])
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn keys_follow_the_convention() {
        let tenant = TenantId::from(Uuid::nil());
        let user = UserId::from(Uuid::nil());
        assert_eq!(
            membership(tenant, user),
            "flur:membership:00000000-0000-0000-0000-000000000000:00000000-0000-0000-0000-000000000000"
        );
        assert_eq!(
            ratelimit("login", "1.2.3.4"),
            "flur:ratelimit:login:1.2.3.4"
        );
        assert!(kiosk_seen(KioskId::from(Uuid::nil())).starts_with("flur:throttle:kiosk_seen:"));
    }
}
