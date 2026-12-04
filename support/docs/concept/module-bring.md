# Module: bring

Design notes for a Bring! shopping list. Code: `backend/modules/bring/` (config, client, routes, list cache and secret check *implemented*; token cache implemented), `frontend/modules/bring/` (widget, config form, catalog *implemented*).

## Mental model

One instance = one Bring! list of one Bring! account. The flat's list lives at Bring!; FLUR shows and edits it. Bring! has two lists per list UUID: `purchase` (to buy) and `recently` (bought).

## Configuration

```yaml
email: "flat@example.org"
list_uuid: "…"                      # picked in the form via helper
show_recently: false
```

The password is the instance secret `password` (set on the instance page, never in the config). Validation: `email` is plausible; `list_uuid` is a UUID.

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/instances/{id}/list` | Read |
| POST | `/instances/{id}/items` | `Act{None}` – `{name, specification: [..]}` |
| POST | `/instances/{id}/items/purchased` | `Act{None}` – `{name}` |
| POST | `/instances/{id}/items/restore` | `Act{None}` – `{name}` |
| PUT | `/instances/{id}/items/specification` | `Act{None}` – `{name, specification: [..]}` |
| POST | `/module-types/bring/helpers/lists` | Manage – `{instance_id, email}` → available lists (uses the instance's `password` secret) |

## Rules

1. **BR1** Login `POST https://api.getbring.com/rest/v2/bringauth` with email + decrypted password; access token cached in Redis (`bring:token:{tenant_id}:{sha256(email)}`, encrypted with the secrets key, TTL = `expires_in` − 60 s). *Implemented* with `CacheStore::set_sealed` (CA4); the key is `flur:bring:token:{tenant_id}:{sha256(lower-cased email)}`, the cached value is the session JSON. A write-back happens only after a login or re-login.
2. **BR2** On 401 from Bring!: re-login once, retry once. (Implemented in the client; with a fresh login a 401 is `bring_auth_failed` at once, so the re-login only happens with a cached session; golden case BG1 is covered through the routes.)
3. **BR3** Specifications are stored at Bring! as `", "`-joined string and exposed as array.
4. **BR4** Item names are compared case-insensitively. They travel in the request body, never in a path: a name may contain any character (spaces, `/`).
5. **BR5** Writes publish `instance.data_changed`; reads are cached 10 s (`bring:list:{instance_id}`).
6. **BR6** Wrong credentials → 502 with code `bring_auth_failed` (shown to admins with a hint to check the password).

## Widget

Alphabetical "to buy" list; tap an item → bought (optimistic, undo toast); "+" opens a dialog with name and specification tags; pencil edits specifications. Empty state: one sentence, one action.

**Tile** (home screen, display-only, [kiosk](kiosk.md#kiosk-home-screen-implemented); rules in [tiles](tiles.md)). All eight sizes. The to-buy items in the same alphabetical order as the detail view (`sortItems`, locale compare, base sensitivity):

| Tile content | Value |
|---|---|
| `figure` | number of items to buy, caption "Artikel zu kaufen"; `1x1` only |
| `summary` | "{n} Artikel" |
| `lines` | one per item: `primary` = name, `secondary` = specification joined with ", " |
| `facts`, `group` | none |
| `message` | unreachable: "Liste nicht erreichbar"; empty: "Nichts zu kaufen." (never a 0) |

## Golden test cases

| # | Given | Expected |
|---|---|---|
| BG1 | token expired (401) | one re-login, request succeeds |
| BG2 | wrong password | 502 `bring_auth_failed` |
| BG3 | `specification: ["1 kg", "organic"]` | sent as `"1 kg, organic"` |
| BG4 | list access while the `password` secret is not set | 409 `secret_missing` |
| BG5 | export of config | contains no password field |

## Source map

| Topic | Path |
|---|---|
| Config, BG5 (*implemented*) | `backend/modules/bring/src/config.rs` |
| Login, session, list and item operations, re-login on 401 BR2 (BG1), BR3 (BG3), BR4, BR6 (BG2) (*implemented*) | `backend/modules/bring/src/integration.rs` |
| `impl Module`, routes, list cache BR5, `secret_missing` (BG4) (*implemented*); token cache BR1 (*implemented*) | `backend/modules/bring/src/{lib,routes}.rs` |
| Widget with optimistic bought/undo, item and specification dialogs (*implemented*) | `frontend/modules/bring/{Widget.tsx,ItemDialogs.tsx,TagEditor.tsx}` |
| Tile, shared alphabetical sort `sortItems` (*implemented*) | `frontend/modules/bring/{Tile.tsx,items.ts}` |
| Config form with list picker (*implemented*) | `frontend/modules/bring/ConfigForm.tsx` |
| Widget and form tests (*implemented*) | `frontend/modules/bring/__tests__/bring.test.tsx` |
