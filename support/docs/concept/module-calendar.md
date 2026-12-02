# Module: calendar

Design notes for the flat calendar (UI: "Kalender"). Code: `backend/modules/calendar/` (config, kinds, domain, derived kinds, stored entries, routes *implemented*), `frontend/modules/calendar/` (widget, tile, dialogs, catalog *implemented*). Related: [module-system](module-system.md), [roles-and-permissions](roles-and-permissions.md), [residents](residents.md), [time-handling](time-handling.md).

## Mental model

A calendar shows **entries**. Every entry has a **kind**. The administration chooses in the instance config which kinds a calendar offers; a kind that is left out is neither shown nor can it be entered.

| Kind | Source | Fields | Who may change it |
|---|---|---|---|
| `todo` | stored, entered by the flat | text (required), one day, can be ticked off, can repeat (series) | everybody |
| `birthday` | **derived** from the residents' birth dates, never stored | resident, age turned | nobody (read-only) |
| `absence` | stored, entered by the flat | resident (required), note (optional), first and last day | everybody (actor principle) |

Two families, one extension point each:

- **Stored kind**: one variant of `Kind` plus its `Shape` in `kind.rs` (which of title and resident are required, optional or forbidden, whether it lasts several days, whether it can be ticked, whether it can repeat). Rows share the table `m_calendar_entry`; `kind` is plain text, so no migration. The API exposes the shape per kind (`kinds[].shape`), so the frontend form is generic.
- **Derived kind**: one variant plus one function in `derived.rs`, called by `derived::collect`. It gets core data (the `ResidentsReader`), returns entries without id.

The frontend adds, per new kind, an icon in `describe.ts` and the texts in `messages/de.json` (`kind.*`, `entry.*`, `form.title.*`, `config.kinds.items.options.*`).

One instance = one calendar. Several instances are independent.

## Configuration

```yaml
kinds:            # which kinds this calendar offers; default: all
  - todo
  - birthday
  - absence
```

`CONFIG_VERSION = 1`; `{}` is valid (all kinds), `kinds: []` is valid (an empty calendar that says so). The set is shown by the generic config form as a group of checkboxes (`uniqueItems`). Complete example: `backend/modules/calendar/examples/config.yaml`.

## Rules

1. **CA1** A stored entry is checked against the `Shape` of its kind: `title` and `resident_id` are `required` or `not_allowed` as the shape says; a title is trimmed, an empty one counts as none, at most 100 characters (`out_of_range`). A kind without a shape (derived) is `not_allowed`.
2. **CA2** A single-day kind has `ends_on = starts_on` (`not_allowed` otherwise; `ends_on` defaults to `starts_on`). A multi-day entry has `ends_on ≥ starts_on` and lasts at most 366 days (`out_of_range`). All violations are returned together with their paths.
3. **CA3** Creating a kind that the calendar does not offer, or that is derived, is `422 calendar_kind_unavailable`. The same applies to changing or deleting a stored entry whose kind was switched off.
4. **CA4** `PATCH /entries/{id}` changes `title`, `starts_on`, `ends_on`, `done`; omitted fields stay. Moving a single-day entry moves it as a whole. The resident and the kind never change. `done: true` stores today's tenant-local day (T5) unless already ticked, `false` clears it; `done` on a kind that cannot be ticked is `not_allowed`.
5. **CA5** `GET /entries?from&to` returns what touches the days `from..=to` (both included): stored entries with `starts_on ≤ to ∧ ends_on ≥ from`, plus derived ones. `to ≥ from`, at most 366 days (`422`, path `to`).
6. **CA6** Entries are ordered by first day, then kind (`todo`, `birthday`, `absence`), then text and resident.
7. **CA7** A resident has a birthday on a day when they have a birth date, live in the flat on that day (`entry_date ≤ day < exit_date`, the exit day is free) and have turned at least one year. The entry carries the age turned.
8. **CA8** A birthday on 29 February is celebrated on 28 February in years that are not leap years.
9. **CA9** Authorization: `GET` is `Read`, `POST`, `PATCH` and `DELETE` are `Act`: every actor may enter and change every entry ([actor principle](roles-and-permissions.md#the-actor-principle)). **For whom** comes from the context: `resident_id` of an absence may be left out and is then the actor's own resident (`ctx.actor().resident()`); a kiosk or a user without link must name one (`422` on `resident_id`, `required`). The UI does not ask a linked user and asks a kiosk. Responses carry `can_edit` / `can_complete` per entry (stored entries; ticking only for kinds that can be ticked) and, per kind, `can_create` and the residents it can be entered for (P5). Derived entries have `can_edit = false`. The residents of a kind are those living in the flat today, so the picker offers nobody else ([V1](residents.md#who-is-shown)); entries name their resident with the real name, also after moving out (V4).
10. **CA10** Every write audits `calendar.entry.created|updated|deleted` with the entry as entity and its resident as subject, and publishes `instance.data_changed`.

11. **CA11** A kind whose shape is `repeatable` (todos) may be created with a `recurrence` rule: `frequency` (`daily`, `weekly`, `monthly`), `interval` (1–30, every n-th unit) and an optional `until` day. `interval` outside 1–30 and `until` before the first day are `out_of_range` at `recurrence.interval` / `recurrence.until`; a rule on a kind that cannot repeat is `not_allowed` at `recurrence`.
12. **CA12** A series is its rule (`m_calendar_series`) plus one ordinary single-day row per occurrence (`series_id`), all created with the first one. The days are counted from the first day, up to `until` or 12 months after the first day, whichever comes first, at most 366: daily every n days, weekly on the weekday of the first day, monthly on its day of the month (the last day of shorter months, never drifting: 31 Jan → 28 Feb → 31 Mar). There is no job that extends a series later.
13. **CA13** `PATCH` and `DELETE` of an occurrence take a `scope`: `this` (default), `this_and_future` (this and every later occurrence of the series) or `series` (all). Text and day changes reach every entry in scope; a moved day moves each of them by the same number of days. Ticking (`done`) is always only the entry itself. `scope` on a single entry has no effect. A series without occurrences left is removed. Changing or deleting with scope `this` keeps the entry in its series, so a later `series` change still reaches it.

14. **CA14** `PATCH` may carry a `recurrence` to make a *single* entry repeat: it becomes the first occurrence (on its possibly changed day) of a new series, rule checked as in CA11. On an entry that already belongs to a series it is `not_allowed` at `recurrence`; the rule of an existing series is not changed, delete it and enter it anew.

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/instances/{id}/entries?from=&to=` | Read – `{today, kinds: [{kind, can_create, residents: [{id, name}], shape}], entries: [{id, kind, title, starts_on, ends_on, resident_id, resident_name, age, done_on, series_id, recurrence: {frequency, interval, until}?, can_edit, can_complete}]}` |
| POST | `/instances/{id}/entries` | shared + `Act` for the entry's resident; `{kind, title?, resident_id?, starts_on, ends_on?, recurrence?}` → 201 (the first occurrence) |
| PATCH | `/instances/{id}/entries/{eid}` | `Act` for the entry's resident; `{title?, starts_on?, ends_on?, done?, scope?, recurrence?}` |
| DELETE | `/instances/{id}/entries/{eid}?scope=` | `Act` for the entry's resident → 204 |

Error codes: `calendar_kind_unavailable` (422); validation problems use `validation_failed` with the codes of CA1–CA2.

## Table

`m_calendar_entry (instance_id, kind, title, starts_on, ends_on, resident_id, done_on, series_id)` and `m_calendar_series (instance_id, frequency, interval_count, until)` (an occurrence points at its series, `on delete cascade`), both FORCE RLS, `check (ends_on >= starts_on)`, index `(tenant_id, instance_id, starts_on)`. No foreign key to residents (modules do not depend on core tables).

## Widget and tile

**Widget** (detail view): one month as a plain list (*implemented*). On top a stepper (month and year, arrows, "Heute" only away from the current month), below it "Eintragen" (full width on phones; only when something can be entered). Then the days that have entries, in date order, each with a heading ("Heute", "Morgen", else "Mi., 9. Dezember") and its rows, separated by hairlines. Every entry appears once, on its first day but not before the first of the month; a longer one says "bis …". The current month starts at today: an entry still running is listed under today, todos from before today that are open, or were ticked today (so they do not vanish on tap; without the badge), form a first group "Überfällig" (their rows name the day), and what else is over in the month is behind "Frühere anzeigen" / "Frühere ausblenden". Other months show all their days. With nothing (ahead) in the month one sentence says so. The current month is queried from the first day of the month three months before, so overdue todos reach back that far (within the 366 days of CA5); nothing else of those months shows. Other months query only themselves. A repeating todo is overdue once: only its newest occurrence that has begun counts, so missed earlier ones are not listed again in the current month; ticking it ticks that occurrence only, the others stay open in the data and show in their own month. Todos have a checkbox (optimistic, rollback toast), birthdays and absences an icon; a pencil opens the entry for changing or deleting (confirmation names it). "Eintragen" opens one dialog (starting on today, or on the first of another month; buttons in the dialog footer); the kind select appears when more than one kind can be entered, the fields follow the kind's shape. A kind that can repeat offers "Wiederholen" as one choice like Apple's calendar (never, daily, weekly, every 2 weeks, monthly) and, once chosen, an optional "Endet am" day; the API itself accepts any interval from 1 to 30. Changing an entry of a series asks "Gilt für" (this, this and all following, the whole series); the delete confirmation says which are removed. An entry that does not repeat yet offers the same "Wiederholen" choice when changed. States: loading skeleton, empty calendar (no kinds), error with retry, stale notice. Pure query range and grouping: `agendaPath`, `planAgenda` in `frontend/modules/calendar/entries.ts`.

**Tile** (display-only, see [tiles](tiles.md)): all eight sizes, ordered groups (`groupFill="order"`). Data: queried from the same reach back as the widget's current month (first of the month three months before) to 13 days after today; shown are the overdue todos (open, day passed; a repeating one once, its newest occurrence that has begun, like the widget) and the entries of the next 14 days that are not done (small sizes still show only today, the later horizons fill the large sizes). An entry that began earlier counts as today; what else is over is left out. Pure grouping: `frontend/modules/calendar/tile-plan.ts`.

| Part | Content |
|---|---|
| `figure` | number of entries in the today group, overdue todos included (0 when only later entries exist), caption "Einträge heute", with overdue todos "Heute und überfällig"; `1x1` only |
| `summary` | "{count} heute", with overdue todos led by "{count} überfällig" ("1 überfällig · 2 heute"); with nothing today and nothing overdue "Heute nichts geplant" |
| `lines`, groups | groups "Heute", "Morgen" (tomorrow), "Nächste Tage" (days 2–6, not a calendar week), "Demnächst" (days 7–13), empty groups dropped. Every row of a group has the same shape: the day shows once, in the heading when it names one day, else as `lead`; `primary` the entry text, `secondary` the muted detail of the widget (repeat rule, age, reason, end of an absence). "Heute" lines have no `lead`. Overdue todos open the "Heute" group, oldest first, in the same shape: their own short day leads the detail ("Mo., 23.11. · Alle 3 Tage", like the widget's overdue rows), `trailing` the warning badge "Überfällig", which shows in every size (TL13). Other lines: `lead` "morgen" (marked `leadIsGroup`, hidden under the "Morgen" heading) or the short day |
| sizes | `1x1` the figure; one-high sizes and `1x2` show only the first group without heading (today, or the next day with entries, labelled by its day lead); two-high sizes from two wide show the groups in order, later ones with the rows left over (tiles TL12–TL14) |
| `message` | calendar unreachable; nothing overdue and nothing in the next 14 days (replaces the whole tile, also at `1x1`) |

## Golden test cases

| # | Given | Expected |
|---|---|---|
| CG1 | birth date 1998-11-25, range November 2026 | birthday 25.11., age 28 |
| CG2 | range ends or starts on the birthday | included |
| CG3 | range over New Year | birthdays of both years |
| CG4 | no birth date | none |
| CG5 | moved in after, moved out on, or lives there on the day | only residents living there that day |
| CG6 | born 29 February | 28 Feb in 2026, 29 Feb in 2028 |
| CG7 | year of birth | no birthday before the first one |
| CG8 | absence 28.10.–03.11. | listed in October and in November |
| CG9 | member enters an absence for another resident | 403 |
| CG10 | `kinds: [todo]`, absence or birthday created | 422 `calendar_kind_unavailable` |
| CG11 | todo without text | 422 `required` at `title` |
| CG12 | todo with `ends_on` after `starts_on` | 422 `not_allowed` at `ends_on` |
| CG13 | weekly todo from Thu 5.11. until 26.11. | four occurrences on the Thursdays |
| CG14 | monthly from 31.12. | 31.12., 31.1., 28.2., 31.3. (no drift) |
| CG15 | no `until` | occurrences up to 12 months after the first day, at most 366 |
| CG16 | `interval` 0 or 31, `until` before the first day, rule on an absence | 422 |
| CG17 | title changed with `this_and_future` on the 2nd of four | occurrences 2–4 renamed, the 1st unchanged |
| CG18 | day moved with `series` | every occurrence moves by the same days |
| CG19 | ticked with `series` | only that occurrence is ticked |
| CG20 | deleted with `this_and_future`, then `series` | later ones gone, then all and the series row |
| CG21 | single todo changed with a `recurrence` | the entry is the first occurrence, the rest follows; again on it: 422 |

CG1–CG7 and the rules CA1–CA2 are table tests in `backend/modules/calendar/src/{derived,domain}.rs`, CG13–CG16 (CA11–CA12) in `src/recurrence.rs`; CG8–CG12, CG17–CG21, CA9 and tenant isolation run against a real PostgreSQL in `tests/database.rs` (ignored without `FLUR_TEST_DATABASE_URL`); config, schema and route actions in `tests/module.rs`.

## Source map

| Topic | Path |
|---|---|
| Config (*implemented*) | `backend/modules/calendar/src/config.rs` |
| Kinds and shapes (*implemented*) | `backend/modules/calendar/src/kind.rs` |
| Rules CA1–CA2, CA5–CA6 (*implemented*) | `backend/modules/calendar/src/domain.rs` |
| Repeat rules CA11–CA12 (*implemented*) | `backend/modules/calendar/src/recurrence.rs` |
| Derived kinds CA7–CA8 (*implemented*) | `backend/modules/calendar/src/derived.rs` |
| SQL (*implemented*) | `backend/modules/calendar/src/store.rs` |
| Routes, errors, capabilities CA3–CA4, CA9–CA10, CA13 (*implemented*) | `backend/modules/calendar/src/routes.rs` |
| Migrations | `backend/modules/calendar/migrations/20261121100000_init.sql` |
| Widget, tile, dialogs (*implemented*) | `frontend/modules/calendar/{Widget,Tile,EntryDialogs}.tsx`, `tile-plan.ts` |
| Day arithmetic, entry helpers and list grouping, kind icons | `frontend/modules/calendar/{days,entries,describe}.ts` |
| Frontend tests | `frontend/modules/calendar/__tests__/` |
