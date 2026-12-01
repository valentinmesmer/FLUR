# transit

Departures of public transport outside Munich for one stop as one list, filtered by transport type, via [Transitous](https://transitous.org) (MOTIS 2). Munich stays with [mvg](../mvg/README.md). Grouping uses the `directionId` the upstream reports, if any.

- **Concept:** [module-transit](../../../support/docs/concept/module-transit.md).
- **Status:** config, domain logic, API client, routes (`GET /departures`, stop search helper) and the Redis cache with stale-on-error (rule TR5) are implemented, with the widget in `frontend/modules/transit/`.

## Usage terms of Transitous

Transitous is a free, open-source service for non-commercial use, provided best effort: no SLA, and coverage and realtime quality differ per network. FLUR identifies itself with `User-Agent: flur/<version> (+<repository URL>)` (the contact the Transitous policy asks for). Transitous asks for a visible link to its [sources](https://transitous.org/sources/): the widget shows it together with the OpenStreetMap copyright. Respect the [Transitous terms](https://transitous.org) when you operate an instance; do not use this module for commercial offerings.

## Configuration

`CONFIG_VERSION = 2` (v1 → v2 raises `refresh_seconds` below 60 to 60). Unknown fields are rejected. Complete example: [`examples/config.yaml`](examples/config.yaml).

| Field | Type | Default | Rules |
|---|---|---|---|
| `station.id` | string | – | required, opaque stop id, 1–128 printable ASCII characters (find it with the stop search helper) |
| `station.name` | string | – | display only, 1–80 characters |
| `transport_types` | list | – | at least one of `UBAHN`, `SBAHN`, `BUS`, `REGIONAL_BUS`, `TRAM`, `BAHN`, `SEV`, `SCHIFF` (as in mvg; `REGIONAL_BUS` and `SEV` have no MOTIS counterpart and never match) |
| `colors` | map | – | badge colour per type, a palette name |
| `grouping` | enum | `none` | `none`, `type` or `type_direction` |
| `delay_threshold_minutes` | int | 2 | 0–30; delays above this are shown as delayed |
| `refresh_seconds` | int | 60 | 60–300 |

Validation errors carry JSON paths (`station.id`) and the codes `invalid_format`, `out_of_range`, `empty`, `too_long`.

## Code map

| File | Content |
|---|---|
| `src/config.rs` | `Config`, `Config::validate`, MOTIS mode mapping |
| `src/domain.rs` | pure logic: `select_departures` (TR3), `delay_minutes` and `is_delayed` (TR4) |
| `src/integration.rs` | `TransitClient` (departures, stop search), `StopId`, `StationQuery` |
| `src/routes.rs` | routes, cache and stale handling (TR5); route tests with a local mock server |

## Security

URLs are built in code from the constant base URL plus **validated** values added as encoded query parameters; `TransitClient::departures` only accepts a `StopId` (no way to pass a URL), the stop search only a checked `StationQuery`. Redirects are not followed, the timeout is 5 s, errors never contain URLs or upstream bodies.

## Privacy

Only public data leaves the instance: the stop id (or search text) is sent to `api.transitous.org`. No personal data, no credentials.
