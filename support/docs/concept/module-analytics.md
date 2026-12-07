# Module: analytics

Design notes for the evaluations (UI: "Auswertung"). Code: `backend/modules/analytics/` (config, domain, routes *implemented*), `frontend/modules/analytics/` (widget, tile, catalog *implemented*). Related: [module-system](module-system.md#requiring-other-modules), [module-chores](module-chores.md), [module-calendar](module-calendar.md), [time-handling](time-handling.md).

## Mental model

The module **requires** `chores` and `calendar` (MS2a). It owns no table and stores nothing: the viewer picks a period, the server asks the cleaning plan for its stored rounds (`GET /history`) and the calendar for absences (`GET /entries`), computes the report and answers. Every request starts from scratch (AN1), so a change of the plan, a ticked task or a new absence shows at once.

```
period select ─► GET /report?period=…&absences=… ─► chores /history ─┐
                                                      calendar /entries ┴─► domain ─► Report
```

One instance = one set of evaluations. The peers are the oldest enabled instances of `chores` and `calendar` (RQ1).

## Configuration

```yaml
sections: [participation, tasks, hours, delay]   # evaluations shown, in this order; default: all, each once
default_period: since_move_in                    # since_move_in | month | quarter | half_year | year | all
```

`CONFIG_VERSION = 1`; `{}` is valid. Validation: `sections` not empty (`required`), no repeats (`duplicate`), plus `requires_chores` / `requires_calendar` at the root when an enabled flat lacks them. Example: `backend/modules/analytics/examples/config.yaml`.

**Extending:** a new evaluation is one `Section` variant (`config.rs`), one function in `domain.rs`, one optional field of `Report` (`routes.rs`), one `case` in the frontend `Widget.tsx` and its texts under `config.sections.items.options.*` and the section's own keys.

## Rules

1. **AN1** Nothing is stored. Periods are request parameters; the report is computed on every request.
2. **AN2** Periods end today: `month`, `quarter`, `half_year`, `year` reach back 1, 3, 6, 12 calendar months; `since_move_in` starts on the newest entry date of any resident (none: the first recorded round); `all` on the first recorded round. The start is never after today.
3. **AN3** Every task of a stored round counts from the moment it is handed out, the running round and open tasks included. All rounds touching the period are used; days are tenant-local.
4. **AN4** Absence of a task = share of the round's days on which its resident has an `absence` entry of the calendar (overlapping entries count once), 0–1. The calendar is asked for every day of the rounds found, also before the period's start and after today, in windows of at most 366 days (CA5).
5. **AN5** Quota = (done + absent shares) ÷ assigned tasks, in percent with one decimal: days away are credited as fulfilled. It may exceed 100 % (a task done although its resident was away) and is `null` without tasks. **Participation** (per resident) always takes absences into account; **tasks** (per task) only with `absences=true`; the summary (tile) never.
6. **AN6** Hours: completions per tenant-local hour of `done_at`, 24 buckets.
7. **AN7** Delay: completions per day since the round began (`done_on − period_start`), `round_days` is the most common round length among the tasks (tie: the latest; none: 7), so the transition round after a rhythm change does not decide; at least `round_days + catch_up_days` buckets and as many more as the data needs (nothing is cut off or merged: rhythm and catch-up window can change, and tasks can be ticked off long after); the first `round_days` are the round, the rest the catch-up window.
8. **AN8** Without an instance of a required module `GET /report` is `409 analytics_requirement_missing` (`meta.module_type`). `Read` only; there are no writes.
9. **AN9** Sections not configured are `null` in the report and not computed; the calendar is only asked when absences are needed (participation, or tasks with `absences=true`).
10. **AN10** Participation lists the residents who live in the flat today ([V2](residents.md#who-is-shown), the core's `active_on(today)`); with `moved_out=true` (API only; the widget never asks for it) the others who have rounds in the period follow, with `moved_out: true` in their row and their real name (V4).

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/instances/{id}/report?period=&absences=` | Read – `{today, period, from, to, sections, absences, summary: {assigned, done, quota}, participation?: [{resident_id, name, assigned, done, absent, quota}], tasks?: [{task_key, name, assigned, done, absent, quota}], hours?: {total, counts[24]}, delay?: {total, round_days, counts[]}}` |

Error code: `analytics_requirement_missing` (409).

## Widget and tile

**Widget**: period select on top (Seit letztem Mieterwechsel, Letzter Monat, Letzte 3 Monate, Letzte 6 Monate, Letztes Jahr, Gesamte Zeit), the covered dates, then the configured sections: bars per resident and per task (with the "Abwesenheiten berücksichtigen" switch), columns by hour (label every third hour) and by day of the round (round blue, catch-up red). States: loading skeleton, empty sections ("nichts auszuwerten"), missing requirement (sentence), error with retry, stale notice.

**Tile** (display-only, see [tiles](tiles.md)): all eight sizes. Data: the report of the instance's default period, absences not counted.

| Part | Content |
|---|---|
| `figure` | quota, rounded, unit "%", caption "erledigt"; `1x1` only. **AN11** With participation, a signed-in resident sees their own quota; a kiosk (or a user without a linked resident) sees the plain average of all residents' quotas. Without participation: the overall quota |
| `summary` | "{quota} % erledigt · {period}" with a short period ("seit Einzug", "letzter Monat", "3 Monate", "6 Monate", "letztes Jahr", "gesamt"): the period must be here, as `facts` show only without lines |
| `facts` | the full period label, only for the figure-only case (no participation) |
| `lines` | a signed-in resident: only their own participation row; a kiosk: none (figure-only). Only when the instance's sections include participation: `primary` name, `secondary` "{done} von {assigned}", `trailing` the resident's quota or "–". Moved-out residents are not requested |
| `message` | evaluation unreachable; quota `null` ("Noch nichts auszuwerten.") |

## Golden test cases

| # | Given | Expected |
|---|---|---|
| ANG1 | today 2026-11-21, `month` | 2026-10-21 – 2026-11-21 |
| ANG2 | running round, task open | counts at once, as does its absence |
| ANG3 | 4 of 7 days away (two overlapping entries) | share 4/7 |
| ANG4 | 2 done of 2, one round away | participation 150 % |
| ANG5 | 1 open task, away the whole round; no tasks | quota 100 %; `null` |
| ANG6 | done 14:30 UTC in November | hour 15 (Europe/Berlin) |
| ANG7 | done 7 days after the start, 2 days catch-up; another 18 days after | bucket 7; the chart has 19 buckets |
| ANG8 | two tasks in 7-day rounds, the latest in a 5-day round | `round_days` 7 |

ANG1–ANG8 are table tests in `backend/modules/analytics/src/domain.rs`; the whole report with stubbed peers is `tests/module.rs`.

## Source map

| Topic | Path |
|---|---|
| Config, sections, periods | `backend/modules/analytics/src/config.rs` |
| Pure rules AN2–AN7 | `backend/modules/analytics/src/domain.rs` |
| Report, peer reads, error | `backend/modules/analytics/src/routes.rs` |
| Tests | `backend/modules/analytics/tests/module.rs` |
| Widget, tile, charts | `frontend/modules/analytics/{Widget,Tile,Charts}.tsx` |
| Frontend tests | `frontend/modules/analytics/__tests__/analytics.test.tsx` |
