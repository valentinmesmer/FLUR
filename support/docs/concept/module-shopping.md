# Module: shopping

Design notes for the flat's shopping list. Code: `backend/modules/shopping/` (config, table, routes *implemented*), `frontend/modules/shopping/` (widget, tile, catalog *implemented*).

## Mental model

One instance = one list that belongs to the flat. Everybody adds items, ticks them off when bought and removes them. The items live in the module's own table; nothing is fetched from or sent to another service. Ticking works like a todo of the [calendar](module-calendar.md): the tick shows at once, the item moves to its own section "Heute gekauft" with the name of who bought it, so a tap by mistake can be taken back, and is gone the next day.

## Configuration

None. `{}` is the whole configuration (`CONFIG_VERSION = 1`, unknown fields are rejected).

## Data

Table `m_shopping_item` (RLS forced): `id`, `tenant_id`, `instance_id`, `name` (1–100 characters), `done_on` (the day it was ticked off, `null` while it is to buy), `bought_by` (the resident that ticked it off, `null` while it is to buy and for a kiosk or an unlinked user), `created_at`.

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/instances/{id}/items` | Read – `{items: [{id, name, done, bought_by}]}`, `bought_by` is the buyer's display name |
| POST | `/instances/{id}/items` | `Act{None}` – `{name}` → 201 with the item |
| PATCH | `/instances/{id}/items/{item_id}` | `Act{None}` – `{done}` |
| DELETE | `/instances/{id}/items/{item_id}` | `Act{None}` |

The list belongs to the flat, so every actor may change it. Ticking records the acting resident as buyer (the first tick wins, ticking back clears it); a kiosk records nobody. Writes publish `instance.data_changed` and write an audit row (`shopping.item.added`, `.ticked`, `.unticked`, `.removed`).

## Rules

1. **SH1** A name is trimmed and has 1–100 characters; otherwise 422 on `name` (`required`, `out_of_range`).
2. **SH2** An item that is still to buy is not added twice: a name that equals one on the list (case-insensitive) answers with that item and changes nothing.
3. **SH3** The list holds the items to buy and those ticked off *today* (the flat's day), alphabetical (case-insensitive). Ticking sets `done_on` to today, ticking back clears it; an item that is ticked already keeps its day. An item ticked off on an earlier day is deleted with the next write of the list.

## Widget

A field to add an item on top, then two sections: "Zu kaufen" and below it "Heute gekauft" (only when something was bought) with "Gekauft von {name}" as second line. A checkbox ticks an item off or back (optimistic; a toast tells when the server refuses), the trash button removes it. Empty state: one sentence; the field to add stays.

**Tile** (home screen, [kiosk](kiosk.md#kiosk-home-screen-implemented); rules in [tiles](tiles.md)). All eight sizes. Ticked right on the tile, like the calendar's todos:

| Tile content | Value |
|---|---|
| `figure` | number of items to buy, caption "Artikel zu kaufen"; `1x1` only |
| `summary` | "{n} Artikel"; "Alles gekauft" when everything is ticked (the message below shows then) |
| `lines` | only the items to buy (bought ones show in the widget only); `toggle` ticks, `primary` = name |
| `facts`, `group` | none |
| `message` | unreachable: "Liste nicht erreichbar"; empty: "Nichts zu kaufen." (never a 0) |

## Golden test cases

| # | Given | Expected |
|---|---|---|
| SG1 | `POST {name: "  Milch "}` | item `Milch`, 201 |
| SG2 | `POST {name: "MILCH"}` while `Milch` is to buy | the existing item, no second row |
| SG3 | `POST {name: "  "}` or 101 characters | 422 on `name` |
| SG4 | `PATCH {done: true}` today | item shown ticked; next day it is not listed, the next write deletes it |
| SG5 | `PATCH {done: false}` on a ticked item | item to buy again |
| SG6 | `PATCH` or `DELETE` of an unknown id | 404 |
| SG7 | another flat asks for the items | nothing (RLS) |

## Source map

| Topic | Path |
|---|---|
| Config (*implemented*) | `backend/modules/shopping/src/config.rs` |
| Name rule SH1, table-driven tests (*implemented*) | `backend/modules/shopping/src/domain.rs` |
| SQL, table with RLS (*implemented*) | `backend/modules/shopping/src/store.rs`, `backend/modules/shopping/migrations/` |
| `impl Module`, routes, SH2, SH3 (*implemented*) | `backend/modules/shopping/src/{lib,routes}.rs` |
| Module and database tests, SG1–SG7 (*implemented*) | `backend/modules/shopping/tests/` |
| Widget with optimistic tick, add and remove (*implemented*) | `frontend/modules/shopping/{Widget.tsx,tick.ts,items.ts}` |
| Tile with ticks (*implemented*) | `frontend/modules/shopping/Tile.tsx` |
| Widget and tile tests (*implemented*) | `frontend/modules/shopping/__tests__/shopping.test.tsx` |
