# Audit log

Design notes for the audit trail. Code: `backend/crates/core/src/audit/` (*implemented*). Related: [roles-and-permissions](roles-and-permissions.md).

## Mental model

Every write action that passed `authorize()` records one event in the same transaction: who (actor), for whom (subject), what (action key), on which object. Values are not copied – the log answers "who did what when", not "what was the old value".

## Table

```sql
create table audit_event (
  id          bigint generated always as identity primary key,
  tenant_id   uuid references tenant on delete cascade,   -- null = platform event
  actor_type  text not null check (actor_type in ('user','kiosk','system')),
  actor_id    uuid,
  actor_role  text not null,          -- global_admin | tenant_admin | member | kiosk | system
  subject_id  uuid,                   -- resident, if person-related
  action      text not null,          -- '<area>.<entity>.<verb>', e.g. 'shopping.item.added'
  instance_id uuid,
  entity_id   uuid,
  created_at  timestamptz not null default now()
);
create index on audit_event (tenant_id, created_at desc);
```

## Rules

1. **A0** The actor is the only thing that tells a user and a kiosk apart ([actor principle](roles-and-permissions.md#the-actor-principle)): an account is recorded with its **user id** (`actor_type = user`), a kiosk only with its **kiosk device id** (`actor_type = kiosk`). Both may do the same things; the log answers who it was.
1. **A1** Recorded via `ctx.record_audit(AuditRecord)` / `InstanceCtx::audit(action, entity_id, subject)`; actor, role, tenant, instance and subject come from the context. The write happens in the request's transaction, so the event commits or rolls back with the change. The actor role of a global admin is always `global_admin`, even with a membership; kiosks are `actor_type = kiosk`, `actor_role = kiosk`.
2. **A2** Action keys are stable and documented in the owning concept doc.
3. **A3** No field values, no secrets, no free text in audit rows.
4. **A4** Retention: 12 months, deleted daily by job `audit.prune`.
5. **A5** Tenant admins read their tenant's log (`GET /api/v1/tenants/{t}/audit`, paginated); global admins read platform events (`GET /api/v1/admin/audit`).
6. **A6** (*implemented*) Rows keep ids only; both read endpoints resolve names on every read, so they show the current name and need no stored copy. `actor_name` is the account's display name (else its e-mail) or the kiosk device name of that flat; it is absent for the system and for records that no longer exist. In a flat's log a global admin stays anonymous: neither `actor_name` nor `actor_id` is returned. `subject_name` is the subject resident's display name, only if the actor is not linked to that resident. The UI shows the actor's name with the role below it (the role alone without a name) and "for <subject>" below the action.

Row-level security: tenant events are visible/writable only inside their tenant's transaction, platform events only without tenant context ([multi-tenancy](multi-tenancy.md#platform-tables-no-rls)). The application role cannot update audit rows. The table has a check on the action key format (`^[a-z0-9_]+\.[a-z0-9_]+\.[a-z0-9_]+$`). Platform events are written with `audit::write_event(conn, None, actor, &record)` on a connection without tenant context.

Tests: actor roles of the principals are unit tests in `backend/crates/core/src/audit/mod.rs`; the naming rules of A6 are unit tests in `backend/crates/core/src/tenants/audit.rs`, with an ignored database test for the joins and the flat boundary of kiosk names.

## Source map

| Topic | Path |
|---|---|
| Recorder, `write_event` (*implemented*) | `backend/crates/core/src/audit/mod.rs` |
| Table and policy | `backend/migrations/20261113100000_init.sql` |
| Read endpoints (`/tenants/{t}/audit`, `/admin/audit`) (*implemented*) | `backend/crates/core/src/tenants/audit.rs` |
| Prune job `audit.prune` (*implemented*) | `backend/crates/core/src/jobs/builtin.rs` |
| Admin pages (*implemented*, T18) | `frontend/app/t/[slug]/admin/audit/`, `frontend/app/admin/audit/` |
