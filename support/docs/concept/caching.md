# Caching

Design notes for caching and other Redis usage. Code: `backend/crates/core/src/cache/` (*implemented*, T09). Related: [scalability](scalability.md).

## Mental model

Redis (or Valkey) is the only cache. Caches are optimizations: a miss or a Redis error must never change behaviour, only speed.

## Key conventions

`flur:<area>:<scope…>` – tenant- or instance-specific values always include the ID.

| Key | Content | TTL | Invalidation |
|---|---|---|---|
| `flur:membership:{tenant_id}:{user_id}` | role + resident of a membership | 60 s | on membership change |
| `flur:instance:{instance_id}` | instance row (type, enabled, migrated config) | 60 s | on instance change |
| `flur:mvg:{global_id}` | normalized departures | `refresh_seconds` fresh, +10 min stale grace | TTL only (public data) |
| `flur:transit:{stop_id}:{transport_types}` | normalized departures | `refresh_seconds` fresh, +10 min stale grace | TTL only (public data) |
| `flur:bring:token:{tenant_id}:{hash}` | encrypted access token | `expires_in − 60 s` | on 401 |
| `flur:bring:list:{instance_id}` | list contents | 10 s | on write |
| `flur:ratelimit:{scope}:{key}` | counter (sliding window, Lua) | window | – |
| `flur:throttle:kiosk_seen:{device_id}` | marker | 60 s | – |

## Rules

1. **CA1** Evictions run after commit, never before.
2. **CA2** Permission-relevant caches (`membership`) have short TTLs and are evicted on change.
3. **CA3** Null results are not cached.
4. **CA4** Values derived from secrets are encrypted with the secrets key before caching. Modules use `CacheStore::set_sealed` / `get_sealed` (*implemented*): XChaCha20-Poly1305 with the tenant secrets key and associated data tenant id + cache key (`core::cache::SealedCache`); the trait defaults store nothing, and without a configured key nothing is cached. Plain `set` must never carry such values.
5. **CA5** Redis errors are logged at `warn` and treated as cache misses; rate limits fail open.

## Frontend

TanStack Query with stale times per data class: static (module types) 10 min, configuration 60 s, live data 0 s + SSE invalidation, transit per `refresh_seconds`.

## Source map

| Topic | Path |
|---|---|
| Redis handle, throttle, `NoCache` (*implemented*) | `backend/crates/core/src/cache/mod.rs` |
| Key builders (*implemented*) | `backend/crates/core/src/cache/keys.rs` |
| Sliding-window rate limiter (*implemented*) | `backend/crates/core/src/cache/ratelimit.rs` |
| Kiosk `last_seen_at` throttle (*implemented*) | `backend/crates/core/src/auth/device.rs` |
| TanStack Query stale times (*implemented*) | `frontend/lib/query.ts` |
