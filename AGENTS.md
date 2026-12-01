# AGENTS.md

FLUR: open-source, multi-tenant web app for shared flats. Rust API (`backend/`) + Next.js UI/BFF (`frontend/`). OIDC (reference IdP: Authentik). PostgreSQL with FORCE RLS. Redis-compatible store for cache, pub/sub and rate limits.

Before working on an area, read its concept doc: [`support/docs/concept/00-index.md`](support/docs/concept/00-index.md). Architecture and decisions: [`support/docs/arc42/`](support/docs/arc42/00-index.md).

## Commands

```bash
cd backend && cargo test -p <crate>          # targeted test
cd backend && cargo fmt && cargo clippy --all-targets -- -D warnings
cd backend && cargo run -p flur-server -- openapi > openapi.json
cd frontend && bun run lint                  # Biome + design lint + i18n lint
cd frontend && bun run test                  # Vitest
cd frontend && bun run gen:api               # TS types from backend/openapi.json
bun support/scripts/check-doc-paths.ts       # repo paths and Markdown links in all docs (--external: also http links)
bun test support/scripts/tests               # tests of the repository scripts
```

Full check, same as CI: `cd backend && cargo test --workspace` and `cd frontend && bun run lint && bun run test && bun run build`.

## Conventions

- Everything in the repository is English: code, identifiers, commits (Conventional Commits, `-s` sign-off), docs.
- User-facing text only via message catalogs; German (`de`) is the only shipped UI language for now. Never hard-code UI strings.
- One way to do things. Reuse the existing pattern; no second way, no workarounds. If blocked, stop and report.
- New source files carry the header `SPDX-License-Identifier: MIT`.

### Backend

- Domain tables use FORCE RLS. The tenant flows from the request context into the transaction-local GUC `app.tenant_id`. Never add `WHERE tenant_id = $1` by hand; access domain tables only through `TenantCtx::tx()` / `JobCtx::tenant_tx()`.
- Authorization goes through `authorize(principal, action)` only. Every route declares its `Action`; modules never check roles.
- API surfaces stay separate: `/api/v1/me` (self), `/api/v1/tenants/{tenant_id}/…` (tenant), `/api/v1/admin/…` (platform).
- Modules depend on `flur-module-api` only, never on `flur-core` or another module. Shared needs become core hooks.
- No process-local state that affects correctness; shared state lives in Postgres or Redis. Every scheduled job takes a job lease.
- Errors are RFC 7807 with a stable `code`; the API never returns display text.
- Pure domain logic has no IO, uses the injected `Clock` and is tested table-driven with the golden cases from its concept doc.
- Secrets never appear in configs, logs, audit rows or responses.

### Frontend

- Routes mirror the API surfaces: `/me`, `/t/[slug]/…`, `/t/[slug]/admin/…`, `/admin/…`, `/kiosk`. Keep `page.tsx` thin.
- The browser only talks to the BFF (`/api/backend/*`); tokens never reach client code.
- UI only from `components/ui/*` and design tokens – no ad-hoc colours, sizes, shadows. Read [`design-system.md`](support/docs/concept/design-system.md) (anti-slop rules are binding) before building UI.
- Module code imports only `@/module-sdk` and `@/components/ui`; module widgets fetch via `useInstanceQuery`.
- Every data view handles loading, empty, error and stale states.

## Done means

- Tests for the touched area exist and pass (backend `cargo test`, frontend Vitest; no e2e; see [`testing.md`](support/docs/concept/testing.md)).
- Security, tenant or permission change → covered by isolation/role tests.
- API, permission, config schema or lifecycle change → concept doc (and arc42 if structural) updated in the same change; *planned* switched to *implemented*.

## Boundaries

- Never push. Never commit on `development` or `main`.
- Ask (or report as blocker) before adding dependencies, or changing frozen contracts (`backend/crates/module-api`, `frontend/styles/tokens.css`, `frontend/components/ui`, `frontend/module-sdk`), CI or IdP setup.
- Never edit a migration that is already merged; add a new one.
- No secrets, no copyrighted or incompatibly licensed code. Vulnerabilities: [`SECURITY.md`](SECURITY.md).
