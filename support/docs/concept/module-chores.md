# Module: chores

Design notes for the cleaning plan (UI: "Putzplan"). Code: `backend/modules/chores/` (config, domain, stored rounds, routes *implemented*), `frontend/modules/chores/` (widget, tile, config form, catalog *implemented*). Related: [module-system](module-system.md), [roles-and-permissions](roles-and-permissions.md), [time-handling](time-handling.md), [module-config](module-config.md).

## Mental model

A plan has **tasks** and **rounds**. A round is a fixed number of days that starts on a chosen weekday ("Wednesday to Wednesday" = start Wednesday, 7 days). At the start of a round the due tasks are handed to people, each task to one person; when the round ends it moves on to the next person. A task that is not done in its round can still be done during a **catch-up window** of a few days; after that it counts as missed.

```
round n-1 : Wed 11.11. ──────────────► Tue 17.11. │ catch-up until Thu 19.11.
round n   :                Wed 18.11. ─────────────► Tue 24.11. │ catch-up until Thu 26.11.
                           ▲ today (Fri 20.11.): open tasks of round n, catch-up tasks of round n-1
```

One instance = one plan. Several instances (kitchen plan, stairwell plan) are independent.

**The plan is the instance config.** Rhythm and tasks are edited by the administration in the module's settings like any module config, also while the module is switched off, and validated when it is enabled or saved enabled ([module-config](module-config.md), rule C10). Everybody reads the plan and ticks off tasks. A task needs just a name; there are no default tasks, the administration defines their own. Config changes apply from the next round on, except that new tasks are handed out in the running round at once where the wheel has room (CH9).

### Who does a task

People keep their place, the tasks move: the plan is a wheel that turns one seat every round, so every task goes to the next person each time. Two settings shape the plan:

- **Tasks per person** (plan-wide, `tasks_per_person`, default 1): how many places a person has in the wheel. With more tasks than places (residents × tasks per person) tasks take turns sitting out; with fewer, people take turns having less to do or a round off.
- **How often** (per task, `every_periods`): 1 = every round, in the wheel. A rarer task (2 = every second round, 4 = every fourth) comes on top of the wheel, outside the limit, and has its own turn: each time it goes to the person after the one who had it last.

There are no fixed persons, no shared tasks and no "anybody" tasks: one way to do things.

## Configuration

```yaml
start_weekday: wednesday     # day a round starts
length_days: 7               # 1–56; 7 = Wednesday to Tuesday, handover Wednesday
catch_up_days: 2             # 0–28; 0 = no catching up
tasks_per_person: 1          # 1–10; most weekly tasks one person gets per round
tasks:
  - key: kitchen             # [a-z0-9-]{1,40}, stable, unique
    name: Küche              # 1–60 characters
    description: Herd, Arbeitsfläche und Boden   # optional, ≤ 200
    every_periods: 1         # 1–52; due every n-th round
```

`CONFIG_VERSION = 1`; every field has a default, `{}` is a valid empty plan, and a new instance starts enabled. Validation codes: `out_of_range`, `invalid_format`, `required`, `duplicate`, `too_many` (≤ 50 tasks). Complete example: `backend/modules/chores/examples/config.yaml`.

## Rules

1. **CH1** Rounds are `[start, end)` and follow each other without gaps or overlaps. The rhythm forms a grid: the anchor is the first `start_weekday` on or after 2026-01-05, so whole-week rounds start on that weekday; grid round `n` starts `n × length_days` days after it (negative `n` before it). **Stored rounds are the truth**: they keep their dates when the rhythm changes. The round after one ending on day `e` starts on `e` and ends at the first grid boundary after `e`; if less than half a round (`length_days / 2`, rounded up) would be left, one round length later. So a change of `start_weekday` or `length_days` applies from the next round on, with one shorter or longer transition round, then back on the grid. Without any stored round the current one is the grid round containing today. Day arithmetic on dates only (T3), "today" is the tenant's local date.
2. **CH2** The last day of a round is `end − 1`; `end` is the first day of the next round (the handover day).
3. **CH3** Status of a task: `done` (done before `end`), `done_late` (done on or after `end`), `open` (not done, `today < end`), `catch_up` (not done, `today < end + catch_up_days`), `missed` (otherwise). `catch_up_days = 0` means no catching up. `catch_up_until = end + days − 1` (last day) or `null`.
4. **CH4** A task can be ticked off or reopened from the first day of its round until the end of the catch-up window (`409 chores_not_started`, `409 chores_window_closed`). Ticking a done task is `409 chores_already_done`, reopening an open one `409 chores_not_done`. Afterwards the round is history.
5. **CH5** A task with `every_periods: 1` is due in every round. A rarer one is due in a round iff it was never handed out, or at least `every_periods` rounds lie between its latest hand-out and the round. They are counted from the dates, not from grid slots: the days between the two round starts divided by the length of the round in question (its own dates, so a running round is not touched by a rhythm change), rounded, at least 1; a task handed out in the round itself (0) is not due again in it.
6. **CH6** The wheel holds the tasks due every round, in plan order. Its people are the residents living in the flat on the round's first day, ordered by `(entry_date, id)`. There are `places = people × tasks_per_person` places and `seats = max(tasks, places)` seats. In the round with turn `t` (the number of stored rounds before it; planned rounds count on) the `k`-th task (from 0) sits on seat `(k + t) mod seats`. A seat `s < places` belongs to person number `s mod people`; a task on any other seat sits this round out. A place without a task means that person has less to do.
7. **CH7** A rarer task that is due goes to the first resident living in the flat after its latest holder, in the order of all residents `(entry_date, id)`; a task that was never handed out starts at its position in the plan. It does not count towards `tasks_per_person`.
8. **CH8** Past and current rounds keep their holders; the response names them with their real name, also after they moved out (`resident_name`, [V4](residents.md#who-is-shown)). Moving in or out, adding, removing or reordering tasks, changing a task between every round and rarer, and changing `tasks_per_person` re-arrange the wheel from the next round on, so the first round after such a change need not continue the previous one.
9. **CH9** Rounds are **materialized when first read** (`GET /overview`): the dates of a round are stored in `m_chores_round`, also when nothing is due in it, its hand-out in `m_chores_assignment`; neither is recomputed. Roster changes therefore affect only rounds that are not stored yet. A stored round is all rows of both tables with the same `period_start`; it ends with the latest `period_end` of them (rounds materialized before `m_chores_round` exist through their assignments only). A plan that never had tasks stores no rounds, so its rhythm applies at once. The current round is the stored round with the latest start (up to today) while it runs; afterwards the rounds follow its end (CH1) until one contains today. Rounds missed during a pause (the app was not opened) are filled in, at most 12, oldest first, so the turn stays in order. The current round is completed on every read, with its stored dates: a task added mid-round, or room created by a higher `tasks_per_person`, is handed out at once if the person of its seat ([CH6]) has room, otherwise from the next round on.
10. **CH10** Ticking is `Act` ([actor principle](roles-and-permissions.md#the-actor-principle)): every actor may tick or reopen any task, whoever it is assigned to; no "who are you?" is asked, the task already names its resident (R6–R8). The audit records the actor (user id or kiosk id) and the task's resident as subject. Responses carry `can_complete` / `can_reopen`: the task is inside its round or catch-up window (P5). The tiles show the own tasks of an actor with a linked resident and all tasks otherwise (a kiosk).
11. **CH11** Ticking stores the tenant-local completion day (T5) and the instant. Both writes audit `chores.assignment.completed|reopened` with the assignment as entity and its resident as subject, and publish `instance.data_changed`.
12. **CH12** The overview returns **one round**, selected by `offset` (0 = current, negative = past, positive = future, −26…26). Offset `−n` is the `n`-th stored round before the current one (also one without tasks), with its stored dates; `has_previous` says whether an earlier stored round exists than the one shown (planned rounds: always `true`). Beyond the oldest one the answer is an empty round of `length_days` right before it. Future rounds follow the current one (CH1) and are **computed on the fly** from the stored state with the same hand-out ([CH5–CH7]) and never stored (`planned: true`, id nil, nothing can be ticked), so they follow roster and config changes until they become current. The tiles read the current round and the one before it (`offset=-1`): open tasks of the current and catch-up tasks of the previous round are counted. In every round the tasks are listed by their resident in rotation order ([CH6]), then in plan order, so everybody keeps their place and the tasks move down from round to round. Current and planned rounds also name who and what rests: `free`, the people living in the flat on the round's first day without a task, and `skipped`, the tasks due every round that nobody has. Both are empty for past rounds.

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/instances/{id}/overview?offset=n` | Read – the current round, the `n`-th stored one before it or the `n`-th planned one (default 0, −26…26, CH12); `{today, catch_up_days, no_tasks, period: {start, last_day, catch_up_until, current, planned, has_previous, assignments: [{id, task_key, task_name, description, resident_id, resident_name, status, done_on, can_complete, can_reopen}], free: [name], skipped: [task name]}}` |
| GET | `/instances/{id}/history?from=&to=` | Read – stored rounds touching `from..=to` (never plans or stores; read by `analytics`): `{today, catch_up_days, items: [{task_key, task_name, resident_id, period_start, last_day, done_on, done_at}]}`, oldest first, at most 20 000 rows; `to ≥ from` (`422`, path `to`) |
| POST | `/instances/{id}/assignments/{aid}/complete` | `Act` for the assignment's resident |
| POST | `/instances/{id}/assignments/{aid}/reopen` | same |

Error codes: `chores_already_done`, `chores_not_done`, `chores_not_started`, `chores_window_closed` (all 409).

## Table

`m_chores_assignment (instance_id, task_key, period_start, period_end, resident_id, done_on, done_at)`, unique `(instance_id, task_key, period_start)`. No foreign key to residents (modules do not depend on core tables).

`m_chores_round (instance_id, period_start, period_end)`, unique `(instance_id, period_start)`: one row per materialized round (CH9).

Both carry `tenant_id` with FORCE RLS and are deleted with their instance.

## Widget and tile

**Widget** (detail view): one round at a time, opening on the current one, with a stepper: arrows to the previous (disabled without an earlier round) and next round around the round's title, range and "Nachholen bis …" (future rounds say "Vorschau, kann sich noch ändern"), and "Zur aktuellen Runde" while elsewhere. The tasks as a list in the order of the overview (CH12): checkbox, task name, muted line with the person, done/late date and description; long texts wrap; own tasks use the "yours" highlight; status words only for `catch_up` ("Nachholen", warning) and `missed` ("Verpasst", danger). Below the list one muted line each, only when not empty: "Frei: …" and "Setzt aus: …" (CH12). Ticking is optimistic with rollback toast. States: loading skeleton, empty ("no tasks yet"), error with retry, stale notice.

**Config form** (administration): "Rhythmus" (new round begins on a weekday, a round lasts n days with the preview "Eine Runde läuft von Mittwoch bis Dienstag", catch-up switch and days, tasks per person and round; a hint says that rhythm changes apply from the next round on and the running and earlier rounds stay) and "Aufgaben" (one editable entry per task with name, description and "Alle … Runden": a row from 640 px, a stacked block below; a button to add a task, a trash button per task). Keys are generated from the name and never shown. The widget has no editing controls; an empty plan says that the administration creates the tasks.

**Tile** (display-only; all eight sizes; rules in [tiles](tiles.md)). Counts and lists the open tasks of the current round plus the `catch_up` tasks of the round before (offset −1, catch-up ones first), the caller's own (an actor with a linked resident) or all (a kiosk). The figure is yellow (`warning`) while at least one task has to be caught up:

| Tile content | Value |
|---|---|
| `figure` | number of open and catch-up tasks, caption "Aufgaben offen"; `1x1` only |
| `summary` | "{n} offen" |
| `lines` | one per open task, in the order of the overview: `primary` = task name, `secondary` = the person's display name, only when showing everyone (kiosk) |
| `facts`, `group` | none |
| `message` | unreachable: "Putzplan nicht erreichbar"; no tasks at all: "Keine Aufgaben."; nothing open: "Alles erledigt." |

## Golden test cases

| # | Given | Expected |
|---|---|---|
| CG1 | start Wednesday, 7 days, today Fri 2026-11-20 | round Wed 18.11. – Tue 24.11., end 25.11. |
| CG2 | 14 days from Monday, today 2026-11-20 | round 09.11. – 22.11. |
| CG3 | catch-up 2 days, round ends Tue 24.11. | Tue open, Wed/Thu `catch_up`, Fri `missed`; done on Wed `done_late` |
| CG4 | catch-up off | Wed 25.11. already `missed` |
| CG5 | 3 tasks, 3 residents | everybody has one, all move on each round |
| CG6 | 4 tasks, 2 residents, 2 tasks per person | everybody gets two, all move on each round |
| CG7 | a resident moves out | the wheel has one place less, nobody doubles while another is free |
| CG8 | 3 tasks, 2 residents, 1 task per person | one task sits out each round, in turn |
| CG9 | newcomer between two residents | joins a rare task's turn at their place |
| CG10 | nobody living in the flat | no assignment |
| CG11 | task already handed out in the round | not planned again |
| CG12 | `every_periods: 2`, last handed out in round 1 | due again from round 3; a new task is due at once |
| CG13 | task added mid-round | goes to the person of its seat |
| CG14 | round full | no more tasks until `tasks_per_person` is raised |
| CG15 | start weekday or length changed while a round runs | the round stays; one transition round to the grid (Wed→Mon: 5 days; Wed→Fri: 9 days; 7→14, 14→7 alike), then grid rounds |
| CG16 | rhythm unchanged | the following rounds and the round counting equal the grid |
| CG17 | long pause | the 12 latest missed rounds, gapless up to the current one |
| CG18 | 7 → 28 days, two tasks handed out in different weeks | both due again, an `every_periods: 2` task is not |
| CG19 | task handed out in the running round, any rhythm | not due again in it |
| CG20 | earlier rounds, also overlapping ones of a former change | offset `−n` is the `n`-th stored round, `has_previous` until the oldest |
| CG21 | 7 → 1 day while an empty round runs, `every_periods: 2` task handed out the week before | not due in the running round, due in the next one |
| CG22 | tasks move on between rounds | listed by resident in rotation order, several tasks of one person in plan order, unknown holders last |
| CG23 | more tasks than people, fewer, two per person with places or tasks left over | every task moves one seat per round; surplus tasks and rounds off go in turn |
| CG24 | 3 weekly tasks and one every 4th round, 4 residents | the rare one comes on top and goes to the next person each time |
| CG25 | stored rounds of different lengths | the turn grows by one per stored round |
| CG26 | a round with people or weekly tasks left over | they are named as resting; a rare task that is not due is not |

CG1–CG26 are table tests in `backend/modules/chores/src/domain.rs`; CH1 and CH9–CH12 are exercised against a real PostgreSQL by `tests/database.rs` (ignored without `FLUR_TEST_DATABASE_URL`); route actions and config validation by `tests/module.rs`.

## Source map

| Topic | Path |
|---|---|
| Config, validation (*implemented*) | `backend/modules/chores/src/config.rs` |
| Rounds, status, catch-up window, hand-out, listing order CG1–CG26 (*implemented*) | `backend/modules/chores/src/domain.rs` |
| SQL, lazy materialization CH9 (*implemented*) | `backend/modules/chores/src/{store,materialize}.rs` |
| Routes, errors, capabilities CH10–CH11 (*implemented*) | `backend/modules/chores/src/routes.rs` |
| Migrations | `backend/modules/chores/migrations/20261120100000_init.sql`, `backend/modules/chores/migrations/20261201100000_rounds.sql` |
| Tests | `backend/modules/chores/tests/{module,database}.rs` |
| Widget, tile, optimistic helpers (*implemented*) | `frontend/modules/chores/{Widget,Tile}.tsx`, `overview.ts` |
| Config form (*implemented*) | `frontend/modules/chores/ConfigForm.tsx`, `config.ts` |
| Frontend tests | `frontend/modules/chores/__tests__/chores.test.tsx` |
