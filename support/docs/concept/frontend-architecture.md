# Frontend architecture

Design notes for the Next.js app. Code: `frontend/` (foundation, tooling, i18n, design system, auth, BFF, API client, query setup and app shell *implemented*; module SDK, registry, config editor, view renderer/editor, realtime client *implemented*; part of the admin UIs *implemented*, see Implementation status). Related: [design-system](design-system.md), [api-conventions](api-conventions.md), [realtime](realtime.md), [ADR-011](../arc42/09-architecture-decisions.md#adr-011--nextjs-as-bff-no-tokens-in-the-browser).

## Mental model

```
Browser ──► Next.js
             ├─ server components / route handlers: read session (Auth.js) or kiosk cookie
             ├─ /api/backend/[...path]  ── adds Authorization ──► backend (internal)
             └─ client components: TanStack Query → /api/backend/* ; EventSource → /api/backend/v1/tenants/{t}/events
```

## Stack

Next.js (App Router, TypeScript strict), Bun, Biome, Auth.js (`next-auth` v5, generic OIDC provider), TanStack Query, `next-intl`, Tailwind v4 with FLUR tokens, Radix primitives, `openapi-typescript` + `openapi-fetch`, Monaco + `monaco-yaml`, `yaml`, `@rjsf/core`, `dnd-kit`, Vitest + Testing Library.

## Routes

| Route | Content | Access |
|---|---|---|
| `/` | redirect to last tenant, `/me` or login | – |
| `/me` | tenant selection, language, account | user |
| `/invite/[token]` | create account or sign in, then accept | public / user |
| `/t/[slug]` | dashboard (personal or tenant view) | member |
| `/t/[slug]/m/[instanceId]` | one module full page (its `Widget`; home tiles link here) | member |
| `/t/[slug]/profile` | own resident data and personal view | member |
| `/t/[slug]/admin/{general,members,residents,modules,modules/[id],view,kiosks,audit}` | tenant administration | tenant admin |
| `/admin/{tenants,users,module-types,system,audit}` | platform administration | global admin |
| `/kiosk` | pairing or kiosk view | kiosk |
| `/dev/ui` | component catalog | development and CI only |

`page.tsx` files stay thin: they resolve params and render a view component from `components/` or `modules/`.

## BFF

- `app/api/auth/[...nextauth]/route.ts` – Auth.js with refresh-token rotation in the `jwt` callback; session cookie httpOnly, Secure, SameSite=Lax.
- `app/api/backend/[...path]/route.ts` – forwards to `API_INTERNAL_URL`: method, query, body, `Content-Type`, `X-Request-Id`; adds `Authorization: Bearer <access_token>` or `Device <kiosk_token>`; streams responses (SSE). Only paths matching `^/v1/` are allowed. Writes require a matching `Origin` (CSRF).
- Refresh failure → 401 (the BFF also deletes the session cookie) → client redirects to login (kiosk → pairing).

Implementation notes:

- Two Auth.js instances share one config and cookie. The public one (`handlers`, `auth()`, `signIn`, `signOut`) never exposes tokens: its session has only user name and e-mail. The BFF uses a second, server-only instance (`serverAuth`) whose `jwt` callback rotates the refresh token and whose session carries the access token; the BFF calls its session endpoint internally and forwards the `Set-Cookie` headers only when a rotation happened. Server components (`auth()`) never rotate, because they cannot persist cookies; every backend call goes through the BFF.
- Concurrent requests with the same refresh token share one IdP request (single-flight), so rotating IdPs do not invalidate the session.
- The BFF maps `/api/backend/v1/…` to `API_INTERNAL_URL/api/v1/…`, rejects `.`/`..`/encoded slashes, forwards only an allow-list of headers (no cookies) and answers its own errors as problem JSON (`unauthenticated`, `forbidden`, `not_found`, `bad_gateway`, `gateway_timeout`). It waits at most 20 s for the backend's response headers (504 `gateway_timeout`; the backend itself answers 503 `request_timeout` after 15 s, see [multi-tenancy](multi-tenancy.md#timeouts)); a running SSE stream is never cut. The `Origin` of writes must equal the request host; a write without `Origin` is rejected.
- Kiosk: the `flur_kiosk` cookie becomes `Authorization: Device <token>` when no user session exists.
- The shell loads `/me` once (`useMe`, key `["me"]`); tenant pages resolve `slug → tenant` from its memberships (`useCurrentTenant`). Server components only check that a session exists. The last visited flat is remembered in the cookie `flur_last_tenant` (not sensitive) for the `/` redirect.
- The typed client's paths start with `/api/v1`; `bffFetch` rewrites them to the BFF's `/api/backend/v1`. `unwrap` turns problem JSON into `ApiError`; `useErrorMessage` translates its `code` via `errors.json` (unknown codes → `errors.unknown`).
- Source link (invitation to contribute, ADR-013): the account menu (`UserMenu`) links "Quellcode" to `SOURCE_CODE_URL` (`lib/project.ts`).
- Legal links: when the operator sets `FLUR_IMPRINT_URL` / `FLUR_PRIVACY_URL`, the account menu also links "Impressum" / "Datenschutz"; pages outside the shell (kiosk pairing, invitation) show them in `LegalFooter`. FLUR ships no legal text of its own: the operator hosts it.
- Stale times (`lib/query.ts`): static 10 min, config 60 s, live 0. 4xx answers are not retried; a 401 sends the user to `/sign-in` (the IdP).

## Data fetching

- One typed API client (`lib/api/client.ts`) generated from the backend OpenAPI.
- TanStack Query for all server state; query keys `[tenantId, area, …]` and for modules `[tenantId, "instance", instanceId, path]`.
- Mutations are optimistic where the UI benefits (completing chores, shopping items), with rollback toast.
- SSE events invalidate query keys ([realtime](realtime.md)); a fallback poll of 60 s runs per visible instance.
- Lists use server pagination; the client never sorts or filters paginated data.

## Module SDK (`frontend/module-sdk`)

| Export | Purpose |
|---|---|
| `defineModule(def)` | declares type, icon, `Widget`, optional `Page`, `ConfigForm`, messages |
| `useInstanceQuery(instance, path, opts)` | GET on `/tenants/{t}/instances/{id}{path}` with correct keys and invalidation |
| `useInstanceMutation(instance, path, opts)` | POST/PUT/PATCH/DELETE, invalidates the instance afterwards |
| `useModuleTranslations()` | translations scoped to the module catalog |
| `useFormat()` | date/time/number formatting in tenant time zone and active locale |
| `WidgetProps`, `PageProps`, `ConfigFormProps` | prop types |

Modules import only from `module-sdk` and `components/ui`.

## i18n

- **All user-facing text** comes from message catalogs via `next-intl`; hard-coded strings in JSX fail lint (Biome rule + `scripts/lint-i18n.ts`).
- Catalogs: core `frontend/messages/<locale>/<area>.json` (areas: `common`, `auth`, `dashboard`, `admin`, `platform`, `kiosk`, `errors`, …); modules `frontend/modules/<type>/messages/<locale>.json`, namespaced by module type.
- Locale resolution: `app_user.locale` → tenant `locale` → `Accept-Language` → first enabled locale. Kiosk uses the tenant locale.
- Enabled locales: `FLUR_LOCALES` (comma-separated, default `de`). v1 ships `de` only; the language switcher is hidden while only one locale is enabled.
- Backend errors arrive as `code`s and are translated from `errors.json` (`errors.last_tenant_admin`); module codes from the module catalog.
- Dates, times, numbers, plurals: `Intl` / ICU message format, never string concatenation.
- Keys are English, dot-separated, describing purpose (`shopping.widget.add`), not text.
- Adding a language = add catalog files for core and every module + enable in `FLUR_LOCALES`; a check reports missing keys against `de`.

## PWA

FLUR installs as an app on Android, iPhone, iPad and desktop (*implemented*). No service worker: Chrome has not required one for installation since version 108 (Android) and 112 (desktop), and an empty one only slows the app down; FLUR needs live data, not an offline cache.

| Part | Where | What |
|---|---|---|
| Manifest | `app/manifest.ts` → `/manifest.webmanifest` | `id`/`start_url`/`scope` `/` (leads to the last flat), `display: standalone`, name and description from `common.app`, `background_color` Papier, `theme_color` Blatt, icons 192, 512 and maskable 512 |
| Icons | `app/icon.svg` (favicon), `app/apple-icon.tsx` (180 px, full bleed), `app/icons/[file]/route.tsx` (manifest PNGs) | all rendered from the one monogram (`lib/brand/mark.ts`, [brand](brand.md#name-and-marks)) at build time with `next/og`; colours from `styles/brand.ts`, which a test keeps equal to `tokens.css` |
| Apple | root layout metadata | `appleWebApp` (capable, title "FLUR", status bar `default`), `apple-touch-icon`, no phone-number detection |
| System bar | root layout `viewport.themeColor` | the surface colour in light and dark, so the system bar continues the top bar |
| Install hint | `components/shell/install-hint.tsx` on the home screen | one card, decided on the device (`lib/pwa/install.ts`): with a browser install offer (`beforeinstallprompt`, Chrome, Edge, Samsung Internet) one "Installieren" button; on iPhone and iPad (no install API) one sentence "Teilen → Zum Home-Bildschirm"; nothing when running installed or elsewhere (Firefox). Dismissed per device (`localStorage`). The shell imports `lib/pwa/install-prompt.ts` so the one-time install offer is caught early. Not on the kiosk |

## Implementation status

| Part | Status |
|---|---|
| Next.js app, Bun scripts, Biome (incl. module import restriction), Vitest, Tailwind v4 install | *implemented* |
| i18n setup: `FLUR_LOCALES`, locale resolution (user → tenant → `Accept-Language` → first enabled; user/tenant sources join with auth), per-area catalogs, module catalog loader (importer supplied by the module registry), `useFormat`, `lint:i18n` | *implemented* |
| `/healthz` route | *implemented* |
| Design system: tokens, fonts, `components/ui`, `/dev/ui` catalog, design lint, visual tests (see [design-system](design-system.md)) | *implemented* |
| Auth (Auth.js, generic OIDC, refresh-token rotation), BFF proxy, typed API client, TanStack Query setup, app shell, `/me`, `/` redirect | *implemented* |
| Tenant admin UIs (general, members and invitations, residents, kiosks, audit); invitation accept page (`/invite/[token]`); platform UIs (tenants, users, module types, audit, system status) | *implemented* (T18) |
| Module SDK, registry, config editor, views, realtime client, clock | *implemented* |
| PWA: manifest, app icons from the one monogram, Apple metadata, theme colour, install hint | *implemented* |
| Operator legal links: `FLUR_IMPRINT_URL`, `FLUR_PRIVACY_URL` (`lib/legal.ts`, read on the server) in the account sheet (`components/shell/user-menu.tsx`) and below the kiosk pairing and invitation pages (`components/shell/legal-footer.tsx`); each link only when configured | *implemented* |

## Source map

| Topic | Path |
|---|---|
| Auth.js setup (public and server-only instance) | `frontend/lib/auth.ts` |
| Token rotation, credential resolution, session helpers | `frontend/lib/session/{refresh,tokens,server,redirect,actions,me,last-tenant}.ts` |
| BFF proxy | `frontend/app/api/backend/[...path]/route.ts`, helpers `frontend/lib/api/bff.ts` |
| API client, errors + generated types | `frontend/lib/api/` (`schema.d.ts` from `bun run gen:api`) |
| Query setup | `frontend/lib/query.ts` (realtime: `frontend/lib/realtime/`) |
| App shell, `/me` view | `frontend/components/shell/` |
| Sign-in, `/me`, `/t/[slug]` layout | `frontend/app/sign-in/`, `frontend/app/me/`, `frontend/app/t/[slug]/` |
| i18n setup | `frontend/lib/i18n/`, `frontend/messages/` |
| Formatting (`useFormat`) | `frontend/lib/format.ts` |
| PWA: manifest, icons, install hint | `frontend/app/manifest.ts`, `frontend/app/icon.svg`, `frontend/app/apple-icon.tsx`, `frontend/app/icons/[file]/route.tsx`, `frontend/lib/brand/`, `frontend/styles/brand.ts`, `frontend/lib/pwa/`, `frontend/components/shell/install-hint.tsx` |
| i18n lint | `frontend/scripts/lint-i18n.ts` |
| Tooling | `frontend/{package.json,biome.json,vitest.config.ts,next.config.ts}` |
| Health check | `frontend/app/healthz/` |
| Module SDK, registry | `frontend/module-sdk/`, `frontend/modules/registry.ts` |
