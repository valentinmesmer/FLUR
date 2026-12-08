# Module: transit

Design notes for departures of all networks except Munich (MVG), via [Transitous](https://transitous.org) (MOTIS 2). Munich stays with [mvg](module-mvg.md); another data source is its own module. Code: `backend/modules/transit/`, `frontend/modules/transit/` (both *implemented*).

Transitous is free and open source, non-commercial and best effort: no SLA, coverage and realtime quality differ per network. The module README repeats this.

## Mental model

```
widget ──GET /departures──► module ──cache hit?──► Redis
                                  └─miss──► Transitous /api/v6/stoptimes (URL built in code) ──► normalize ──► cache (refresh_seconds)
```

The module mirrors `mvg` file by file. Every rule below that is not listed as a difference is the mvg rule with the same meaning (TR3–TR6 = MV3–MV6).

## Configuration

```yaml
station:
  id: "de-DELFI_de:09162:6"      # required, opaque: 1–128 printable ASCII chars, no control characters
  name: "München Hbf"            # display only
transport_types: [UBAHN]          # UBAHN | SBAHN | BUS | REGIONAL_BUS | TRAM | BAHN | SEV | SCHIFF (mvg's set)
colors: { UBAHN: blue }           # optional badge colour per type (category palette name)
grouping: none                    # none | type | type_direction
direction_names:                 # optional, per transport type; only with type_direction
  BUS: { outward: "Innenstadt", return: "Haslbach" }   # a name replaces the destinations as heading
delay_threshold_minutes: 2        # 0–30
refresh_seconds: 60               # 60–300
```

`refresh_seconds` has a floor of 60 s: both the MVG API and Transitous are external services, and a widget never polls them faster than once a minute. `CONFIG_VERSION = 2` (rule C7): the v1 → v2 step raises a stored `refresh_seconds` below 60 (or missing) to 60 and leaves every other value unchanged (tests: v1 with 30 → 60, v1 with 120 unchanged).

`station.id` is opaque because the real format of Transitous stop ids is unverified; there is deliberately no strict regex. Safety comes from encoding (TR1), not from the id's shape.

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/instances/{id}/departures` | Read |
| GET | `/module-types/transit/helpers/stations?q=` | Manage (stop search for the config form) |

Response: as mvg, plus `realtime`.

```json
{
  "fetched_at": "2026-11-12T08:00:00Z",
  "stale": false,
  "departures": [
    { "line": "RE 5", "transport_type": "BAHN", "destination": "Nürnberg Hbf",
      "planned_at": "…Z", "realtime_at": "…Z", "delay_minutes": 3,
      "delayed": true, "cancelled": false, "realtime": true,
      "direction": "outward", "messages": ["…"] } ]
}
```

## Upstream

Constant `TRANSITOUS_BASE_URL = "https://api.transitous.org"` in code (`with_base_url` for tests only). `User-Agent: flur/<version> (+<repository>)` (name, version and contact URL as the Transitous usage policy asks; the URL is `repository` of the workspace manifest). Only these two endpoints; all values are encoded query parameters.

| Use | Request | Fields used |
|---|---|---|
| Departures | `GET /api/v6/stoptimes?stopId=<id>&n=40&mode=<modes>&language=de` | per `stopTimes[]`: `place.departure`, `place.scheduledDeparture`, `mode`, `realTime`, `headsign`, `displayName`, `cancelled`, `tripCancelled`, `directionId`, `place.alerts[].headerText` |
| Stop search | `GET /api/v1/geocode?text=<q>&type=STOP&language=de` | per match: `id`, `name`, `areas[]` (the one with `default=true` is the place), `modes[]` |

`mode` is a closed enum filter, comma separated, applied upstream so that rare types at big stops are not pushed off the 40 results. The error body `{error}` is never passed on.

### Mode mapping

| MOTIS `mode` | `transport_type` |
|---|---|
| `SUBWAY` | `UBAHN` |
| `SUBURBAN` | `SBAHN` |
| `BUS` | `BUS` |
| `TRAM` | `TRAM` |
| `REGIONAL_RAIL` | `BAHN` |
| `FERRY` | `SCHIFF` |
| anything else | dropped (like `from_api` in mvg) |

Open points for your decision: (a) the task text says `REGIONAL`, but mvg's enum calls regional trains `BAHN`; the table follows mvg's enum, so no new type is added. (b) `REGIONAL_BUS` and `SEV` have no MOTIS counterpart (MOTIS has only `BUS`), so they stay selectable only in the shared enum and never match. (c) Long-distance modes (`HIGHSPEED_RAIL`, `LONG_DISTANCE`, `NIGHT_RAIL`) and `COACH` are dropped, not mapped to `BAHN`; say if they should be.

## Rules

1. **TR1** The request URL is built only in code; `station.id`, the mode list and the search text are percent-encoded query values, never concatenated into the path or query string. Modes come from the closed enum above.
2. **TR2** No direction mapping to configured lists: the board shows every departure of the stop, filtered by `transport_types`.
3. **TR3** Filter by `transport_types`; at most 30 (the board), ordered by realtime departure. (= MV3)
4. **TR4** `delay_minutes` is the rounded minutes of `departure − scheduledDeparture`; `> delay_threshold_minutes` is shown as delayed. `cancelled = cancelled || tripCancelled`. `messages` are the `place.alerts[].headerText`. (= MV4 for the threshold)
5. **TR5** Cache key `cache_key(["transit", stop_id, types])` (types sorted; shared across tenants – public data). Fresh for `refresh_seconds`, kept a further 10 min (`STALE_GRACE`); on upstream error the snapshot is returned with `stale: true`, without one 502 `integration_unavailable`. Timeout 5 s. Every upstream failure (transport error, non-2xx, unparsable body) is 502 `integration_unavailable`. (= MV5)
6. **TR6** `grouping` as MV6: at most 10 per group when grouped (the tile measures how many fit), type headings only with more than one type. `direction` (`outward`/`return`) comes from `directionId` only if present (`0` → `outward`, `1` → `return`; the meaning is unverified, see below); otherwise it is absent and `type_direction` degrades to one list per type. `direction_names` as in MV6: an own heading per transport type and direction; the line-to-direction mapping stays the unverified one below, so a name can head a line that runs the other way at some stops.
7. **TR7** `realtime` is `realTime` of the stop time, passed through. When `false`, `realtime_at` equals `planned_at`, `delay_minutes` is 0, and its time is grey instead of green (see *Time colours*).

## Widget

Copy of the mvg widget, tile, config form, `departure.ts`, catalog and `messages/de.json`; module name "ÖPNV"; all text via the catalog; imports only `@/module-sdk` and `@/components/ui`. Differences: the config form searches stops with `/helpers/stations` and shows name plus place (`areas`); times are coloured by reliability in tile and detail view alike (*Time colours* below); the detail view explains the colours once with the legend "Grüne Zeiten kommen in Echtzeit, graue nur aus dem Fahrplan." when at least one departure is timetable-only.

**Source line (Transitous policy).** The widget ends with a quiet line "Daten: Transitous · © OpenStreetMap-Mitwirkende" (`text-xs text-text-muted`) linking to <https://transitous.org/sources/> and <https://www.openstreetmap.org/copyright> (`target="_blank"`, `rel="noopener noreferrer"`; catalog key `widget.attribution`). The tile has no room and is display-only (no links, see [tiles](tiles.md)), so it carries none.

**Time colours** (`timeTone`, `TIME_CLASS` in `departure.ts`, the one mapping): realtime and on time → green (`text-accent`); realtime and delayed → amber (`text-warning`, with "+n Min." and "planmäßig {time}" in the detail view); timetable only → grey (`text-text-muted`); cancelled → "Fällt aus" in red. Every time stays a countdown ("12 Min"). A timetable time carries the hidden word "Fahrplan" for screen readers; green and grey also differ in brightness, so the colour is not the only cue. Loading, empty, error and stale states as in mvg.

**Tile (home screen).** All 8 sizes ([tiles](tiles.md)); the tile re-renders every minute (`useNow("minute")`) and refetches `/departures` every `refresh_seconds`. `minutesUntil(realtime_at, now)` is the floor of the difference in minutes, at least 0.

| Part | Content |
|---|---|
| `figure` | the next departure that is not cancelled: line badge, minutes as digits ("0" at departure time) with the unit "Min"; caption = destination; tone by time colour (`accent`, `warning`, `muted`). Shown at `1x1` only; the list repeats the departure. With every upcoming departure cancelled: "–", tone `danger`, caption "Fällt aus" |
| `summary` | none (the list of `2x1` starts with the next departure) |
| `lines` | upcoming departures in time order: line badge, destination (struck through when cancelled), minutes in the time colour; "Fällt aus" in `text-danger` |
| `group` | from `grouping`, shown from `2x2` only: `type` the transport type (only with more than one type on the board), `type_direction` per direction "Richtung {first destination}", prefixed with the type ("Bus · Richtung Kallmünz") only with more than one type; destinations are never joined; `none` no groups. The renderer regroups, shares the rows and deals the columns |

* **Past departures are dropped** in tiles (`upcoming`: `minutesUntil < 0`), so a stale snapshot never shows a train that has left. The detail view lists the snapshot as delivered.
* **Cancelled departures are shown** in tiles: destination struck through, "Fällt aus" in `text-danger` instead of the minutes.
* States: loading is a skeleton, an error without data is "Keine Daten", no upcoming departure is the empty sentence.

## Golden test cases

Same mock-server approach as mvg's tests (no new dependency).

| # | Given | Expected |
|---|---|---|
| TG1 | 45 matching departures | the next 30 returned |
| TG2 | upstream 500, cache present | 200 `stale: true` |
| TG3 | upstream 500, no cache | 502 `integration_unavailable` |
| TG4 | `station.id: "x&mode=EVIL"` and search text `a&b=c#` | request carries them encoded as one value; nothing leaks into other parameters |
| TG5 | `station.id` empty, 129 chars, or with a control character | 422 |
| TG6 | `type_direction`, 14 buses of one line and 1 U-Bahn | 10 buses and the U-Bahn |
| TG7 | `type`, two bus lines with 6 departures each | 4 buses |
| TG8 | `type_direction`, two lines outward and one return, 14 each | 10 outward, 10 return |
| TG9 | `departure` 3 min after `scheduledDeparture`, threshold 2 | `delay_minutes: 3`, `delayed: true` |
| TG10 | `tripCancelled: true`, `cancelled: false` | `cancelled: true` |
| TG11 | `mode: "ROCKET"` among valid ones | that entry dropped |
| TG12 | `realTime: false` | `realtime: false`, `delay_minutes: 0` |
| TG13 | `directionId` absent | no `direction` |

## Implementation notes

* `modes` of the request are the configured types that MOTIS knows; if none is (only `REGIONAL_BUS` or `SEV`), nothing is requested and the board is empty.
* `departure` is used as realtime only when `realTime` is true; otherwise realtime equals planned (TR7). `directionId` is read as a string (a number is tolerated); only `0` and `1` yield a direction.
* The OpenAPI schemas are named `TransitDepartureView`, `TransitDeparturesResponse`, `TransitStation`, `TransitDirection`, `TransitTransportType` because `mvg` already owns the plain names in the merged document. Instance routes of all module types share one path space (`/instances/{id}/departures`), so the merged `openapi.json` documents the `mvg` operation of that path; the `transit` operation has the same path and is dispatched by the instance type (the same limitation as `/entries` of chores and calendar). The stop search helper path contains the module type and is documented.
* The frontend offers `SCHIFF` (ferry) additionally to mvg's widget types, since `FERRY` maps to it.

## Unverified (Transitous may be unreachable from the sandbox; all tests use mocks)

* The format of stop ids (hence the opaque `station.id`).
* Realtime coverage in Bavaria: MVV, VGN, RVV, DB Regio.
* The meaning of `directionId` (is `0`/`1` a stable outward/return per route?).
* How parent stations are merged: whether `stopId` of a parent returns the departures of its platforms.
* The exact `mode` values accepted by `/stoptimes` beyond the ones in the table, and whether `mode` accepts a comma list as assumed.

## Source map

| Topic | Path |
|---|---|
| Config and validation incl. TG5 (*implemented*) | `backend/modules/transit/src/config.rs` |
| Filters TR3, delays TR4, mode mapping (*implemented*) | `backend/modules/transit/src/domain.rs` |
| Departures and stop search client, timeout (TR1, TR5) (*implemented*) | `backend/modules/transit/src/integration.rs` |
| `impl Module`, routes, cache and stale handling (*implemented*) | `backend/modules/transit/src/{lib,routes}.rs` |
| Tile: figure, lines, groups, timetable marker (*implemented*) | `frontend/modules/transit/Tile.tsx` |
| Widget, config form, rules, catalog (*implemented*) | `frontend/modules/transit/` |
| Widget, tile, rule and form tests (*implemented*) | `frontend/modules/transit/__tests__/transit.test.tsx` |
