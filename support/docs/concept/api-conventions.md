# API conventions

Design notes for the HTTP API contract. Code: `backend/crates/module-api/src/{error,http,validation}.rs`, `backend/crates/core/src/http/` (*implemented*). Related: [roles-and-permissions](roles-and-permissions.md), [frontend-architecture](frontend-architecture.md).

## API surfaces

The API has three surfaces, mirrored by frontend routes:

| Surface | Prefix | Who | Frontend |
|---|---|---|---|
| Self | `/api/v1/me`, `/api/v1/invitations/…`, `/api/v1/kiosk/…` | any principal | `/me`, `/invite`, `/kiosk` |
| Tenant | `/api/v1/tenants/{tenant_id}/…` | members, kiosk, global admin | `/t/[slug]/…`, `/t/[slug]/admin/…` |
| Platform | `/api/v1/admin/…` | global admin | `/admin/…` |

Module endpoints live under `/api/v1/tenants/{tenant_id}/instances/{instance_id}/…`; module config helpers under `/api/v1/tenants/{tenant_id}/module-types/{type}/helpers/…` (always `Manage`).

The frontend resolves `slug → tenant_id` via `/api/v1/me` (memberships contain both); the API itself only uses IDs.

## Format

| Topic | Rule |
|---|---|
| Body | JSON, `snake_case`, UTF-8 |
| IDs | UUID v4 strings |
| Calendar days | `YYYY-MM-DD` (tenant time zone) |
| Instants | RFC 3339 in UTC (`2026-11-12T08:00:00Z`) |
| Enums | lowercase `snake_case` strings |
| Nullability | absent optional fields are `null`, not omitted |
| Text | The API returns no display text; the frontend translates `code`s and enum values |

## Errors (RFC 7807)

```json
{
  "type": "about:blank",
  "title": "Conflict",
  "status": 409,
  "code": "last_tenant_admin",
  "detail": "The last administrator of the flat cannot be removed.",
  "meta": { "membership_id": "…" }
}
```

- `code` is stable and documented in the owning concept doc; `detail` is a developer message in English, never shown to users.
- Validation errors: `422 validation_failed`, `meta.errors = [{ "path": "tasks[2].key", "code": "duplicate" }]`.
- Core codes: `unauthenticated` (401), `forbidden` (403), `not_found` (404), `validation_failed` (422), `conflict` (409), `rate_limited` (429), `integration_unavailable` (502), `instance_disabled` (404), `module_type_disabled` (404). Secrets: `secret_in_use` (409), `secrets_unavailable` (503).
- Module codes are prefixed with the module type (`shopping_list_locked`); modules implement `ModuleError` (with `MODULE_TYPE`), which enforces the prefix.
- Unknown routes answer `404 not_found`, wrong methods `405 method_not_allowed`, both as problem JSON. Unexpected errors are `500 internal_error`; the cause is only logged.
- Malformed JSON bodies and queries are `422 validation_failed` with code `invalid_json` / `invalid_query` (`ApiJson`, `ApiQuery`).

## Pagination

Collections that grow without bound are paginated: `?page=1&page_size=50` (max 200) → `{ "items": [...], "page": 1, "page_size": 50, "total": 123 }`. Naturally bounded collections (instances, residents of a flat, tasks of a period) return plain arrays and are marked `#[bounded_list]` with a reason. Sorting and filtering are explicit query parameters per endpoint; the client never sorts or filters paginated data.

## Versioning & OpenAPI

- Prefix `/api/v1`; breaking changes need `/api/v2` for the affected surface (avoid).
- OpenAPI is generated from code (`utoipa`) at `/api/v1/openapi.json`; the frontend generates its types from it (`bun run gen:api`). CI fails if the committed snapshot differs from the generated spec.
- Every operation has a unique, descriptive `operationId` (`listMembers`, `adminListUsers`, `shoppingListItems`: module routes are prefixed with the module type); paged endpoints declare `page` and `page_size` (`params(PageParams)`), `GET /admin/users` also `q`. A test enforces both.
- Module routes are part of the same spec, so the frontend has one typed client: each module crate exposes `pub fn openapi()` (a `utoipa` document with paths relative to the instance mount point, config helpers under `/helpers/…`); `flur-server` merges them under `/api/v1/tenants/{tenant_id}/instances/{instance_id}/…` (helpers: `/module-types/{type}/helpers/…`), adds the path parameters and tags every operation with the module type.

## Operations endpoints

`GET /health` (liveness), `GET /ready` (database, Redis, migrations applied), `GET /metrics` (Prometheus, internal port).

## Source map

| Topic | Path |
|---|---|
| Error type, problem JSON (*implemented*) | `backend/crates/module-api/src/error.rs` |
| Validation errors, JSON paths (*implemented*) | `backend/crates/module-api/src/validation.rs` |
| Pagination, JSON/query extractors (*implemented*) | `backend/crates/module-api/src/http.rs` (modules need them; re-exported by `backend/crates/core/src/http/pagination.rs`) |
| Router fallbacks as problem JSON (*implemented*) | `backend/crates/core/src/http/problem.rs` |
| OpenAPI assembly (*implemented*) | `backend/crates/server/src/openapi.rs` |
| Snapshot (*implemented*) | `backend/openapi.json` (CI diffs it against the generated spec) |
| Health, ready (*implemented*) | `backend/crates/server/src/health.rs` |
| Generated TS types (*implemented*) | `frontend/lib/api/schema.d.ts` |
