
The MVG API gets `User-Agent: flur/<version> (+<repository>)` (`repository` of the workspace manifest), so the operator can be reached.
# Module: mvg

Design notes for MVG (Munich public transport) departures. Code: `backend/modules/mvg/` (config, domain, client, routes and cache *implemented*), `frontend/modules/mvg/` (widget, config form, catalog *implemented*).

## Mental model

```
widget ──GET /departures──► module ──cache hit?──► Redis
                                  └─miss──► MVG API (URL built from config) ──► normalize ──► cache (refresh_seconds)
```

## Configuration

```yaml
station:
  global_id: "de:09162:130"      # required, ^de:\d{5}:\d+$
  name: "Josephsplatz"           # display only
transport_types: [UBAHN]          # UBAHN | SBAHN | BUS | TRAM | REGIONAL_BUS | …
colors: { UBAHN: blue }           # optional badge colour per type (category palette name)
grouping: none                    # none | type | type_direction
direction_names:                 # optional, per transport type; only with type_direction
  BUS: { outward: "Innenstadt", return: "Haslbach" }   # a name replaces the destinations as heading
delay_threshold_minutes: 2        # 0–30
refresh_seconds: 60               # 60–300
```

`refresh_seconds` has a floor of 60 s: both the MVG API and Transitous are external services, and a widget never polls them faster than once a minute. `CONFIG_VERSION = 2` (rule C7): the v1 → v2 step raises a stored `refresh_seconds` below 60 (or missing) to 60 and leaves every other value unchanged (tests: v1 with 30 → 60, v1 with 120 unchanged).

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/instances/{id}/departures` | Read |
| GET | `/module-types/mvg/helpers/stations?q=` | Manage (stop search for the config form) |

Response:

```json
{
  "fetched_at": "2026-11-12T08:00:00Z",
  "stale": false,
  "departures": [
    { "line": "U2", "transport_type": "UBAHN", "destination": "Messestadt Ost",
      "planned_at": "…Z", "realtime_at": "…Z", "delay_minutes": 3,
      "delayed": true, "cancelled": false, "messages": ["…"] } ]
}
```

## Rules

1. **MV1** The request URL is built only in code: `https://www.mvg.de/api/bgw-pt/v3/departures?globalId=<global_id>&transportTypes=<types>` (fixes the legacy SSRF; `<types>` comes from the closed enum). The upstream returns only the next ~30 departures of *all* types, so at big stops (München Hbf: S-Bahn and bus only) regional trains never appear unless `transportTypes` asks for them.
2. **MV2** No direction mapping to configured lists: the board shows every departure of the stop, filtered only by `transport_types`; `direction` only drives the grouping (MV6).
3. **MV3** Filter by `transport_types`; at most 30 (the board), ordered by realtime departure. How many a widget shows is decided by its size, not by the config.
4. **MV4** `delay_minutes > delay_threshold_minutes` is shown as delayed.
5. **MV5** Cache key `flur:mvg:{global_id}:{transport_types}` (types sorted; shared across tenants – public data) holds the normalized departures of the stop. The snapshot is *fresh* for `refresh_seconds`; only then MVG is not asked. It stays in Redis for a further 10 min (`STALE_GRACE`) so that a stale copy exists when MVG fails: on upstream error the snapshot is returned with `stale: true`; without any snapshot 502 `integration_unavailable`. Timeout 5 s. (Deviation from the earlier "TTL `refresh_seconds`" wording: a TTL equal to the refresh interval would leave no snapshot for the stale fallback.)

6. **MV6** `grouping` (`none` default, `type`, `type_direction`) only changes how much the board holds and how the frontend lays it out. Grouped, the board keeps at most 10 departures per group (the tile measures how many fit; a larger cap fills tall tiles) (`GROUP_SIZE`: a transport type, or for `type_direction` one direction of a type) instead of 10 in all, so a busy bus line cannot push a rare train off. A *direction* is the way along the line: the response carries `direction` (`outward`/`return`, from the `H`/`R` segment of the upstream `lineId`, e.g. `swm:010U2:G:H:016`; absent if the id has none). Lines of one type running the same way share a direction whatever their destination (as in the legacy monitor). Type headings appear only when the board holds more than one transport type. `direction_names` (per transport type, `outward` and `return`, 1–80 characters each; blank names are rejected) is display only: a direction with a name is headed by it (tile: replaces "Richtung {first destination}"; detail: replaces the joined destinations), one without keeps the destinations. The config form offers the inputs only with `type_direction`.

## Widget

**Grouping.** Chosen in the config form as a radio group: "Keine", "Nach Verkehrsmittel", "Nach Verkehrsmittel und Richtung". By type: a heading per transport type with its departures as usual. By type and direction: per type one list per direction (heading "Richtung {first destination of the direction}", with the type label before it when the board holds several types; rows as usual, in time order across lines). With only one type on the board the type heading is left out (by type that is the flat list). Tiles group only in the two-high sizes from two cells wide ([tiles](tiles.md), rule TL6): the renderer shows the headings and shares the rows between the groups. Types and directions are ordered by their earliest departure.

**Detail view (`Widget`).** One list of all departures (or per group); rows: line badge (official line colors are data, allowed as exception to the palette), destination (struck through when cancelled, marked when messages exist), and a trailing column with the relative minutes (`jetzt` or `n Min`, `text-warning` when delayed) above the absolute realtime clock time. Cancelled rows keep the "Fällt aus" badge and show the planned time. Tapping a row with messages opens a sheet with the messages. Polling every `refresh_seconds` (SSE not used – public data).

**Colours.** The line badge is tinted by `transport_type` from the category palette (U-Bahn blue, S-Bahn green, Bus amber, Tram rose, Regionalzug slate; solid badges); each chosen transport type in the config form has a row of palette swatches (one click, check mark on the chosen one); unset types use the defaults.

**Config form.** The transport types offered are only those the chosen stop serves (`transport_types` of the stop search; for a stop already stored, the form looks it up by name). Choosing a stop selects everything it serves.

**Tile (home screen).** All 8 sizes ([tiles](tiles.md)), the figure at `1x1` only, every larger size the list; the tile re-renders every minute (`useNow("minute")`) and refetches `/departures` every `refresh_seconds`. `minutesUntil(realtime_at, now)` is the floor of the difference in minutes, at least 0.

| Part | Content |
|---|---|
| `figure` | the next departure that is not cancelled: line badge, minutes as digits ("0" at departure time) with the unit "Min", caption = destination; tone `warning` when delayed. Shown at `1x1` only; the list repeats the departure. With every upcoming departure cancelled: "–", tone `danger`, caption "Fällt aus" |
| `summary` | none (the first line is the next departure, TL4) |
| `lines` | upcoming departures in time order: line badge, destination (struck through when cancelled), minutes (`text-warning` when delayed) or "Fällt aus" in `text-danger` |
| `group` | from `grouping`, shown from `2x2` only: `type` the transport type (only with more than one type on the board), `type_direction` per direction "Richtung {first destination}", prefixed with the type ("Bus · Richtung Kallmünz") only with more than one type; destinations are never joined; `none` no groups. The renderer regroups, shares the rows and deals the columns |

* **Past departures are dropped** in tiles (`upcoming`: `minutesUntil < 0`), so a stale snapshot never shows a train that has left. The detail view lists the snapshot as delivered.
* **Cancelled departures are shown** in tiles: destination struck through, "Fällt aus" in `text-danger` instead of the minutes.
* States: loading is a skeleton, an error without data is "Keine Daten", no upcoming departure is the empty sentence.

## Golden test cases

| # | Given | Expected |
|---|---|---|
| MG1 | 45 matching departures | the next 30 returned |
| MG2 | upstream 500, cache present | 200 `stale: true` |
| MG3 | upstream 500, no cache | 502 `integration_unavailable` |
| MG4 | `global_id: "de:09162:130&x=1"` | 422 |
| MG6 | `type_direction`, 14 buses of one line and 1 U-Bahn | 10 buses and the U-Bahn |
| MG8 | `type_direction`, U2 and U8 outward, U2 return, 14 each | 10 outward (both lines), 10 return |
| MG7 | `type`, two bus lines with 6 departures each | 4 buses (the type's cap) |

## Source map

| Topic | Path |
|---|---|
| Config and validation incl. MG5 (*implemented*) | `backend/modules/mvg/src/config.rs` |
| Filters MV3 (MG1), delays MV4 (*implemented*) | `backend/modules/mvg/src/domain.rs` |
| Departures and stop search client, `GlobalId` (MV1), timeout (MV5) (*implemented*) | `backend/modules/mvg/src/integration.rs` |
| `impl Module`, routes, cache and stale handling MV5 (MG3, MG4) (*implemented*) | `backend/modules/mvg/src/{lib,routes}.rs` |
| Widget, states and stale notice, config form with stop search (*implemented*) | `frontend/modules/mvg/{Widget.tsx,ConfigForm.tsx,config.ts}` |
| Tile: figure, lines, groups (*implemented*) | `frontend/modules/mvg/Tile.tsx` |
| Pure rules `minutesUntil`, `upcoming`, `groupDepartures` (*implemented*) | `frontend/modules/mvg/departure.ts` |
| Widget, tile, rule and form tests (*implemented*) | `frontend/modules/mvg/__tests__/mvg.test.tsx` |
