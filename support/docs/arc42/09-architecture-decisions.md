# 9. Architecture decisions

ADR log for load-bearing decisions. Detailed rationale lives in the concept docs. New decisions are appended; superseded ones get the status *superseded by ADR-xxx* and stay in place.

| ID | Decision | Status |
|---|---|---|
| [ADR-001](#adr-001--two-deployables-rust-api-and-nextjs-bff) | Two deployables: Rust API and Next.js BFF | accepted |
| [ADR-002](#adr-002--postgresql-force-rls-for-tenant-isolation) | PostgreSQL FORCE RLS, transaction-local GUCs, no manual tenant filters | accepted |
| [ADR-003](#adr-003--oidc-idp-for-identity-memberships-in-flur) | OIDC IdP for identity; memberships and tenant roles in FLUR | accepted |
| [ADR-004](#adr-004--compiled-in-modules-with-instances) | Compiled-in modules with any number of instances | accepted |
| [ADR-005](#adr-005--configuration-as-typed-schema-yaml-only-in-the-frontend) | Configuration as typed schema; JSON in the API, YAML only in the frontend | accepted |
| [ADR-006](#adr-006--secrets-belong-to-one-instance) | Secrets belong to one module instance, encrypted and write-only | accepted |
| [ADR-007](#adr-007--role-model-with-actor-principle) | Four roles, actor principle (user = kiosk), one `authorize()` | accepted |
| [ADR-008](#adr-008--kiosk-as-device-principal) | Kiosk as device principal with pairing instead of an IdP account | accepted |
| [ADR-009](#adr-009--stateless-instances-redis-and-job-leases) | Stateless instances, Redis for shared state, job leases in Postgres | accepted |
| [ADR-010](#adr-010--realtime-via-sse-with-thin-events) | Realtime via SSE with thin events over Redis pub/sub | accepted |
| [ADR-011](#adr-011--nextjs-as-bff-no-tokens-in-the-browser) | Next.js as BFF, no tokens in the browser | accepted |
| [ADR-012](#adr-012--current-browsers-only-no-legacy-devices) | Current browsers only, no legacy devices | accepted |
| [ADR-013](#adr-013--license-mit) | License MIT | accepted (revised 2026-12-01) |
| [ADR-014](#adr-014--release-model-github-semantic-release-immutable-images) | GitHub, semantic release, immutable multi-arch images | accepted (simplified in MVP) |
| [ADR-015](#adr-015--own-design-system-on-tokens) | Own design system on tokens | accepted |
| [ADR-016](#adr-016--docs-and-tests-grow-with-every-step) | Docs and tests grow with every step | accepted |
| [ADR-017](#adr-017--flats-are-created-by-global-admins-only) | Flats are created by global admins only; joining by invitation | accepted |
| [ADR-018](#adr-018--residents-and-accounts-are-separate) | Residents and accounts are separate | accepted |
| [ADR-019](#adr-019--internationalized-ui-german-first) | Internationalized UI, German first; repository in English | accepted |
| [ADR-020](#adr-020--parallel-implementation-via-task-packages) | Parallel implementation via task packages with file ownership | obsolete (MVP cut) |
| [ADR-021](#adr-021--additive-extensions-of-the-frozen-contracts-in-wave-m3) | Additive extensions of the frozen contracts in wave M3 (sealed cache, panel collapse listener) | accepted |
| [ADR-022](#adr-022--additive-extensions-of-the-frozen-contracts-in-wave-m4) | Additive extensions of the frozen contracts in wave M4 (SDK tenant hooks, transient theme) | accepted |
| [ADR-023](#adr-023--modules-may-require-other-modules) | Modules may require other modules; the core mediates their reads | accepted |

---

## ADR-001 – Two deployables: Rust API and Next.js BFF

- **Context:** Domain logic, security and scaling belong in one place; the UI needs server rendering and secure session handling.
- **Decision:** One Rust binary (`backend`) as a modular monolith with core and compiled-in modules; one Next.js app (`frontend`) as UI and BFF. No further services.
- **Consequences:** Two images with a shared version. The API is not public; all clients go through the BFF. Modules have a backend part and a frontend part.

## ADR-002 – PostgreSQL FORCE RLS for tenant isolation

- **Context:** One shared database for all flats; a bug would be a data leak.
- **Decision:** All domain tables (core and modules) have `tenant_id` and FORCE RLS. Every transaction sets `app.tenant_id` (and `app.actor_id`) transaction-locally. Repository code does **not** additionally filter by `tenant_id`. The app connects with a role that owns nothing and has no `BYPASSRLS`; migrations run with a separate owner role.
- **Consequences:** New tables need a policy (migration lint). Platform tables (`tenant`, `app_user`, `membership`, …) intentionally have no RLS and are only reachable through the core. Transaction-local GUCs keep PgBouncer transaction mode possible. Details: [multi-tenancy](../concept/multi-tenancy.md).

## ADR-003 – OIDC IdP for identity, memberships in FLUR

- **Context:** No own password store; tenant admins must manage their flat without IdP admin rights; self-hosters use different IdPs.
- **Decision:** Generic OIDC (Authentik as reference). Only `sub`, email, name and the groups claim are used; membership in `OIDC_ADMIN_GROUP` makes a global admin. Memberships and tenant roles live in FLUR. FLUR creates no IdP accounts and handles no passwords; the one change it makes to an account is locking and reactivating it around a move-out (I11); registration is the IdP's job. For an invited person FLUR may request a single-use registration link from Authentik (`AUTHENTIK_API_TOKEN`: add invitations, view the flow, view and change users), so one FLUR link leads from registration to membership. In the reference setup the IdP is invite-only (Authentik enrollment flow behind an invitation stage, no public sign-up); access to a flat only via a FLUR invitation.
- **Consequences:** The only IdP-specific code is `tenants/idp.rs` (registration link, account lock); without a token, other IdPs work for existing accounts and nothing is locked there. The token can change any Authentik user; FLUR limits itself to accounts of moved-out residents and never touches superusers or platform admins. Tenant admins can thereby let new people register. An IdP account without an invitation only sees "no flat yet". Details: [identity-and-onboarding](../concept/identity-and-onboarding.md).

## ADR-004 – Compiled-in modules with instances

- **Context:** Many future modules, also from the community; the same feature is needed several times per flat with different configuration.
- **Decision:** A module type = one Rust crate under `backend/modules/<type>` + one frontend folder `frontend/modules/<type>`, each registered in a single list. Per tenant any number of **instances** with their own configuration and data. Modules depend only on `module-api`/`module-sdk` and never on each other; shared data lives in the core, reactions go through core hooks. Another data source is another module, not a provider switch.
- **Consequences:** New modules require a release (deliberately: safety and type safety over runtime extensibility). Self-hosters can leave modules out via `FLUR_ENABLED_MODULES`. Details: [module-system](../concept/module-system.md).

## ADR-005 – Configuration as typed schema, YAML only in the frontend

- **Context:** Configurations should be readable/editable as YAML and also offer a comfortable form. The widely used Rust crate `serde_yaml` is archived; successors are young.
- **Decision:** Every module configuration is a Rust struct (`serde` + `schemars`, `deny_unknown_fields`) from which the JSON Schema is generated. The API speaks JSON only; storage is `jsonb` with `config_version`. YAML is purely a presentation in the frontend (`yaml` library, Monaco with schema validation); YAML export is done by the frontend as well.
- **Consequences:** No YAML parser in the backend, a single exchange format, one schema for form, editor and validation. YAML comments are not stored. If the backend ever needs YAML (e.g. file provisioning), a new ADR decides. Details: [module-config](../concept/module-config.md).

## ADR-006 – Secrets belong to one instance

- **Context:** Integrations need credentials (e.g. Bring! password); configurations are displayed, exported and shared. A tenant-wide secret list made admins create a secret first and then reference its name from another place.
- **Decision:** Credentials live in an encrypted store (AEAD, key `SECRETS_KEY`) **per module instance**, write-only via the API. The module type declares the names it needs (`Module::SECRETS`); configurations never mention secrets. A new instance is created disabled with the default config; the admin then sets its secrets and config on the instance page and enables it.
- **Consequences:** Configurations are safe to show without any convention (no `*_secret` fields, no existence validation). There is no tenant-wide secret page and no secret shared between instances. Key rotation is a separate operational procedure. Details: [secrets](../concept/secrets.md).

## ADR-007 – Role model with actor principle

- **Context:** Four roles (global admin, tenant admin, user, kiosk); modules must not build their own permission logic. A first draft let users act only for themselves and the kiosk for everyone; in a flat that only produced "for whom?" questions and hurdles without protecting anything.
- **Decision:** Every endpoint declares an `Action` (`Read`, `Act`, `Manage`, `Platform`). A single function `authorize(principal, action)` decides. **User and kiosk are equal actors:** both may `Read` and `Act` for any resident; only `Manage` and `Platform` are role-bound. The kind of actor shows only in the audit trail (user id versus kiosk id) and in the context every module gets (`ctx.actor()`, `useActor()`): a user acts as their linked resident, a kiosk as nobody in particular, so modules ask "for whom?" only where the context does not answer.
- **Consequences:** Role tests are a table; modules stay free of role logic and of resident restrictions. Finer permissions would extend the `Action` model, not the modules. Details: [roles-and-permissions](../concept/roles-and-permissions.md).

## ADR-008 – Kiosk as device principal

- **Context:** A wall device must stay signed in permanently and be usable by everyone, without a password on the device.
- **Decision:** Kiosk devices are their own principal type, paired via a one-time code, authenticated by a device token (only the hash is stored), revocable by the tenant admin.
- **Consequences:** No refresh token expiry on the wall device, no IdP account per tablet. Details: [kiosk](../concept/kiosk.md).

## ADR-009 – Stateless instances, Redis and job leases

- **Context:** Hosted service with horizontal and vertical scaling.
- **Decision:** No process-local state that affects correctness. Shared state: PostgreSQL (data, job leases, advisory locks), Redis (cache, pub/sub, rate limits). Every scheduled job acquires a lease (`job_lease` table) before running and processes each tenant/instance in its own transaction. Redis is mandatory, also for self-hosting.
- **Consequences:** One operating model for every size. A Redis outage degrades cache and realtime (polling fallback), not correctness. Details: [scalability](../concept/scalability.md), [scheduled-jobs](../concept/scheduled-jobs.md).

## ADR-010 – Realtime via SSE with thin events

- **Context:** Kiosk and phones should see changes immediately; communication is server → client only.
- **Decision:** One SSE endpoint per tenant. After commit the backend publishes events via Redis pub/sub; every instance delivers to its own connections. Events contain only type and IDs; clients re-fetch affected data (normally authorized).
- **Consequences:** No WebSocket protocol, no topic ACLs. Polling stays as fallback. Details: [realtime](../concept/realtime.md).

## ADR-011 – Next.js as BFF, no tokens in the browser

- **Context:** Tokens in browser JavaScript are an XSS risk; a single origin simplifies CORS and CSRF.
- **Decision:** Auth.js keeps tokens in an encrypted httpOnly session. The browser calls `/api/backend/*`; the route handler adds `Authorization` and forwards. Runtime configuration via server-side ENV only.
- **Consequences:** Every API request passes through the BFF (small extra latency). Details: [frontend-architecture](../concept/frontend-architecture.md).

## ADR-012 – Current browsers only, no legacy devices

- **Context:** The predecessor's tablet runs iOS 12 and cannot execute current frameworks.
- **Decision:** FLUR supports the browsers supported by the frontend framework. Kiosk devices must be current. No polyfill or special frontends.
- **Consequences:** The old tablet gets replaced. Minimum requirements: a current browser.

## ADR-013 – License MIT

- **Context:** FLUR is a hobby project. It should attract as many contributors as possible and be usable by anyone, hosted or modified, without obligations. The first decision (AGPL-3.0-only) deterred contributors and companies for no benefit the maintainer needs; it was revised on 2026-11-26 to `MIT OR Apache-2.0` and simplified on 2026-12-01 to MIT alone, while the maintainer was still the only copyright holder. FLUR is an application, not a library embedded by GPLv2 projects, so a second licence brings no benefit.
- **Decision:** All code is licensed under MIT: one short, universally known licence, one `LICENSE` file, one SPDX identifier. Contributions under DCO (sign-off), no CLA; contributions are licensed the same way.
- **Consequences:** Anyone may host, modify or embed FLUR, also closed source. Dependencies must be permissive or MPL-2.0 (`cargo deny check` for Rust; frontend dependencies are reviewed when added, see AGENTS.md). The account menu still links the source code, as an invitation to contribute rather than an obligation. Migrations merged before 2026-12-01 keep their old `MIT OR Apache-2.0` header: sqlx checksums the whole file, and merged migrations are never edited.

## ADR-014 – Release model: GitHub, semantic release, immutable images

- **Context:** Self-hosters need reproducible versions and rollbacks.
- **Decision:** Repository on GitHub. Default branch `development` produces prereleases `vX.Y.Z-dev.N`; stable releases only via merge commit to `main`. Semantic release derives versions from Conventional Commits. Images are built only from release tags and pushed to GHCR.
- **MVP cut:** single-arch images, no SBOM and no immutable-tag check; the release runs inside `ci.yml` (jobs `release`, `release-image`).
- **Consequences:** Migrations must be backward-compatible with the previous version. Details: [07-deployment-view](07-deployment-view.md).

## ADR-015 – Own design system on tokens

- **Context:** FLUR should look plain, user-friendly and distinctive – not like a generic AI template. Community modules must not fragment the look.
- **Decision:** A design system with tokens (color, type, spacing, radii) as the single source, a small set of own components (`components/ui`, built on Radix primitives) and binding anti-slop rules. Modules use only these components and tokens.
- **Consequences:** More initial effort than a stock theme; component catalog with Vitest component and contrast tests. Details: [design-system](../concept/design-system.md).

## ADR-016 – Docs and tests grow with every step

- **Context:** Single maintainer, community contributions, AI-assisted development – knowledge has to live in the repository.
- **Decision:** Every step (task, feature, fix) ships code, backend and frontend tests and the related docs together. arc42 describes structure and decisions, concept docs describe domains and patterns; anything planned is marked *planned* and switched to *implemented* when built.
- **Consequences:** Pull requests without tests or doc updates are not merged. Details: [testing](../concept/testing.md).

## ADR-017 – Flats are created by global admins only

- **Context:** FLUR runs as a hosted service; abuse and sprawl should be avoided without slowing flats down.
- **Decision:** Only global admins create tenants and invite the first tenant admin. Tenant admins invite further members and assign roles on their own.
- **Consequences:** No self-service sign-up for flats or for IdP accounts (sign-up only by IdP invitation in the reference setup; adding it later extends this ADR). Details: [identity-and-onboarding](../concept/identity-and-onboarding.md).

## ADR-018 – Residents and accounts are separate

- **Context:** Normally every flatmate has an account, but there are residents without one (they act via the kiosk) and accounts without a resident (e.g. a landlord; tenant admins only, invited with `without_resident`).
- **Decision:** `resident` (domain person with period of residence) and `app_user` (login) are separate entities, linked via the membership (`membership.resident_id`, unique per tenant).
- **Consequences:** The subject of an action is a resident, not an account. Invitations can link a resident directly. Details: [residents](../concept/residents.md).

## ADR-019 – Internationalized UI, German first

- **Context:** FLUR is open source and should reach flats in other countries; the first users are German-speaking. A mixed-language repository makes contributing harder.
- **Decision:** Everything in the repository is English (code, docs, commits). All user-facing text comes from message catalogs (`next-intl`), core and every module ship their own. The backend returns stable codes, never display text. Formatting of dates and numbers uses `Intl` with the active locale. Enabled languages are configured via `FLUR_LOCALES`; v1 ships and enables `de` only. English catalogs are written as soon as a second language is enabled.
- **Consequences:** Hard-coded UI strings fail lint. Adding a language means adding catalog files and enabling it – no code change. Details: [frontend-architecture](../concept/frontend-architecture.md#i18n).

## ADR-020 – Parallel implementation via task packages

- **Context:** The implementation is carried out by several AI agents in parallel, coordinated by an orchestrating session and reviewed by the maintainer.
- **Decision:** Work was cut into task packages grouped in waves with owned paths; the orchestrator merged into `development`.
- **Status:** obsolete (MVP cut). The wave workflow is over and the task packages were removed; the history lives in git.

## ADR-021 – Additive extensions of the frozen contracts in wave M3

- **Context:** Two needs of wave M3 could not be met inside the frozen contracts: the Bring! module must cache its session token encrypted (rules BR1, CA4), and the dashboard grid must learn about the collapse toggles of widget panels without DOM listeners.
- **Decision:** (1) `flur-module-api::CacheStore` gets `set_sealed(tenant, key, value, ttl)` and `get_sealed(tenant, key)` with default implementations that store nothing, so existing implementors compile unchanged. `flur-core::cache::SealedCache` wraps the real cache and encrypts with the tenant secrets key (XChaCha20-Poly1305, associated data = tenant id + key); without a key nothing is cached. (2) `components/ui` `Panel` gets the optional prop `onCollapsedChange` and the context provider `PanelCollapseListener` for hosts that do not own the panel.
- **Consequences:** Both are additive and backwards compatible; no module or component had to change. Module OpenAPI documents are a convention, not a contract change: each module crate exposes `openapi()` and `flur-server` merges them under the instance mount point ([api-conventions](../concept/api-conventions.md#versioning--openapi)).

## ADR-022 – Additive extensions of the frozen contracts in wave M4

- **Context:** Module frontends (cleaning participants picker, calendar person selection, Bring! password) needed flat-level data the module SDK did not expose, and the kiosk theme schedule must not overwrite the tablet's stored `flur-theme`.
- **Decision:** (1) `@/module-sdk` gets `useResidents()` (residents living in the flat today: `id`, `displayName`, `nickname`, `initials`; `GET /tenants/{t}/residents?active_on=`), `useCurrentResident()` (the resident linked to the caller in this flat or `null`; a kiosk answers `/me` with 401 and counts as nobody, without a login redirect), `useIsTenantAdmin()` (offer-only: modules decide what to show, the API enforces) and `useTenantSecrets()` (secret names only, plus the link to the secrets page; `GET /tenants/{t}/secrets`, Manage). All sit on existing core endpoints; no new core route. (2) `components/ui` `ThemeProvider` gets `setTransientTheme(theme)`, which applies a theme without writing storage; the kiosk uses it. (3) Module routes grow additively: calendar `GET …/entries/{id}/completions` (Read, paged) and `resident_id: null` on `PATCH …/entries/{id}` (make an entry shared; absent keeps it); cleaning `PeriodView.can_manage`.
- **Update:** `useCurrentResident()` and `useIsTenantAdmin()` were replaced by `useActor()` (kind, linked resident, `isAdmin`) and `ModuleHost` gained `actorKind` with the actor principle ([ADR-007](#adr-007--role-model-with-actor-principle)); a kiosk is no longer detected by a 401 on `/me`.
- **Consequences:** Existing modules compile unchanged. (The e2e stand-in backend mentioned in the original decision was removed with the e2e suite in the MVP cut.)

## ADR-023 – Modules may require other modules

- **Context:** An evaluation module (`analytics`) needs the data of the cleaning plan and the calendar. Principle MS2 forbids modules calling or importing each other; reading their tables would couple the evaluation to their schemas.
- **Decision:** A module declares `Module::REQUIRES` (module types). The core mediates reads: `InstanceCtx::peer_get(type, "/path?query")` dispatches a `GET` in-process to the oldest enabled instance of the required type, in the caller's context (same tenant, principal and transaction; the peer authorizes its own route action). Only declared types are reachable, only `GET`. The contract between the two modules is the peer's documented JSON (its OpenAPI), so the peer is free to change its storage. The server refuses to start when a required type is not registered; the type list (`GET /module-types`) carries `requires` and the UI offers a module only once the flat has an instance of each required type; the module's own `validate` rejects an enabled config without them (`requires_<type>`).
- **Consequences:** Additive to the module contract (`REQUIRES` defaults to none; `TenantContext` gains an optional peer reader), no existing module changed except that `chores` publishes `GET /history` for evaluations. Modules still never import each other. Concept: [module-system](../concept/module-system.md#requiring-other-modules).
