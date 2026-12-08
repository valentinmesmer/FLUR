# Residents

Design notes for the core domain shared by all modules: residents, occupancy, birthdays. Code: `backend/crates/core/src/residents/` (*implemented*, see status below). Related: [module-system](module-system.md#hooks), [roles-and-permissions](roles-and-permissions.md), [ADR-018](../arc42/09-architecture-decisions.md#adr-018--residents-and-accounts-are-separate).

There are no rooms: a flat knows only who lives there and when. The schema has no room table.

## Mental model

```
resident ──< residency [entry_date, exit_date)  (one row per stay)
   │
   ├── birth_date
   └── ◄── membership.resident_id ── app_user
```

Residents are domain people, accounts are logins. A resident needs no account. Every new access is linked to a resident, except a tenant admin's, which may be created without one.$1The residents page shows per resident whether an access exists and invites those without one; an invitation can also create the resident. Birthdays live in the core because several modules need them.

## Table

```sql
create table resident (
  id          uuid primary key default gen_random_uuid(),
  tenant_id   uuid not null references tenant on delete cascade,
  first_name  text not null check (length(trim(first_name)) > 0),
  last_name   text not null check (length(trim(last_name)) > 0),
  nickname    text,
  birth_date  date,
  unique (tenant_id, id)
);

-- One row per stay; a resident can move out and move in again (E10).
create table residency (
  id          uuid primary key default gen_random_uuid(),
  tenant_id   uuid not null references tenant on delete cascade,
  resident_id uuid not null,
  entry_date  date not null,
  exit_date   date,                                  -- exclusive
  foreign key (tenant_id, resident_id) references resident (tenant_id, id) on delete cascade,
  check (exit_date is null or exit_date >= entry_date)
);
-- at most one open stay per resident (unique index on (tenant_id, resident_id) where exit_date is null)

-- resident, residency: FORCE RLS
```

Display name: `nickname ?? first_name`. The API shows `entry_date` (first entry), `exit_date` (exit of the latest stay) and all `stays`. Resident order everywhere: `(entry_date, id)` with the first entry.

## Occupancy

`occupies(r, d) = some stay s of r with s.entry_date ≤ d ∧ (s.exit_date is null ∨ s.exit_date > d)` – the move-out day is free, the gap between two stays is not occupied.

## Who is shown

One rule for every module, so that the flat only sees the people who live there. A resident is **present** when `occupies(r, today)` in the tenant's time zone; moved-out and not-yet-moved-in residents are not present. The backend is the source of truth for "present" (**V5**): server-side lists use `ResidentsReader::active_on(ctx.today())`, the frontend hook `useResidents()` returns the same set for pickers.

1. **V1** *Pickers.* Every select, checkbox list, radio and person picker in a module (and in a module's config form) offers only present residents. A form that edits an existing record keeps the residents it already references selected and visible, also when they are not present, so saving never drops them silently; a non-present resident is never offered for a new choice.
2. **V2** *People lists.* Every per-person list or rotation (balances, statistics rows, chore rotation, tiles) contains only present residents.
3. **V3** *Open items.* A non-present resident stays in a list only while something is open for them: in `expenses` their balance is not 0 (muted marker "ausgezogen", settling with them keeps working); in `chores` a task of the current round that is not done. Anything else about them is history.
4. **V4** *History keeps real names.* Past records (old assignments, entries, absences) always show the resident's real display name. The module resolves it server-side from `ctx.residents().list()` (which includes everybody) and returns it next to the id (`resident_name`, `payer_name`, share `name`); the browser never looks names up among the present residents.
5. **V5** *Backend decides.* See above. Writes stay permissive: any resident of the tenant is accepted (so a debt with a moved-out person can be settled), the UI is the gate for V1. The `analytics` report is the one opt-in history view: "Ausgezogene einschließen" lists the others too, marked "ausgezogen".

### Golden test cases

| # | Given | Expected |
|---|---|---|
| VG1 | R moved out yesterday | not in any picker (calendar `kinds[].residents`, expenses dialog) |
| VG2 | R moves in tomorrow | not in any picker, not in the chore rotation |
| VG3 | R moved out, balance −3,00 € | listed in the balances with "ausgezogen"; "Als bezahlt eintragen" works |
| VG4 | R moved out, balance 0 | not listed in the balances |
| VG5 | old chore assignment or absence of R, who moved out | shows R's real name |
| VG6 | editing an old expense with a participant R who moved out | R stays selected, saving keeps R |

VG3 and VG4 are `domain::listed` table tests and `tests/database.rs` of `expenses`; VG1 and VG5 for the calendar in `tests/database.rs`; VG5 and V5 for chores in `tests/database.rs`; VG1, VG3, VG5 and VG6 in the Vitest files of `expenses` and `chores`. *implemented*.

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/tenants/{t}/residents?active_on=YYYY-MM-DD` | Read |
| POST | `/tenants/{t}/residents/move-in` | Manage |
| POST | `/tenants/{t}/residents/{id}/move-in` | Manage |
| POST | `/tenants/{t}/residents/{id}/move-out` | Manage |
| PUT | `/tenants/{t}/residents/{id}/stays` | Manage |
| PATCH | `/tenants/{t}/residents/{id}` | `Act{Some(id)}` for `nickname`, `birth_date`; Manage for the names |

## Rules

1. **E1** Move-in requires non-empty names and a valid `entry_date` (422 otherwise).
2. **E4** The core calls `residency_guard` of every enabled module instance; the first rejection is returned with its module code.
3. **E5** Move-out: `exit_date` of the latest stay defaults to today, must be ≥ its `entry_date`; always allowed otherwise.
4. **E6** Stays change via move-in/move-out, or are corrected as a whole with `PUT …/{id}/stays` (Manage): the list replaces all stays, needs at least one, is sorted by entry day, every `exit_date ≥ entry_date` (B5), each stay ends on or before the next one starts, only the last may be open (422 `stays` / `exit_date` / `entry_date`). No module guard runs and no `on_resident_changed`; `residents.changed` is published and the audit action is `residents.resident.stays_updated`. PATCH never changes stays.
5. **E10** A known resident moves in again with a new stay (`POST …/{id}/move-in`, same guards as E4): every earlier stay must have ended on or before the new `entry_date` (the exit day itself is free). A running stay is `already_living`, an overlap `overlaps_stay` (422 on `entry_date`).
6. **E9** After every residency change the core calls `on_resident_changed` on all enabled instances and publishes `residents.changed`.

A member's access ends with the residency: from the move-out day on, the linked member account can no longer enter the flat ([roles and permissions](roles-and-permissions.md#rules), P9). The membership and the IdP account stay as they are, so moving in again restores the access. A tenant admin keeps access after moving out, until another admin demotes or removes them.

## Golden test cases

| # | Given | Expected |
|---|---|---|
| B1 | R1 `entry 2026-01-01`, no exit | occupies 2026-11-12 |
| B2 | R1 `exit 2026-11-16` | occupies 15 Nov, not 16 Nov |
| B5 | `exit_date < entry_date` | 422 |
| B6 | stay `2026-01-01` to `2026-06-01`, new stay from `2026-06-01` / `2026-09-01` | allowed |
| B7 | same, new stay from `2026-05-31` | 422 `overlaps_stay` |
| B8 | open stay, new stay | 422 `already_living` |
| B9 | edit stays to `[01-01, 06-01)` and `[06-01, open)` | allowed |
| B10 | edit stays so one starts before the previous exit, or an open stay is not last | 422 `overlaps_stay` |
| B11 | edit stays to an empty list | 422 `stays` |

## Status

*implemented* (T11): table and RLS (`backend/migrations/20261113100000_init.sql`), occupancy and rules E1, E5 (pure in `domain.rs`), move-in and move-out flows with `residency_guard` and audit (`service.rs`), `ResidentsReader` (`read.rs`), endpoints for the resident list, move-in, move-out and PATCH. Golden cases B1, B2, B5–B8 are unit tests in `domain.rs`. Stays live in `residency` (`backend/migrations/20261207120000_release.sql`); "moves in later" (entry in the future) is shown as such and not as moved out.

Move-in and move-out are wired in `routes.rs` through `Instances::tenant_context` and `hooks_dispatcher()`: `residency_guard` runs inside the request transaction, the commit goes through the context factory (`residents.changed` leaves after it), then `on_resident_changed` runs. Move-out takes a JSON body (`{}` for today). `ResidentsProvider` of the tenants area is backed by `read::CoreResidents`.

## Source map

| Topic | Path |
|---|---|
| Domain functions (occupancy, rules) | `backend/crates/core/src/residents/domain.rs` |
| SQL on the request transaction | `backend/crates/core/src/residents/repo.rs` |
| Residency flows | `backend/crates/core/src/residents/service.rs` |
| Module readers | `backend/crates/core/src/residents/read.rs` |
| Routes (residents, move-in/out) and hook dispatch | `backend/crates/core/src/residents/routes.rs` |
| `ResidentsProvider` for invitations and member links | `backend/crates/core/src/residents/read.rs` (`CoreResidents`) |
| Admin page | `frontend/app/t/[slug]/admin/residents/` (*implemented*, T18) |
| Own profile (*implemented*, T24) | `frontend/app/t/[slug]/profile/` (page), `frontend/components/profile/` (profile, `domain.ts` rules, `queries.ts`); tests `components/profile/*.test.*` |
