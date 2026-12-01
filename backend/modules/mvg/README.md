# mvg

Departures of Munich public transport (MVG) for one stop as one list, filtered by transport type. No direction mapping; grouping uses the direction the upstream reports.

- **Concept:** [module-mvg](../../../support/docs/concept/module-mvg.md).
- **Status:** config, domain logic, API client, routes (`GET /departures`, stop search helper) and the Redis cache with stale-on-error (rule MV5) are implemented (T08, T16). The widget follows in T22.

## Configuration

`CONFIG_VERSION = 2` (v1 → v2 raises `refresh_seconds` below 60 to 60). Unknown fields are rejected. Complete example: [`examples/config.yaml`](examples/config.yaml) (checked by `tests/integration.rs`).

| Field | Type | Default | Rules |
|---|---|---|---|
| `station.global_id` | string | – | required, `^de:\d{5}:\d+$` (find it with the stop search helper) |
| `station.name` | string | – | display only, 1–80 characters |
| `transport_types` | list | – | at least one of `UBAHN`, `SBAHN`, `BUS`, `REGIONAL_BUS`, `TRAM`, `BAHN`, `SEV`, `SCHIFF` |
| `grouping` | enum | `none` | `none`, `type` or `type_direction`; larger widgets group the departures |
| `delay_threshold_minutes` | int | 2 | 0–30; delays above this are shown as delayed |
| `refresh_seconds` | int | 60 | 60–300 |

Validation errors carry JSON paths (`station.global_id`) and the codes `invalid_format`, `out_of_range`, `empty`, `too_long`.

## Code map

| File | Content |
|---|---|
| `src/config.rs` | `Config`, `Config::validate` |
| `src/domain.rs` | pure logic: `select_departures` (MV3), `is_delayed` (MV4) |
| `src/integration.rs` | `MvgClient` (departures, stop search), `GlobalId`, `StationQuery` |
| `tests/fixtures/` | anonymized recordings: `departures.json`, `locations.json` |

## Security

URLs are built in code from the constant base URL plus **validated** values added as encoded query parameters; `MvgClient::departures` only accepts a `GlobalId` (no way to pass a URL), the stop search only a checked `StationQuery`. Redirects are not followed, the timeout is 5 s, errors never contain URLs or upstream bodies.

## Privacy

Only public data leaves the instance: the stop id (or search text) is sent to `www.mvg.de`. No personal data, no credentials.
