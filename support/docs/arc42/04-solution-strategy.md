# 4. Solution strategy

FLUR consists of **two stateless deployables**: a Rust API with a small core and compiled-in modules, and a Next.js app that is both UI and backend-for-frontend (BFF). Shared state lives exclusively in PostgreSQL and Redis.

## Technology decisions

| Decision | Choice | Why | ADR |
|---|---|---|---|
| Backend | Rust, axum, sqlx, modular monolith | Performance, type safety down to configuration, one deployable | [001](09-architecture-decisions.md#adr-001--two-deployables-rust-api-and-nextjs-bff) |
| Frontend | Next.js as UI + BFF, Bun, Biome | Tokens stay server-side, single origin, runtime config via ENV | [011](09-architecture-decisions.md#adr-011--nextjs-as-bff-no-tokens-in-the-browser) |
| Isolation | PostgreSQL FORCE RLS + transaction-local GUCs | Defense in depth, no hand-written tenant filters | [002](09-architecture-decisions.md#adr-002--postgresql-force-rls-for-tenant-isolation) |
| AuthN | Generic OIDC (Authentik as reference) | No own password store, IdP replaceable | [003](09-architecture-decisions.md#adr-003--oidc-idp-for-identity-memberships-in-flur) |
| AuthZ | Four roles, actor principle, one `authorize()` | One place for all permission checks, modules included | [007](09-architecture-decisions.md#adr-007--role-model-with-actor-principle) |
| Extensibility | Compiled-in modules with instances and typed configuration | Extensible without a plugin runtime | [004](09-architecture-decisions.md#adr-004--compiled-in-modules-with-instances), [005](09-architecture-decisions.md#adr-005--configuration-as-typed-schema-yaml-only-in-the-frontend) |
| Scaling | Stateless instances, Redis for cache/pub-sub, job leases in Postgres | Horizontal and vertical scaling without special operation modes | [009](09-architecture-decisions.md#adr-009--stateless-instances-redis-and-job-leases) |
| Realtime | SSE with thin events via Redis pub/sub | Simpler than WebSockets; server → client is enough | [010](09-architecture-decisions.md#adr-010--realtime-via-sse-with-thin-events) |
| Design | Own token-based design system | Calm, distinctive, no generic look | [015](09-architecture-decisions.md#adr-015--own-design-system-on-tokens) |
| i18n | Message catalogs everywhere, German first | New languages without code changes | [019](09-architecture-decisions.md#adr-019--internationalized-ui-german-first) |

## Top-level decomposition

```
┌──────────────────────────────────────────────────────────────┐
│ frontend (Next.js)                                           │
│  /me  /t/[slug]  /t/[slug]/admin  /admin  /kiosk             │
│  BFF: /api/auth/*  /api/backend/*                            │
└──────────────────────────────┬───────────────────────────────┘
                               │ internal HTTP (+ SSE)
┌──────────────────────────────▼───────────────────────────────┐
│ backend (Rust)                                               │
│  server ─ core (auth, tenancy, authz, residents, instances,  │
│                 views, secrets, audit, events, jobs)         │
│        └ module-api ◄─ modules: chores, calendar, expenses,  │
│                                 bring, mvg, …               │
└───────────┬──────────────────────────┬───────────────────────┘
            ▼                          ▼
       PostgreSQL                Redis / Valkey
```

## Quality goals → strategy

| Quality goal | Strategy |
|---|---|
| Tenant isolation & security | FORCE RLS; tenant context from the path, checked against membership; `authorize()` as the only check; unit tests of the entry and permission rules |
| Extensibility | Module contract (`Module` trait, `defineModule`), core hooks instead of module-to-module calls, configuration schema derived from Rust types |
| Simplicity | One way per problem; no provider switches inside modules; YAML only as presentation; AGENTS.md and concept docs as binding patterns |
| Usability | Design system with tokens and anti-slop rules; kiosk and mobile layouts are mandatory targets for every widget |
| Operability & scaling | Stateless processes, Redis fan-out, job leases, container images, configuration via ENV only |

## Deliberate non-goals

- No microservices, no plugin runtime (WASM, dynamic loading).
- No authorization from JWT claims except the global admin group.
- No offline mode with sync queues; on connection loss the UI shows the last known state.
- No special frontends for legacy devices.
