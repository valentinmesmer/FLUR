# weather

Current weather, the next hours and days and official warnings for one place. Data: Deutscher Wetterdienst (DWD), delivered by the free [Bright Sky](https://brightsky.dev) API (no key).

- **Concept:** [module-weather](../../../support/docs/concept/module-weather.md).
- **Status:** config, domain logic, API client, route (`GET /weather`) and the Redis cache with stale-on-error (rule WE3) are implemented.

## Configuration

`CONFIG_VERSION = 1`. Unknown fields are rejected. Complete example: [`examples/config.yaml`](examples/config.yaml) (checked by `tests/module.rs`).

| Field | Type | Default | Rules |
|---|---|---|---|
| `location.name` | string | `München` | display only, 1–80 characters |
| `location.latitude` | number | `48.14` | -90 to 90; rounded to two decimals before it is sent |
| `location.longitude` | number | `11.58` | -180 to 180; rounded like the latitude |
| `refresh_seconds` | int | 600 | 300–1800 |

Validation errors carry JSON paths (`location.latitude`) and the codes `out_of_range`, `empty`, `too_long`.

The config form finds the place by name (config helper `GET /module-types/weather/helpers/places?q=`, `Manage`) and stores name and rounded coordinates; nobody types coordinates.

## Code map

| File | Content |
|---|---|
| `src/config.rs` | `Config`, `Config::validate` |
| `src/domain.rs` | pure logic: conditions, `build_view` (hours, days, alerts), freshness |
| `src/integration.rs` | `WeatherClient` (current, forecast, alerts, place search), `Coordinates`, `PlaceQuery` |
| `src/routes.rs` | `GET /weather`, helper `GET /places`, `resolve` (cache and stale handling) |
| `tests/fixtures/` | recordings of the three Bright Sky endpoints (Munich), trimmed |

## Security

URLs are built in code from the constant base URL plus **validated** values added as encoded query parameters; the client only accepts rounded `Coordinates`, a tenant time zone and dates (no way to pass a URL). Redirects are not followed, the timeout is 5 s, errors never contain URLs or upstream bodies.

## Privacy

Only public data leaves the instance: the place **rounded to about 1 km** and the time zone name are sent to `api.brightsky.dev`. The exact position of the flat is never sent. No personal data, no credentials. The place search sends only the typed search text to `geocoding-api.open-meteo.com`.

## Data source and licence

The DWD publishes its open data free of charge; its terms require a source reference, which the detail view shows ("Quelle: Deutscher Wetterdienst"). Bright Sky itself is free to use without a key; DWD's terms apply to all data it delivers.
