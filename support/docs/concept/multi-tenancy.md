# Multi-tenancy

Design notes for tenant isolation end to end. Mistakes here are **data-leak class**, not UI bugs. Code: `backend/crates/core/src/tenancy/` (*implemented*). Related: [roles-and-permissions](roles-and-permissions.md), [api-conventions](api-conventions.md).

## Mental model

One shared PostgreSQL database, **FORCE RLS** on every domain table. The effective tenant is a request value written into transaction-local GUCs – no hand-written `tenant_id` filter in queries.

```
Authorization header ──► Principal (user | kiosk)
        │
Path /api/v1/tenants/{tenant_id}/… ──► TenantCtx::resolve
        │   user: membership(tenant_id, user_id) exists, or principal is global admin
        │   kiosk: device.tenant_id == tenant_id
        │   otherwise ──► 404 not_found
        ▼
authorize(principal, action)               (roles-and-permissions)
        ▼
ctx.tx().await  ──►  BEGIN
                     SELECT set_config('app.tenant_id', $1, true);
                     SELECT set_config('app.actor_id',  $2, true);
        ▼
FORCE RLS: tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
```

## Isolation layers

| Layer | Mechanism | Protects against |
|---|---|---|
| DB | FORCE RLS on `app.tenant_id` | Queries and writes seeing other tenants, even if code forgets |
| App | `TenantCtx` resolved from path + membership | Entering a tenant one does not belong to (→ 404) |
| Authz | `authorize()` | Doing something the role does not allow (→ 403) |

## Rules

1. **M1** Every domain table (core and modules) has `tenant_id uuid not null` and `ENABLE` + `FORCE ROW LEVEL SECURITY` with the policy below. Migration lint fails otherwise.
2. **M2** Repository code never adds `WHERE tenant_id = …`. Exception only where RLS cannot apply (platform tables, cross-tenant job enumeration), with a comment `// explicit tenant filter: <reason>`.
3. **M3** Domain tables are accessed only through `TenantCtx::tx()` (or `JobCtx::tenant_tx(tenant_id)` in jobs), which sets the GUCs. In tests, a statement inspector fails on queries against domain tables without `app.tenant_id`.
4. **M4** GUCs are transaction-local (`is_local = true`) so PgBouncer transaction mode works.
5. **M5** The application connects as `flur_app` (DML only, no ownership, no `BYPASSRLS`, not superuser). Migrations run as `flur_migrator`, the owner. Grants are re-applied after every migration run.
6. **M6** Composite foreign keys `(tenant_id, x_id) → x(tenant_id, id)` prevent references across tenants.
7. **M7** Unknown or foreign IDs return 404, never 403 – the existence of other tenants' data is not revealed.
8. **M8** The request transaction is one non-reentrant lock. A `TxGuard` (`ctx.tx().await?`) is a short, scoped borrow: never hold it across an `.await` on anything else from the context (residents, secrets, peers, hooks, audit, or a helper that calls `ctx.tx()` itself). Read services first, then take the guard in a tight block: `let x = { let mut conn = ctx.tx().await?; … };`. A second lock while a guard is alive fails at once with an internal error (`TenantTx::conn` uses `try_lock`) instead of waiting. Inside the block only the transaction's connection is used: anything that takes another pool connection or calls another service (`tenancy.today`, cache, secrets, IdP, HTTP) runs before or after it.

## Timeouts

A stuck request must end with an answer instead of hanging. Outermost first:

| Where | Limit | Result |
|---|---|---|
| BFF → backend (until the response headers arrive; streams are not cut) | 20 s | 504 `gateway_timeout` (problem JSON from the BFF) |
| Backend request (until the response starts; `backend/crates/server/src/app.rs`) | 15 s | 503 `request_timeout`; the dropped future drops the transaction, which rolls back |
| PostgreSQL `statement_timeout` (application pool, `backend/crates/server/src/main.rs`) | 10 s | statement cancelled, request fails with 500 |
| PostgreSQL `idle_in_transaction_session_timeout` | 20 s | the session is terminated |

Policy form:

```sql
alter table resident enable row level security;
alter table resident force row level security;
create policy tenant_isolation on resident
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);
```

## Platform tables (no RLS)

`app_user`, `tenant`, `membership`, `invitation`, `kiosk_device`, `platform_module_type`, `job_lease`. They are read before a tenant context exists (authentication, tenant resolution) and are only accessible via core repositories that filter explicitly. Every other table is a domain table.

`audit_event` has RLS with a two-sided policy: a tenant event (`tenant_id` set) is visible and writable only inside that tenant's transaction; a platform event (`tenant_id is null`) only on a connection **without** `app.tenant_id` (the admin path). A tenant-scoped request therefore can neither read nor forge platform events, and vice versa. `flur_app` may insert, select and delete audit rows (retention job) but not update them.

## Global admin access

A global admin without membership may enter any tenant (support). `TenantCtx` then binds the target tenant from the path as for a member; the request is audited with `actor_role = global_admin`. There is no cross-tenant read on domain tables; admin lists across tenants use platform tables only.

## Tests

There are no isolation tests over a live server and no migration lint ([testing](testing.md)). What exists: `backend/crates/module-api/tests/contract.rs` checks the RLS template, and the ignored database tests of the modules (`backend/modules/*/tests/database.rs`) run as an ordinary role, so FORCE RLS applies.

## Source map

| Topic | Path |
|---|---|
| Tenant context (`TenantCtx`), `JobCtx`, transaction helper | `backend/crates/core/src/tenancy/mod.rs` |
| Per-route scope (commit/rollback, authorization mark) | `backend/crates/core/src/tenancy/scope.rs` |
| Core migrations (tables, RLS, grants) | `backend/migrations/20261113100000_init.sql` |
| ~~Per-test database, statement inspector~~ (removed: MVP is unit-only, see [testing](testing.md)) | – |
| ~~Migration lint~~ (removed: MVP is unit-only) | – |
| Role bootstrap | `support/dev/postgres/init-roles.sh` |
| Route inventory source | `backend/crates/core/src/routes.rs` (`inventory()`), `backend/crates/core/src/authz/router.rs` |

See also: [roles-and-permissions](roles-and-permissions.md), [scheduled-jobs](scheduled-jobs.md), [testing](testing.md).
