# Concept documentation – FLUR

Design documents for load-bearing abstractions. They complement the structural [arc42](../arc42/00-index.md) documentation and are the binding reference for implementation: if code and concept doc disagree, one of them is wrong and gets fixed in the same change.

## Genre contract

Every concept doc contains:

1. **Design notes** opening: purpose, location in code, boundaries.
2. **Mental model**: state machine, table or short diagram.
3. **Core entities** or an inventory (types, tables, endpoints, jobs, events).
4. **Rules** (numbered where tests refer to them) and, for domain docs, **golden test cases**.
5. **Source map**: where the code lives (paths marked *planned* until implemented).
6. Cross-references to related concept docs.

Identifiers are written exactly as in code. No invented IdP or deployment behaviour – only what is in the repository or the operations docs.

---

## Platform & security

| Doc | Content |
|---|---|
| [Multi-tenancy](multi-tenancy.md) | Tenant context, FORCE RLS, GUCs, platform tables, global admin access |
| [Roles & permissions](roles-and-permissions.md) | Four roles, `Action`, actor principle (user = kiosk), `authorize()` |
| [Identity & onboarding](identity-and-onboarding.md) | OIDC, JIT users, tenant creation, invitations, IdP setup |
| [Kiosk](kiosk.md) | Device principal, pairing, device token, kiosk UI rules |
| [Secrets](secrets.md) | Encrypted per-instance store, declared by the module type |
| [Audit log](audit-log.md) | What is recorded, actor and subject, retention |
| [API conventions](api-conventions.md) | API surfaces, errors, pagination, IDs, OpenAPI |
| [Time handling](time-handling.md) | Tenant wall clock vs. instants, injected clock, DST |

## Core domain

| Doc | Content |
|---|---|
| [Residents](residents.md) | Occupancy, move-in/out, birthdays, link to accounts |
| [Module system](module-system.md) | Types, instances, backend and frontend contract, hooks, registry |
| [Module configuration](module-config.md) | Schema from Rust types, form + YAML editor, versioning, validation |
| [Views](views.md) | Tenant view, personal view, view document |
| [Module development](module-development.md) | Guide and checklist for writing a module |

## Modules

| Doc | Content |
|---|---|
| [mvg](module-mvg.md) | MVG departures |
| [transit](module-transit.md) | Departures outside Munich via Transitous |
| [weather](module-weather.md) | Weather, forecast and warnings from the DWD via Bright Sky |
| [shopping](module-shopping.md) | Shopping list of the flat: add, tick off, remove |
| [chores](module-chores.md) | Cleaning plan: rounds, rotation, catch-up |
| [calendar](module-calendar.md) | Flat calendar: todos, birthdays, absences; kinds chosen by the admin |
| [expenses](module-expenses.md) | Split shared costs: expenses, incomes, transfers, balances, statistics, settlement suggestions |
| [analytics](module-analytics.md) | Evaluations of the cleaning plan and the calendar; requires both, computes everything per request |

## Infrastructure

| Doc | Content |
|---|---|
| [Scalability](scalability.md) | Stateless instances, shared state, pools |
| [Realtime](realtime.md) | SSE, thin events, Redis fan-out |
| [Scheduled jobs](scheduled-jobs.md) | Job leases, inventory, per-tenant loops |
| [Caching](caching.md) | Redis as the only cache, keys, rate limits |
| [Observability](observability.md) | Logging, request correlation, health, metrics |

## Frontend & quality

| Doc | Content |
|---|---|
| [Brand](brand.md) | Identity ("Aushang"), principles, colour roles, marks, iconography, voice |
| [Design system](design-system.md) | Tokens, components, anti-slop rules, layout, kiosk rules |
| [Widget tiles](tiles.md) | Tile renderer, sizes and layouts, line fitting, `Tile` content contract |
| [Frontend architecture](frontend-architecture.md) | BFF, routes, data fetching, module SDK, i18n |
| [Testing](testing.md) | Test pyramid, required tests per change, tooling |
