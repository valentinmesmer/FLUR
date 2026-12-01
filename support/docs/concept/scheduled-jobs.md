# Scheduled jobs

Design notes and inventory of background jobs. Code: `backend/crates/core/src/jobs/` (*implemented*, T09). Related: [scalability](scalability.md), [multi-tenancy](multi-tenancy.md).

## Mental model

```
tokio interval per job (every instance)
   └─► try_acquire_lease(job_name, ttl) ──no──► skip
                    │ yes
                    ▼
         for each tenant / instance:
             own transaction with tenant GUC (JobCtx::tenant_tx)
             error → log + continue
                    ▼
         release lease (or let it expire)
```

```sql
create table job_lease (
  job_name     text primary key,
  locked_until timestamptz not null,
  locked_by    text not null,          -- instance id
  last_run_at  timestamptz
);
-- acquire:
-- insert … on conflict (job_name) do update
--   set locked_until = now() + $ttl, locked_by = $me
--   where job_lease.locked_until < now()
-- returning job_name
```

## Rules

1. **J1** Every job is registered with name, interval and lease TTL (> expected run time); intervals configurable via `FLUR_JOB_<NAME>_INTERVAL`.
2. **J2** Jobs are idempotent: running twice or after a crash must not create duplicates (constraints + advisory locks).
3. **J3** Tenant data is only touched inside `JobCtx::tenant_tx(tenant_id)`.
4. **J4** Module jobs are declared via `Module::jobs()` and invoked per enabled instance by the core runner.
5. **J5** New jobs are added to the inventory below in the same change.

## Inventory

| Job | Interval | Owner | Effect |
|---|---|---|---|
| `audit.prune` | daily 03:30 UTC | core | delete audit events older than 12 months |
| `invitations.prune` | daily 03:45 UTC | core | delete invitations expired > 30 days |
| `accounts.lock` | every 5 min | core | lock or reactivate IdP accounts after move-outs ([identity](identity-and-onboarding.md#rules), I11) |
| `kiosk.prune_pairing` | hourly | core | clear expired pairing codes |

Status: `audit.prune` and `kiosk.prune_pairing` are *implemented* (T09). `invitations.prune` is *implemented* (`jobs/builtin.rs`), `accounts.lock` is *implemented* (`tenants/account_lock.rs`). Module jobs reach the runner through `ModuleJobDispatcher`; the instance enumeration behind it is provided with the instance tables (T12); `cleaning.ensure_periods` is implemented (T14). An interval override `FLUR_JOB_<NAME>_INTERVAL` (seconds, or `15m`, `2h`, `1d`) replaces the schedule with a fixed interval; a daily job without override runs at its fixed time.

## Source map

| Topic | Path |
|---|---|
| Runner, leases, schedules (*implemented*) | `backend/crates/core/src/jobs/mod.rs` |
| Core jobs (*implemented*) | `backend/crates/core/src/jobs/builtin.rs` |
| Module job interface (*implemented*) | `backend/crates/core/src/jobs/mod.rs` (`ModuleJobDispatcher`); module declaration in `backend/crates/module-api/src/jobs.rs` |
