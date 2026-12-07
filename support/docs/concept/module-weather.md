# Module: weather

Design notes for the weather widget of a flat: now, the next hours, the next days and official warnings. Code: `backend/modules/weather/` (config, domain, client, routes and cache *implemented*), `frontend/modules/weather/` (tile, detail view, catalog *implemented*).

## Mental model

```
widget ──GET /weather──► module ──cache hit?──► Redis
                                └─miss──► Bright Sky (URL built from config) ──► normalize ──► cache (refresh_seconds)
```

[Bright Sky](https://brightsky.dev) is a free JSON API (no key) in front of the open data of the Deutscher Wetterdienst (DWD). The module asks it for three things: the latest observation of the nearest station (`/current_weather`), the hourly forecast of the next days (`/weather`) and official warnings (`/alerts`).

## Configuration

```yaml
location:
  name: "München"          # display only
  latitude: 48.14           # -90 … 90
  longitude: 11.58          # -180 … 180
refresh_seconds: 600        # 300–1800
```

The config editor does not ask for coordinates: the admin searches a place by name (WE7) and the form stores the name and the rounded coordinates of the chosen hit. The YAML tab still shows and accepts all three fields.

`refresh_seconds` has a floor of 300 s: weather changes slowly and the service is shared by every flat, so a widget never asks it more often.

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/instances/{id}/weather` | Read |
| GET | `/module-types/weather/helpers/places?q=` | Manage (config helper) |

`places` answers `[{ "name": "München", "region": "Bayern, Deutschland", "latitude": 48.14, "longitude": 11.58 }]` (at most 8 hits, coordinates already rounded; 422 `invalid_format` for an empty, longer than 64 characters or control-character `q`; 502 `integration_unavailable` when the geocoder fails).

Response (units: °C, km/h, mm, %):

```json
{
  "fetched_at": "2026-12-07T14:05:00Z",
  "stale": false,
  "current": { "observed_at": "…Z", "temperature": -2.0, "condition": "cloudy", "night": false,
               "wind_speed": 3.6, "wind_gust": 9.4, "humidity": 87, "precipitation": 0.0, "pressure": 1040.6 },
  "hours": [ { "at": "…Z", "temperature": -2.9, "condition": "rain", "night": true,
               "precipitation": 0.4, "precipitation_probability": 60, "wind_speed": 3.0, "wind_gust": 8.0 } ],
  "days": [ { "date": "2026-12-07", "temperature_min": -4.0, "temperature_max": 1.0,
              "condition": "cloudy", "precipitation": 0.4 } ],
  "alerts": [ { "id": "…", "event": "FROST", "headline": "Amtliche WARNUNG vor FROST",
                "description": "…", "instruction": "…", "severity": "minor",
                "onset": "…Z", "expires": "…Z" } ]
}
```

`condition` is one of `clear`, `partly_cloudy`, `cloudy`, `fog`, `wind`, `rain`, `sleet`, `snow`, `hail`, `thunderstorm`, `unknown`; `night` only picks the sun or moon icon. `alert.severity` is `minor`, `moderate`, `severe` or `extreme`. Warning texts are the DWD's German texts; the module shows them as delivered.

## Rules

1. **WE1** The request URL is built only in code: the constant base `https://api.brightsky.dev/`, a fixed endpoint name and query parameters from validated values (`lat`, `lon`, `tz`, `date`, `last_date`). Nothing from a request or free-text config becomes part of a URL. **The coordinates are rounded to two decimals (about 1 km) before they leave the instance**, so the exact position of the flat is never sent; the rounded values are also the cache key.
2. **WE2** Three upstream calls run together, each with a 5 s timeout. `/current_weather` and `/weather` are required; if either fails the whole fetch fails. `/alerts` is optional: when it fails the snapshot has no alerts (the failure is logged), so a warning service outage never hides the weather.
3. **WE3** Cache key `flur:weather:{lat}:{lon}:{tz}` (rounded coordinates, shared across tenants – public data) holds the normalized snapshot: current weather, the hourly forecast of today and the next three days, the alerts. It is *fresh* for `refresh_seconds`; it stays in Redis for a further hour (`STALE_GRACE`) so that a stale copy exists when Bright Sky fails: on upstream error the snapshot is returned with `stale: true`; without any snapshot 502 `integration_unavailable`. The per-request view (WE4) is derived on read.
4. **WE4** The view is derived from the snapshot with the injected clock and the flat's time zone: `hours` are the next 24 hourly entries starting with the current hour; `days` are today and the next three days (local dates), each with minimum and maximum temperature, the precipitation sum and the condition of the day: the most frequent condition of the hours from 06:00 to 21:59 (a day without such hours uses all hours); on a tie the more severe one. `alerts` are those not yet expired, the most severe first, then by onset.
5. **WE5** A missing current temperature (the station reports nothing) falls back to the temperature of the current forecast hour; other missing values stay absent and the widget leaves them out.
6. **WE6** Attribution: the DWD requires a source reference. Every detail view says "Quelle: Deutscher Wetterdienst (DWD), über Bright Sky".

7. **WE7** The place search asks the [Open-Meteo geocoding API](https://open-meteo.com/en/docs/geocoding-api) (`https://geocoding-api.open-meteo.com/v1/search`, no key, 5 s timeout, no redirects). The URL is built in code: constant base, literal path, and the search text as an encoded parameter after the same check as every free text (1–64 characters, no control characters); `count`, `language=de` and `format=json` are fixed. **Only the typed search text leaves the instance**, nothing about the flat. Hits without a name or with unusable coordinates are dropped; coordinates are rounded to two decimals (WE1) and the region is `state, country` without repeating the name. Results are not cached.

## Widget

**Detail view (`Widget`).** Flat sections separated by hairlines, in the style of the Apple weather app, from top to bottom: the stale notice if any; **now**: icon, temperature in `text-display` ("-2°"), the condition, today's "H: 1° · T: -4°" and the measuring time; **next hours**: a horizontal strip of the next 24 hours, one column each (the first "Jetzt", then the hour, icon, the chance of precipitation from 20 % on, temperature); **next days**: one row per day (weekday, icon, minimum, a bar showing the day's span within the span of all shown days, maximum); **values**: wind with gusts, humidity, precipitation of the last hour, pressure as a two-column grid; **warnings** (below the values, never above the weather: one row per alert with event, validity "bis Mo., 15 Uhr" or "ab 11 Uhr" and a badge from moderate on; a tap opens the texts in a sheet); the source line (WE6). States: loading skeleton, error with retry, stale notice. Polling every `refresh_seconds` (SSE not used – public data).

**Tile (home screen).** After Apple's weather widgets, with [scenes](tiles.md) (TL18). Sizes: all 8.

| Size | Shows |
|---|---|
| `1x1` | the figure: temperature rounded, unit "°C", `lead` the condition icon, caption the outlook in a few words ("Regen ab 17 Uhr", "Regen bis 15 Uhr", else the condition); tone `warning` with a moderate and `danger` with a severe or extreme warning, caption then "Warnung: {event}" |
| `2x1`–`4x1` (`row`) | left: icon and temperature, caption (the outlook, else the condition), today's "H: 1° · T: -4°"; right: the hourly strip of the hours after the running one, as many whole columns as fit |
| `1x2` (`column`) | the same block on top, below it the next hours as rows (time, icon, chance of precipitation, temperature), only whole rows |
| `2x2`–`4x2` (`block`) | one band: the block without "H/T" on the left, the hourly strip on the right; below it as many days as fit (weekday, icon, minimum, range bar, maximum), the first row "Heute" carries high and low |

Each fact appears once: the running hour is the block itself, so the hours start after it and there is no "Jetzt" column.

Warnings are not listed on the tile (the detail view shows them); a serious one only tints the `1x1` figure. The hourly column and the day row are the same components as in the detail view (`parts.tsx`); the hour row is for tiles only.

* **Outlook (`precipitationOutlook`)**: looks 12 hours ahead from the current hour. Rain now (precipitation of the current hour at least 0.1 mm): "Regen bis {time}" (first dry hour), without a dry hour in range "Regen". Otherwise the first hour with at least 0.1 mm: "Regen ab {time}" ("Schnee" for the snow and sleet conditions). Otherwise the condition text.
* Past hours are dropped in tiles, so a stale snapshot never shows an hour that is over.
* States: loading is a skeleton, an error without data is "Keine Daten".

## Golden test cases

| # | Given | Expected |
|---|---|---|
| WG1 | `latitude: 48.1371`, `longitude: 11.5754` | upstream asked with `48.14` and `11.58` |
| WG2 | latitude 91, longitude -181, refresh 299 | 422 at each path, `out_of_range` |
| WG3 | upstream 500, cache present | 200 `stale: true` |
| WG4 | upstream 500, no cache | 502 `integration_unavailable` |
| WG5 | `/alerts` fails, the others work | 200, `alerts: []`, `stale: false` |
| WG6 | 96 hourly entries, now 14:20 | `hours` start with the 14:00 entry and hold 24 |
| WG7 | a day with rain from 03:00 to 05:00 and dry otherwise | day condition not `rain` (night hours do not count) |
| WG8 | an alert expired one minute ago | not in `alerts` |
| WG9 | alerts minor and severe | severe first |
| WG11 | geocoder hit `48.13743, 11.57549`, admin1 `Bayern`, country `Deutschland`; a hit with latitude 95; a hit with a blank name | one place `München`, `48.14`, `11.58`, region `Bayern, Deutschland`; the other two dropped |
| WG12 | geocoder answer without `results` | empty list |
| WG10 | station without temperature | temperature of the forecast hour |

## Source map

| Topic | Path |
|---|---|
| Config and validation incl. WG1, WG2 (*implemented*) | `backend/modules/weather/src/config.rs` |
| Conditions, hours, days, alerts (WE4, WE5) (*implemented*) | `backend/modules/weather/src/domain.rs` |
| Bright Sky client (WE1, WE2), normalizing (*implemented*) | `backend/modules/weather/src/integration.rs` |
| `impl Module`, routes, cache and stale handling WE3 (*implemented*) | `backend/modules/weather/src/{lib,routes}.rs` |
| Place search (WE7) | `backend/modules/weather/src/{integration,routes}.rs` (`search_places`, `helper_routes`) |
| Config form with place search (*implemented*) | `frontend/modules/weather/ConfigForm.tsx` |
| Detail view, states and stale notice (*implemented*) | `frontend/modules/weather/Widget.tsx` |
| Tile: figure and scenes per shape (*implemented*) | `frontend/modules/weather/Tile.tsx` |
| Hourly column, day row, range bar (shared by tile and detail view) (*implemented*) | `frontend/modules/weather/parts.tsx` |
| Pure rules `precipitationOutlook`, icons (*implemented*) | `frontend/modules/weather/forecast.ts` |
| Widget, tile and rule tests (*implemented*) | `frontend/modules/weather/__tests__/weather.test.tsx` |
