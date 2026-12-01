// SPDX-License-Identifier: MIT

//! Sliding-window rate limiter on Redis (concept doc `caching`, rule CA5;
//! key `flur:ratelimit:{scope}:{key}`).
//!
//! Each hit is a member of a sorted set scored by its time in milliseconds.
//! The Lua script removes members older than the window, admits the hit if
//! fewer than `limit` remain and otherwise reports when the oldest member
//! leaves the window. Check and insert happen atomically in Redis, so
//! concurrent instances share one count.
//!
//! Redis unavailable: the limiter **fails open** and admits the hit. A rate
//! limit protects against abuse; it must never block legitimate traffic
//! because a cache is down.

use std::sync::Arc;
use std::time::Duration;

use flur_module_api::Clock;
use uuid::Uuid;

use super::{Redis, keys};

/// Atomic check-and-add. `KEYS[1]` is the window set; `ARGV` is
/// `now_ms`, `window_ms`, `limit`, unique member.
/// Returns `{1, remaining}` when admitted, `{0, retry_after_ms}` otherwise.
const SLIDING_WINDOW: &str = r"
local now = tonumber(ARGV[1])
local window = tonumber(ARGV[2])
local limit = tonumber(ARGV[3])
redis.call('ZREMRANGEBYSCORE', KEYS[1], '-inf', now - window)
local count = redis.call('ZCARD', KEYS[1])
if count < limit then
  redis.call('ZADD', KEYS[1], now, ARGV[4])
  redis.call('PEXPIRE', KEYS[1], window)
  return {1, limit - count - 1}
end
local oldest = redis.call('ZRANGE', KEYS[1], 0, 0, 'WITHSCORES')
return {0, tonumber(oldest[2]) + window - now}
";

/// The outcome of one hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RateDecision {
    /// The hit is admitted; `remaining` further hits fit into the window.
    Allowed {
        /// Hits still admitted in the current window.
        remaining: u32,
    },
    /// The hit is rejected; retry after `retry_after`.
    Limited {
        /// Time until the oldest counted hit leaves the window.
        retry_after: Duration,
    },
}

impl RateDecision {
    /// `true` if the hit was admitted.
    #[must_use]
    pub fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed { .. })
    }
}

/// Counts hits per scope and key. Cheap to clone.
#[derive(Clone)]
pub struct RateLimiter {
    redis: Option<Redis>,
    clock: Arc<dyn Clock>,
    script: redis::Script,
}

impl RateLimiter {
    /// A limiter on `redis`; `None` (Redis not configured) admits everything.
    #[must_use]
    pub fn new(redis: Option<Redis>, clock: Arc<dyn Clock>) -> Self {
        Self {
            redis,
            clock,
            script: redis::Script::new(SLIDING_WINDOW),
        }
    }

    /// Counts one hit of `key` in `scope`, allowing `limit` hits per `window`.
    ///
    /// # Panics
    /// If `limit` is zero (a configuration bug).
    pub async fn hit(&self, scope: &str, key: &str, limit: u32, window: Duration) -> RateDecision {
        assert!(limit > 0, "rate limit must admit at least one hit");
        let open = RateDecision::Allowed { remaining: limit };
        let Some(redis) = &self.redis else {
            return open;
        };
        let now_ms = self.clock.now().timestamp_millis();
        let window_ms = i64::try_from(window.as_millis()).unwrap_or(i64::MAX).max(1);
        let args = [
            now_ms.to_string(),
            window_ms.to_string(),
            limit.to_string(),
            Uuid::new_v4().to_string(),
        ];
        let keys = [keys::ratelimit(scope, key)];
        let reply: Option<Vec<i64>> = redis.script(&self.script, &keys, &args).await;
        match reply.as_deref() {
            Some([1, remaining]) => RateDecision::Allowed {
                remaining: u32::try_from(*remaining).unwrap_or(0),
            },
            Some([0, retry_ms]) => RateDecision::Limited {
                retry_after: Duration::from_millis(u64::try_from(*retry_ms).unwrap_or(0)),
            },
            // Unavailable or unexpected reply: fail open.
            _ => open,
        }
    }
}
