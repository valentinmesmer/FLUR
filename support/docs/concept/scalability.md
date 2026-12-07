# Scalability

Design notes on how FLUR runs as one instance or many. Related: [realtime](realtime.md), [scheduled-jobs](scheduled-jobs.md), [caching](caching.md), [multi-tenancy](multi-tenancy.md), [ADR-009](../arc42/09-architecture-decisions.md#adr-009--stateless-instances-redis-and-job-leases).

## Mental model

Every backend and frontend instance is replaceable and holds no state that affects correctness. Shared state lives in PostgreSQL and Redis.

```
Client ─► LB ─► frontend 1..N ─► backend 1..N ─┬─► PostgreSQL (data, RLS, job leases, advisory locks)
                                               └─► Redis      (cache, pub/sub, rate limits, throttles)
```

The same model applies to a single-node self-hosting setup – there is no "single instance mode".

## Rules

1. **SC1** No process-local caches, maps or locks with domain content. Exceptions: connection-bound state (SSE connections), the JWKS cache (refetched on unknown `kid`, correctness-neutral) and compiled-in registries.
2. **SC2** Every scheduled job acquires a lease before running ([scheduled-jobs](scheduled-jobs.md)).
3. **SC3** Concurrency on the same domain object is handled by the database: unique and exclusion constraints, `pg_advisory_xact_lock(<key>)` for multi-row invariants (e.g. period generation per instance).
4. **SC4** Counters, rate limits and throttles live in Redis; on Redis failure rate limits fail open, caches behave as misses, realtime falls back to polling.
5. **SC5** No data seeding or backfilling at startup or in request paths (except idempotent upsert of module types).
6. **SC6** GUCs are transaction-local, so PgBouncer in transaction mode works; prepared statement caching follows PgBouncer ≥ 1.21 support.
7. **SC7** Every external call has a timeout (MVG/Transitous 5 s, JWKS 5 s, Redis 1 s).
8. **SC8** Graceful shutdown: stop accepting, close SSE streams with a retry hint, finish in-flight requests (30 s).

## Vertical scaling

tokio uses all cores; database pool `DATABASE_POOL_SIZE` (default 20) per instance. Sum over instances < Postgres `max_connections` (or the PgBouncer pool).

## Data growth

- Unbounded collections are paginated ([api-conventions](api-conventions.md#pagination)).
- Every foreign key column gets an index with leading `tenant_id`.
- Audit log is pruned after 12 months; module data is kept (small rows).

## Frontend

The frontend is stateless (`output: "standalone"`, Auth.js JWT session cookie, config via ENV). Realtime invalidations are debounced (500 ms) and reconnects use jittered backoff to avoid thundering herds after deploys.

## Source map

| Topic | Path |
|---|---|
| Pools, timeouts, shutdown (*implemented*) | `backend/crates/server/src/main.rs`, `backend/crates/server/src/app.rs` |
| Redis client, fail-open helpers, rate limits (*implemented*) | `backend/crates/core/src/cache/` |
| Job runner, leases, realtime hub (*implemented*) | `backend/crates/core/src/jobs/`, `backend/crates/core/src/events/` |
| Readiness with Redis check (*implemented*) | `backend/crates/server/src/health.rs` |
