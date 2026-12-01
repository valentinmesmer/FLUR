# 5. Building block view

> Status: *implemented* through milestone M4 (merged). Items that are not built yet are marked *planned*. Paths below are checked by `support/scripts/check-doc-paths.ts` (CI job `docs`).

## 5.1 Level 1 – system

| Building block | Responsibility | Technology |
|---|---|---|
| `backend/` | Domain logic, authorization, persistence, integrations, jobs, realtime source | Rust (axum, sqlx, tokio) |
| `frontend/` | UI for all roles, BFF (Auth.js sign-in, proxy to the API, SSE pass-through), module widgets and pages | Next.js (App Router), React, Bun |
| `support/` | Dev stack, Docker images, concept docs, repository tooling | Compose, Docker, Bun/TypeScript |
| `.github/workflows/` | CI and release (`ci.yml`) | GitHub Actions |
| PostgreSQL | Domain data, FORCE RLS, job leases, audit | PostgreSQL 17 |
| Redis / Valkey | Cache, pub/sub (realtime fan-out), rate limits | Valkey 8 |
| OIDC IdP | Identity; reference: Authentik (dev blueprint) | OIDC |

## 5.2 Level 2 – backend (Cargo workspace `backend/`)

```
backend/
├─ Cargo.toml                    # workspace: crates/* and modules/*
├─ deny.toml                     # cargo-deny policy (CI)
├─ openapi.json                  # generated OpenAPI snapshot (CI fails when it is stale)
├─ crates/
│  ├─ module-api/                # flur-module-api: the module contract (IDs, Principal, Action, Module trait, contexts, hooks, errors, Clock); sql/rls_template.sql
│  ├─ core/                      # flur-core: platform domain and HTTP surface (5.3)
│  ├─ server/                    # flur-server: binary (serve, migrate, openapi, rotate-secrets); config, app assembly, module registry, telemetry, health
│  (no test helper crate: MVP has unit tests only)
├─ modules/
│  ├─ clock/                     # flur-module-clock (reference module)
│  ├─ mvg/                       # flur-module-mvg
│  ├─ transit/                   # flur-module-transit
│  ├─ bring/                     # flur-module-bring
│  ├─ chores/                    # flur-module-chores
│  ├─ calendar/                  # flur-module-calendar
│  ├─ expenses/                  # flur-module-expenses
│  └─ analytics/                 # flur-module-analytics
└─ migrations/                   # core migrations (t04 identity, audit, grants; t10 invitations; t11 residents; t12 instances, secrets, views; instance secrets)
```

Dependency rules (checked by the `Cargo.toml` files; enforced by review):

```
server ──► core ──► module-api
server ──► modules/* ──► module-api
modules/* ─✗─► core, other modules/*
```

Normal dependencies of the modules are `flur-module-api` only. No test-only crate exists in the MVP (convention in [testing](../concept/testing.md)).

`module-api` owns the shared vocabulary. Core and modules are built against it, so a new module needs no change in core beyond the registry line in `backend/crates/server/src/modules.rs`.

## 5.3 Level 3 – core (`backend/crates/core/src/`)

| Component | Responsibility | Code | Concept doc |
|---|---|---|---|
| `auth` | OIDC/JWKS token verification, device tokens, JIT users, principal resolution, `/me` | `oidc.rs`, `token.rs`, `device.rs`, `users.rs`, `ctx.rs`, `me.rs` | [identity-and-onboarding](../concept/identity-and-onboarding.md), [kiosk](../concept/kiosk.md) |
| `tenancy` | `TenantCtx` from the path, membership check, transactions with the `app.tenant_id` GUC | `tenancy/` | [multi-tenancy](../concept/multi-tenancy.md) |
| `authz` | `authorize(principal, action)` | `authz/` | [roles-and-permissions](../concept/roles-and-permissions.md) |
| `tenants` | Tenants, memberships, invitations, tenant and platform admin APIs, audit read endpoints | `tenants/` (`invitations.rs`, `audit.rs`) | [identity-and-onboarding](../concept/identity-and-onboarding.md) |
| `residents` | Residents, move-in and move-out, occupancy, birthdays | `residents/` | [residents](../concept/residents.md) |
| `instances` | Module type enablement, module instances, config pipeline, module mounting, module jobs | `instances/` (`config.rs`, `mount.rs`, `store.rs`, `context.rs`, `jobs.rs`, `routes.rs`) | [module-system](../concept/module-system.md), [module-config](../concept/module-config.md) |
| `hooks` | Dispatcher for core hooks (`residency_guard`, `on_resident_changed`, ...) | `hooks/` | [module-system](../concept/module-system.md) |
| `views` | Tenant view and personal views, pure layout rules | `views/` (`domain.rs`) | [views](../concept/views.md) |
| `kiosk` | Kiosk devices, pairing codes, device tokens, kiosk routes | `kiosk/` (`pairing.rs`, `devices.rs`, `code.rs`) | [kiosk](../concept/kiosk.md) |
| `secrets` | Encrypted instance secrets (AEAD), key rotation; routes in `instances/secrets.rs` | `secrets/` (`crypto.rs`) | [secrets](../concept/secrets.md) |
| `audit` | Audit recorder (`write_event`) | `audit/` | [audit-log](../concept/audit-log.md) |
| `events` | After-commit events, Redis fan-out, hub, SSE endpoint | `events/` (`hub.rs`, `sse.rs`) | [realtime](../concept/realtime.md) |
| `jobs` | Job leases, periodic runs, built-in jobs (`audit.prune`) | `jobs/` (`builtin.rs`) | [scheduled-jobs](../concept/scheduled-jobs.md) |
| `cache` | Redis handle, key conventions, sliding-window rate limits, `NoCache` fallback | `cache/` (`keys.rs`, `ratelimit.rs`) | [caching](../concept/caching.md) |
| `http` | Error type (RFC 7807), pagination, OpenAPI helpers | `http/` | [api-conventions](../concept/api-conventions.md) |

`backend/crates/server/src/` assembles the application: `app.rs` (router), `state.rs` (shared services), `modules.rs` (module registry, five modules registered), `config.rs` (environment), `telemetry.rs` and `health.rs` (logging, `/health`, `/ready`, `/api/v1/admin/system`), `migrate.rs`, `openapi.rs`.

## 5.4 Level 2 – frontend (`frontend/`)

```
frontend/
├─ app/
│  ├─ (auth)/                    # sign-in and invitation pages
│  ├─ me/                        # tenant selection, profile (page.tsx, layout.tsx)
│  ├─ t/[slug]/                  # tenant home, module pages m/[instanceId], profile, personal view (view/)
│  ├─ t/[slug]/admin/            # tenant admin: general, members, modules, residents, kiosks, view, audit
│  ├─ admin/                     # platform admin: tenants, users, module types, audit, system
│  ├─ kiosk/                     # pair (form + submit route), view
│  ├─ dev/ui/                    # component catalog (development and visual tests only)
│  ├─ healthz/                   # frontend liveness route
│  └─ api/{auth,backend}/        # BFF: Auth.js handlers; proxy to the backend incl. SSE
├─ components/
│  ├─ ui/                        # design system (the only UI building blocks)
│  ├─ shell/                     # app shell, navigation, tenant context, query provider
│  ├─ view/                      # dashboard renderer, view editor, widget error boundary
│  ├─ config-editor/             # form and YAML editor for module instances
│  ├─ admin/  kiosk/  profile/   # admin screens, kiosk screens, personal view
├─ lib/                          # API client, query setup (query.ts), format.ts, i18n, realtime, session, kiosk session
├─ module-sdk/                   # the module SDK: define, hooks, context, helpers, request, tenant (frozen contract)
├─ modules/                      # registry.ts + bring/ calendar/ chores/ clock/ expenses/ mvg/ transit/ (widgets, pages, config forms)
├─ messages/de/                  # UI text catalogs (one file per area)
├─ styles/                       # tokens.css (single source of design tokens), fonts/
└─ scripts/                      # lint-design.ts, lint-i18n.ts (run by bun run lint)
```

Rules (enforced by Biome): `modules/*` imports only `@/module-sdk` and `@/components/ui`. The browser only talks to the BFF (`/api/backend/*`); tokens stay on the server.

## 5.5 Modules (level 2, both sides)

| Type | Purpose | Backend | Frontend | Concept doc |
|---|---|---|---|---|
| `clock` | Time and date (reference implementation of the module contract) | `backend/modules/clock/` | `frontend/modules/clock/` | [module-clock](../concept/module-clock.md) |
| `mvg` | Departures of one MVG stop | `backend/modules/mvg/` | `frontend/modules/mvg/` | [module-mvg](../concept/module-mvg.md) |
| `transit` | Departures of one stop outside Munich via Transitous | `backend/modules/transit/` | `frontend/modules/transit/` | [module-transit](../concept/module-transit.md) |
| `bring` | One Bring! shopping list | `backend/modules/bring/` | `frontend/modules/bring/` | [module-bring](../concept/module-bring.md) |
| `chores` | Cleaning plan with rounds, rotation and catch-up | `backend/modules/chores/` | `frontend/modules/chores/` | [module-chores](../concept/module-chores.md) |
| `calendar` | Flat calendar with todos, birthdays and absences; kinds set by the admin | `backend/modules/calendar/` | `frontend/modules/calendar/` | [module-calendar](../concept/module-calendar.md) |
| `expenses` | Splitting shared costs: expenses, incomes, transfers, balances, statistics, settlement suggestions | `backend/modules/expenses/` | `frontend/modules/expenses/` | [module-expenses](../concept/module-expenses.md) |
| `analytics` | Evaluations of the cleaning plan and the calendar; requires `chores` and `calendar` | `backend/modules/analytics/` | `frontend/modules/analytics/` | [module-analytics](../concept/module-analytics.md) |

