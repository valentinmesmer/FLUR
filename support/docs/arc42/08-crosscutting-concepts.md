# 8. Cross-cutting concepts

Each concept has its own concept doc; this is the overview with the load-bearing rule.

| Concept | Core rule | Doc |
|---|---|---|
| Tenant isolation | FORCE RLS on all domain tables, transaction-local tenant GUC, no manual tenant filters | [multi-tenancy](../concept/multi-tenancy.md) |
| Roles & permissions | Four roles, actor principle (user = kiosk), single check `authorize()` | [roles-and-permissions](../concept/roles-and-permissions.md) |
| Identity & onboarding | OIDC, JIT users, flats created by global admins only, joining by invitation only | [identity-and-onboarding](../concept/identity-and-onboarding.md) |
| Kiosk | Device as its own principal, pairing code, device token | [kiosk](../concept/kiosk.md) |
| Module system | Type → instances, contract in `module-api`, modules don't know each other | [module-system](../concept/module-system.md) |
| Module configuration | Rust type → JSON Schema; JSON in the API; form + YAML in the frontend; secrets per instance, never in the config | [module-config](../concept/module-config.md), [secrets](../concept/secrets.md) |
| Views | Tenant view (kiosk layout, default) + personal views per device layout (phone, desktop) as copies | [views](../concept/views.md) |
| API conventions | Three API surfaces, RFC 7807, pagination, OpenAPI | [api-conventions](../concept/api-conventions.md) |
| Time | Tenant wall clock vs. UTC instant, injected clock | [time-handling](../concept/time-handling.md) |
| Realtime | SSE, thin events, Redis fan-out | [realtime](../concept/realtime.md) |
| Scalability | No process-local state that affects correctness | [scalability](../concept/scalability.md) |
| Jobs | Job lease per run, loop per tenant/instance with its own transaction | [scheduled-jobs](../concept/scheduled-jobs.md) |
| Caching | Redis as the only cache, keys include tenant/instance | [caching](../concept/caching.md) |
| Audit | Every write with actor and subject | [audit-log](../concept/audit-log.md) |
| Logging & operations | JSON logs with correlation, health/ready, metrics | [observability](../concept/observability.md) |
| Design system | Tokens, few components, anti-slop rules | [design-system](../concept/design-system.md) |
| Frontend architecture | BFF, routes mirror API surfaces, query + SSE invalidation, module SDK | [frontend-architecture](../concept/frontend-architecture.md) |
| i18n | All UI text from message catalogs; German first; backend returns codes, not text | [frontend-architecture](../concept/frontend-architecture.md#i18n) |
| Testing | Tests and docs grow with every step | [testing](../concept/testing.md) |
