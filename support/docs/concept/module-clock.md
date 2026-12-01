# Module: clock

Design notes for the smallest module and **reference implementation** of the module contract. Code: `backend/modules/clock/` (*implemented*), `frontend/modules/clock/` (*implemented*).

## Mental model

Pure frontend rendering of the current time in the tenant time zone. The backend part exists to exercise the full contract (config schema, validation, registration) with minimal domain logic.

## Configuration

```yaml
show_seconds: true
```

Validation: none beyond the schema. `CONFIG_VERSION = 1`.

## Endpoints

None.

## Widget and tile

- Time and dates in the **tenant** time zone via `Intl` in the active locale, tabular numerals. Updates are aligned to the clock tick.
- **Seconds only in the detail view**, and only with `show_seconds` (default true); the tile never shows seconds and ticks on the minute.
- The detail view shows the face (time, long date with year, calendar week "KW 46") left-aligned in a bordered section, without label (`Widget.tsx`).

**Tile** (display-only; figure-only, no `lines`; rules in [tiles](tiles.md)). Sizes `1x1`, `2x1`, `3x1`, `4x1`, `2x2`; the others add nothing (TL8). The figure shows in every size (figure-only tile):

| Tile content | Value |
|---|---|
| `figure` | time HH:MM (h23, tenant zone), caption: long date without year ("Samstag, 14. November") |
| `facts` | calendar week ("KW 46"); right of the figure one cell high, below it two high; not shown in `1x1` |

## Golden test cases

| # | Given | Expected |
|---|---|---|
| CL1 | tenant `Europe/Berlin`, browser in `UTC`, instant 2026-11-12T22:30:00Z | shows 23:30 |
| CL2 | detail view, `show_seconds: false` | no seconds, updates on minute change |
| CL3 | unknown field in config | 422 |

## Source map

| Topic | Path |
|---|---|
| Config, `impl Module` (*implemented*) | `backend/modules/clock/src/{lib,config}.rs` |
| Contract tests (CL3), stub `ValidationCtx` (*implemented*) | `backend/modules/clock/tests/{module.rs,support/}` |
| Example config, README (*implemented*) | `backend/modules/clock/{examples/config.yaml,README.md}` |
| Tile, detail view, ISO week, catalog (*implemented*) | `frontend/modules/clock/{index.ts,Tile.tsx,Widget.tsx,time.ts,messages/de.json}` |
| Tests CL1, CL2 (*implemented*) | `frontend/modules/clock/__tests__/clock.test.tsx` |

The crate is the template for new modules (see [module-development](module-development.md)). Registration in `flur-server` happens together with the widget (T12).
