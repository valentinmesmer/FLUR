# Secrets

Design notes for credentials used by modules. Code: `backend/crates/core/src/secrets/` (store) and `backend/crates/core/src/instances/secrets.rs` (routes), both *implemented*. Related: [module-config](module-config.md), [ADR-006](../arc42/09-architecture-decisions.md#adr-006--secrets-belong-to-one-instance).

## Mental model

```
Module type:    const SECRETS = ["password"]                         (declares the names)
Tenant admin ──PUT value──► instance_secret(instance, name, nonce, ciphertext)   (write-only)
Module code:    ctx.secret("password")  ──decrypt──► value (in memory only)
```

A secret belongs to **one module instance**, never to the tenant as a whole: there is no tenant-wide list. The module type declares which names an instance holds; the config never mentions them. Deleting an instance deletes its secrets.

## Table

```sql
create table instance_secret (
  tenant_id   uuid not null,
  instance_id uuid not null,
  name        text not null check (name ~ '^[a-z][a-z0-9_]{0,31}$'),
  nonce       bytea not null,
  ciphertext  bytea not null,
  updated_at  timestamptz not null default now(),
  primary key (instance_id, name),
  foreign key (tenant_id, instance_id) references module_instance (tenant_id, id) on delete cascade
);
-- FORCE RLS like every domain table
```

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/api/v1/tenants/{t}/instances/{id}/secrets` | Manage – every name the module declares: `{name, set, updated_at}` |
| PUT | `/api/v1/tenants/{t}/instances/{id}/secrets/{name}` | Manage – `{value}`; response never contains the value |
| DELETE | `/api/v1/tenants/{t}/instances/{id}/secrets/{name}` | Manage – 404 when the name is not declared or not set |

`PUT` answers `{name, set: true, updated_at}`; names the module does not declare answer `404`, values are 1 to 4096 bytes (`422`, path `value`). Without a configured `SECRETS_KEY` every write and read answers `503 secrets_unavailable`. Writes and deletes are audited as `secrets.secret.updated|deleted` with the instance (no name payload, no value). `GET /module-types` lists the declared names as `secrets`.

## Rules

1. **S1** Encryption: XChaCha20-Poly1305, key `SECRETS_KEY` (32 bytes base64), random 24-byte nonce per write, associated data = `tenant_id || instance_id/name`, so a ciphertext cannot move to another tenant, instance or name.
2. **S2** No API, log, audit payload, export or error message ever contains a secret value.
3. **S3** Secrets are declared by the module type (`Module::SECRETS`) and never appear in its config. A secret that is not set when the module needs it answers `409 secret_missing`.
4. **S4** Modules receive decrypted values only via `ctx.secret(name)`; values are not cached across requests except where a module caches derived tokens (e.g. Bring! access token) in Redis.
5. **S5** Key rotation: `flur-server rotate-secrets --from OLD --to NEW` (base64 keys; or `SECRETS_KEY_OLD` / `SECRETS_KEY_NEW` in the environment, which keeps them out of the process list) re-encrypts all rows of all tenants in **one transaction** (the tenant GUC is switched per tenant inside it); one row that does not decrypt with the old key aborts everything. Afterwards set `SECRETS_KEY` to the new key and restart. A malformed `SECRETS_KEY` stops `serve` at startup.

## Source map (*implemented*)

| Topic | Path |
|---|---|
| Store, reader, rotation | `backend/crates/core/src/secrets/mod.rs` |
| Crypto (S1) | `backend/crates/core/src/secrets/crypto.rs` |
| Routes | `backend/crates/core/src/instances/secrets.rs` |
| `Module::SECRETS`, `InstanceCtx::secret` | `backend/crates/module-api/src/{module,context}.rs` |
| Migration | `backend/migrations/20261113100000_init.sql` |
| Secrets panel of an instance | `frontend/components/config-editor/InstanceSecrets.tsx` |
