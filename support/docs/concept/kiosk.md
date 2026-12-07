# Kiosk

Design notes for wall-mounted devices. Code: `backend/crates/core/src/auth/device.rs`, `backend/crates/core/src/kiosk/` (*implemented*), `frontend/app/kiosk/pair/` (*implemented*), kiosk shell and dashboard `frontend/app/kiosk/`, `frontend/components/kiosk/` (*implemented*, T23). Related: [roles-and-permissions](roles-and-permissions.md), [views](views.md), [design-system](design-system.md#kiosk).

## Mental model

```
created ──pair(code)──► paired ──revoke──► revoked
   │                       │
   └──code expires─────────┘ (stays "created", new code can be issued)
```

A kiosk is its own principal ([ADR-008](../arc42/09-architecture-decisions.md#adr-008--kiosk-as-device-principal)): bound to one tenant, shows the **tenant view**, never administers. It is an **actor equal to a user** ([actor principle](roles-and-permissions.md#the-actor-principle)): it may do everything a member may, for any resident. It differs only in the audit trail (kiosk id instead of user id) and in the context: it is nobody in particular, so modules ask "for whom?" where it matters.

## Table

```sql
create table kiosk_device (
  id                 uuid primary key default gen_random_uuid(),
  tenant_id          uuid not null references tenant on delete cascade,
  name               text not null,
  token_hash         bytea unique,
  pairing_code_hash  bytea unique,
  pairing_expires_at timestamptz,
  created_by         uuid not null references app_user,
  created_at         timestamptz not null default now(),
  paired_at          timestamptz,
  last_seen_at       timestamptz,
  revoked_at         timestamptz
);
```

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET/POST | `/api/v1/tenants/{t}/kiosk-devices` | Manage (POST returns `pairing_code` once) |
| POST | `/api/v1/tenants/{t}/kiosk-devices/{id}/pairing-code` | Manage (new code for an unpaired device) |
| DELETE | `/api/v1/tenants/{t}/kiosk-devices/{id}` | Manage (revoke) |
| POST | `/api/v1/kiosk/pair` | public, rate-limited 5/min/IP, `{code}` → `{device_token, tenant_slug}` |
| GET | `/api/v1/kiosk/me` | kiosk |

## Rules

1. **K1** Pairing code: 8 characters base32 without ambiguous characters, 10 min, single use; stored as hash.
2. **K2** Device token: 256-bit, returned once, stored as SHA-256; sent as `Authorization: Device <token>` by the BFF from the httpOnly cookie `flur_kiosk` (Secure, SameSite=Lax, 400 days).
3. **K3** `last_seen_at` is updated at most once per minute (Redis throttle key).
4. **K4** Revoked device or archived tenant → 401; the kiosk UI then shows the pairing page.
5. **K5** Actions from the kiosk need no identity prompt and no login; the audit records only the device (`actor_type = kiosk`, `actor_id` = kiosk id) and, where a resident is concerned, the subject (the chore belongs to resident X). Where a module needs a person that the object does not give (an absence: who is away?), it asks on the kiosk (`useActor().data.resident` is `null`).
6. **K6** The kiosk UI: full screen, no navigation to admin or personal areas, wake lock where available, daily reload at 04:00 tenant time, visible offline indicator, automatic reconnect.
7. **K7** The kiosk home screen is a **tile grid** (see [Kiosk home screen](#kiosk-home-screen-implemented)): modules offer widgets in sizes, the tenant admin arranges them, a tap opens the module full screen.

## Golden test cases

| # | Given | Expected |
|---|---|---|
| KI1 | Code used after 10 min | 400 `pairing_code_invalid` |
| KI2 | Code used twice | second call 400 |
| KI3 | Revoked device calls API | 401 |
| KI4 | Kiosk calls `Manage` endpoint | 403 |
| KI5 | Kiosk of tenant A calls tenant B | 404 |
| KI6 | 6 pairing attempts in a minute from one IP | 429 |

Device authentication (K2–K4, KI3–KI5) is *implemented*: `Authorization: Device <token>` is hashed (SHA-256) and looked up in `kiosk_device` joined with a non-archived `tenant`; unknown, revoked or archived → 401. `last_seen_at` is written at most once per minute with a database time check (`update … where last_seen_at <= now - 1 min`); a Redis throttle marker (`flur:throttle:kiosk_seen:{device_id}`, T09) decides first, the database check bounds the write; with Redis down the database check alone applies. The kiosk principal reaches only its own tenant (other tenants → 404) and gets 403 on `/me`. **Pairing and management (*implemented*, T17):**

* The four management routes are `Manage`; `GET /kiosk/me` is `Read` and answers kiosks only (users get 403). They are listed in the normal route inventory.
* `POST /kiosk/pair` is the only route reachable without credentials. It is declared with `CoreRouter::public_post` and listed in `routes::public_inventory()` instead of the authorized inventory (whose routes all answer 401 anonymously).
* K1: 8 characters from `23456789ABCDEFGHJKLMNPQRSTUVWXYZ` (40 bits), SHA-256 in `pairing_code_hash`, valid 10 minutes by the injected clock. Input is normalized (case, spaces, dashes). A new code replaces the old one and is refused for paired or revoked devices (`409 kiosk_not_pairable`). Unknown, expired, used, revoked and malformed codes all answer `400 pairing_code_invalid`.
* Pairing is one `UPDATE … WHERE code matches AND not expired AND not paired AND not revoked RETURNING`, so concurrent uses of one code pair exactly one device (KI2). The token is generated per pairing and stored as SHA-256 only (K2).
* KI6: 5 attempts per minute per client address (T09 limiter, scope `kiosk_pair`, counted before the code is looked at). The address is the **last** `X-Forwarded-For` entry, i.e. the one the nearest trusted proxy appended; the BFF sets it. Without the header all callers share one bucket (fails closed). On top, all callers together get 30 attempts per minute (same scope, key `all`), so a forged header cannot multiply the guesses. The backend must only be reachable through the BFF or a reverse proxy that appends the client address. The limiter fails open when Redis is down.
* Revoking sets `revoked_at`, drops an open code, writes `kiosk.device.revoked` and, after the commit, delivers `session.revoked` to that device's event streams only (`Envelope.target_kiosk`).
* Audit: `kiosk.device.created`, `kiosk.device.code_issued`, `kiosk.device.paired` (actor `kiosk`), `kiosk.device.revoked`.
* Tests: pairing code unit tests in `kiosk/code.rs`; frontend: `lib/kiosk/*.test.ts`.

## Kiosk dashboard (*implemented*, T23)

* **K6** The kiosk page `/kiosk` shows the tenant view of the `kiosk` layout: `GET /views/tenant/kiosk`, including its `kiosk` settings. The dashboard renderer draws it full screen in the normal type scale (the larger `data-scale="kiosk"` step made text too big and clipped content). `requireKiosk()` sends an unpaired device to `/kiosk/pair` before anything renders.
* **Theme:** `auto` is dark from `dark_from` up to `dark_to` in the tenant time zone; `light` and `dark` fix it. The theme is re-evaluated every 30 s and applied through the design system's `setTransientTheme`, which never writes storage. Nothing is applied before the settings are loaded. Defaults `22:00`–`06:00`; equal or malformed times stay light.
* **Reload:** once a day at 04:00 tenant time (`window.location.reload()`); the countdown is recomputed after each reload.
* **Wake lock:** where `navigator.wakeLock` exists, re-acquired when the tab becomes visible again. Without it the kiosk runs normally.
* **Connection:** a heartbeat on `GET /kiosk/me` every 10 s, the browser's online and offline events and the event stream's state decide. Offline shows a quiet notice above the last data; the next successful heartbeat clears it.
* **Credentials in a shared browser:** a browser can hold a user session and a kiosk device at once (an admin testing the kiosk). Requests from a kiosk page of this origin (`Referer` path `/kiosk` or below, same host as the request) always use the device and never read, refresh or clear the user session; every other request keeps the usual order (user session first, then the device). A missing or foreign `Referer` falls back to that order. Code: `fromKioskPage` and `resolveCredentials` in `frontend/lib/session/tokens.ts`, tests in `tokens.test.ts`.
* **Revocation:** `session.revoked` or a 401 from the BFF sends the device to pairing (K4).
* The tablet never writes the `flur-theme` key (ADR-022).

Golden cases (`frontend/components/kiosk/schedule.test.ts`, pure rules): auto theme at 21:59 light, 22:00 dark, 05:59 dark, 06:00 light (Europe/Berlin); fixed `light`/`dark` ignore the time; a window inside one day does not wrap; equal times stay light; the reload countdown from 03:59:50 is 10 s, and exactly 04:00 is a full day.


## Kiosk home screen (*implemented*)

The kiosk shows the tenant view as the home screen of a phone: widgets in sizes, a tap opens the app. Dashboard and kiosk use the same component (`HomeScreen`) and the same view document ([views](views.md)); there is no separate kiosk layout.

**Model.** A module lists the sizes it offers (`defineModule({ sizes, Tile, Widget })`) and provides one `Tile` component that describes its content (a key figure, a list of lines); the UI kit renders it per size. A tap on a tile opens the `Widget`; its only controls are line checkboxes ([TL17](tiles.md#rules)). Sizes, detail per size and rules: [tiles](tiles.md); how to write one: [module-development](module-development.md#tiles). Loading shows a skeleton; no data shows one muted sentence. The detail view is centered at reading width (`max-w-detail`).

**Grid.** 2 columns below 900 px, 4 columns from 900 px, fixed row height (token spacing `44`), `grid-auto-flow: dense` so small widgets fill gaps. Gap 16 px; touch target is the whole widget (≥ 56 px).

**Layout.** The tenant admin arranges widgets under *Admin → View*: the grid itself, with the widgets' real content, drag to reorder and a size picker per widget that offers only the module's sizes; "Widget hinzufügen" opens the gallery. Order = position.

**Behavior.**

* Widgets of disabled, unavailable or unknown instances are skipped but stay in the document (like V2). A size the module does not offer is shown in the smallest one it offers.
* Tap → the module's `Widget` below a large *Zurück* button. On the kiosk, after 60 s without touch the screen returns to the grid. A failing widget falls back to the generic tile (no retry button: a widget is a button).
* Grid and detail view use the same states as every data view: loading (skeleton grid), empty (one sentence), error, stale notice.

**Extending.** New size for a module = one more entry in its `sizes`; new size name: see [tiles](tiles.md) (`TILE_SIZES`, backend `Size`).

Golden cases (`frontend/components/view/view.test.tsx`, `size.test.tsx`, `components/kiosk/use-idle-reset.test.ts`): each widget appears in its size, wide ones span two columns; a tap opens the detail view and back returns; a size the module does not offer falls back; disabled/unknown widgets are skipped; the idle reset fires once after the idle time and touch restarts it.

## Source map

| Topic | Path |
|---|---|
| Device auth (*implemented*) | `backend/crates/core/src/auth/device.rs` |
| Table `kiosk_device` (*implemented*) | `backend/migrations/20261113100000_init.sql` |
| Device management, pairing, codes (*implemented*) | `backend/crates/core/src/kiosk/` |
| Pairing page, cookie handling (*implemented*) | `frontend/app/kiosk/pair/`, `frontend/lib/kiosk/` |
| Admin page for devices (*implemented*, T18) | `frontend/app/t/[slug]/admin/kiosks/`, `frontend/components/admin/` |
| Home screen, detail, idle reset (*implemented*) | `frontend/components/view/HomeScreen.tsx`, `frontend/components/kiosk/{TileBoundary.tsx,DefaultTile.tsx,use-idle-reset.ts}`, `frontend/app/kiosk/view/KioskView.tsx` |
| Tile renderer and sizes (*implemented*) | `frontend/components/ui/{tile.tsx,tile-sizes.ts}`, [tiles](tiles.md) |
| Kiosk shell and dashboard (*implemented*, T23) | `frontend/app/kiosk/{page,layout}.tsx`, `frontend/app/kiosk/view/`, `frontend/components/kiosk/` (schedule `schedule.ts`, hooks `use-*.ts`, shell `KioskShell.tsx`), tests `components/kiosk/schedule.test.ts` |
