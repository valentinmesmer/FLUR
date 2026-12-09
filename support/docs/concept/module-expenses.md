# Module: expenses

Design notes for splitting shared costs (UI: "Ausgaben teilen", Tricount style). Code: `backend/modules/expenses/` (config, domain, store, routes; *implemented*), `frontend/modules/expenses/` (widget, tile, entry dialog, catalog). Related: [module-system](module-system.md), [roles-and-permissions](roles-and-permissions.md), [residents](residents.md), [time-handling](time-handling.md).

## Mental model

One instance = one shared pot ("WG-Kasse", "Urlaub Gardasee"). Several instances are independent. People in a pot are the flat's **residents**. Those who moved out stay in the balances only while their balance is not 0, so old debts stay visible and can be settled ([residents: who is shown](residents.md#who-is-shown), V3).

Everything is an **entry**: somebody paid an amount, and the amount is split into **shares** of residents. Three kinds:

- `expense` – "Anna paid 30 € for groceries, split between Anna, Ben and Cem".
- `transfer` – "Ben paid Anna 10 € back": the payer is Ben, the only share is Anna's with the full amount.
- `income` – "Anna received the 90 € deposit refund, which belongs to Anna, Ben and Cem": the mirror image of an expense. `payer_id` is the resident who *received* the money; every share is a part they owe to that resident's counterpart.

The balance of a resident is *paid − shares* for an expense or transfer and *shares − received* for an income. Positive = gets money back, negative = owes. The **settlement** turns the balances into a short list of transfers ("Ben zahlt Anna 10,00 €"). Recording a suggested transfer is an ordinary `transfer` entry; there is no separate "settle up" state.

### Scope (KISS)

| Now (MVP) | Later (the model leaves room for it) |
|---|---|
| Expenses with title, amount, payer, date | Percentages (new `split` value) |
| Split equally among chosen residents | Guests who are not residents |
| Split by shares ("2 parts") | Receipts / photos (needs core file storage) |
| Split by exact amounts per resident | Several currencies per pot, exchange rates |
| Transfers (pay back), also entered by hand | Recurring expenses (rent, internet) via a scheduled job |
| Incomes (deposit refund) split like an expense | CSV export, PayPal/IBAN payment links, notifications |
| Balances and settlement suggestions | Linking a shopping list purchase to an expense (needs a core hook) |
| Record a suggested settlement with one tap | Statistics per month in `analytics` |
| Statistics: total, paid and own share per resident | |
| Edit and delete entries, audit trail | |
| One currency per instance | |

## Configuration

```yaml
currency: EUR   # ISO 4217, one of the supported currencies (all with 2 decimals)
```

`CONFIG_VERSION = 1`; `{}` is valid (`EUR`), a new instance starts enabled. Supported: `EUR, CHF, GBP, USD, PLN, CZK, SEK, NOK, DKK`; anything else is `invalid_format`. Changing the currency does not convert amounts (the form says so). Complete example: `backend/modules/expenses/examples/config.yaml`.

## Rules

1. **EX1** Amounts are integers in minor units (`amount_cents`, `i64`), `1 ≤ amount ≤ 100 000 000` (1 000 000,00). No floats anywhere, also not in the frontend (parse the input string to cents).
2. **EX2** An entry has `kind` (`expense` | `transfer` | `income`, plain text checked by the application, so a new kind needs no migration), `title` (expense and income: 1–80 characters, required; transfer: optional), `amount_cents`, `payer_id` (resident; for an income the one who received the money), `spent_on` (tenant-local date, T3), `split` (`equal` | `shares` | `amounts`, kept so the dialog reopens in the same mode).
3. **EX3** Payer and every share's resident are residents of the tenant (`ResidentsReader::list`, moved-out residents allowed), else `422 unknown_resident` with the field path. A resident appears at most once in the shares (`duplicate`).
4. **EX4** `split: equal` takes `participants: [resident_id]` (≥ 1). The amount is divided `amount / n`; the remainder cents go one each to the first participants in the order `(entry_date, id)` of the resident list, so the result is deterministic and sums up exactly. Stored as resolved amounts.
4a. **EX4a** `split: shares` takes `weights: [{resident_id, weight}]` (≥ 1, `weight` an integer 1–100, each resident once; else `422 out_of_range` with the path `weights[i].weight`, `required`, `duplicate`, `unknown_resident`). Each part is `amount × weight / Σ weights` rounded down; the leftover cents (fewer than the number of parts) go one each to the first participants in the resident order of EX4. The weight is stored in the share row, so the dialog reopens with the same parts. `participants` and `shares` are `not_allowed` in this mode, and `weights` in any other.
5. **EX5** `split: amounts` takes `shares: [{resident_id, amount_cents}]` (≥ 1, each ≥ 0, at least one > 0); their sum must equal `amount_cents`, else `422 split_mismatch` (path `shares`).
6. **EX6** A `transfer` has exactly one share, for a resident other than the payer, with the full amount (`split: amounts`); else `422 invalid_transfer`.
7. **EX7** Balance of a resident = Σ amounts they paid − Σ their shares over all expenses and transfers, plus Σ their shares − Σ amounts they received over all incomes. The balances always sum to 0. Residents with no entries are not listed. **V3** A resident who does not live in the flat today is listed only while their balance is not 0 (`domain::listed`) and carries `moved_out: true`; the settlements are unaffected, they only involve non-zero balances.
8. **EX8** Settlement (pure, `domain::settle`): take debtors (balance < 0) and creditors (> 0), both sorted by absolute amount descending, ties by resident id; repeatedly let the largest debtor pay the largest creditor `min(|debt|, credit)`. Produces at most `n − 1` transfers, no transfer between two people who are both even. Deterministic.
9. **EX9** Writes are `Act` ([actor principle](roles-and-permissions.md#the-actor-principle)): every actor (user or kiosk) may create, change or delete any entry. The dialog preselects the actor's own resident as payer (`ctx.actor().resident()`, `useActor()` in the frontend). Audit `expenses.entry.created|updated|deleted` with the entry as entity and the payer as subject; every write publishes `instance.data_changed`.
10. **EX10** Changing an entry replaces it completely (kind cannot change: `422 not_allowed`, path `kind`). Deleting is a hard delete of the entry and its shares; the audit row keeps the trace.
11. **EX11** The entry list is newest first by `(spent_on desc, created_at desc, id desc)`, paged with the shared pagination (`?page=` ≥ 1, `?page_size=` 1–200, default 50; `api-conventions`). At most 10 000 entries per instance (`409 expenses_too_many_entries`).
12. **EX12** *(removed)* Entries have no category any more; migration `20261209100000_drop_category` dropped the column with its data.
13. **EX13** Statistics count expenses only (no transfers, no incomes): `total_spent_cents` is their sum; per resident `paid_cents` is what they paid ("von mir bezahlt") and `share_cents` what the expenses cost them, their own shares ("Meine Ausgaben"). Σ `paid_cents` = Σ `share_cents` = `total_spent_cents`.

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/instances/{id}/expenses/overview` | Read – `{currency, total_spent_cents, balances: [{resident_id, name, moved_out, balance_cents, paid_cents, share_cents}], settlements: [{from_id, to_id, amount_cents}]}`; `total_spent_cents`, `paid_cents` and `share_cents` count expenses only (EX13) |
| GET | `/instances/{id}/expenses/entries?page=&page_size=` | Read – `{items: [{id, kind, title, amount_cents, payer_id, payer_name, spent_on, split, shares: [{resident_id, name, amount_cents, weight}]}], page, page_size, total}`; `weight` is set for `split: shares` only |
| POST | `/instances/{id}/expenses/entries` | Act – `{kind, title?, amount_cents, payer_id, spent_on, split, participants?, shares?, weights?}` → 201 entry |
| PUT | `/instances/{id}/expenses/entries/{eid}` | Act – same body → 200 entry |
| DELETE | `/instances/{id}/expenses/entries/{eid}` | Act → 204 |

Paths carry the module type because the OpenAPI document merges all modules by relative path; its schemas are prefixed `Expenses` for the same reason (`ExpensesEntry`, `ExpensesOverview`, ...).

Display names come from the core resident list on the server, also for residents who moved out (V4): `name` in `balances`, `payer_name` and share `name` in entries. Field validation uses `ValidationErrors` (codes above); the module's own error code is `expenses_too_many_entries` (409).

## Tables

```
m_expenses_entry (id, tenant_id, instance_id, kind, title, amount_cents bigint, payer_id uuid,
                  spent_on date, split text, created_at, updated_at)
m_expenses_share (tenant_id, entry_id, resident_id, amount_cents bigint, weight int null,
                  primary key (entry_id, resident_id))
```

Both FORCE RLS (template `backend/crates/module-api/sql/rls_template.sql`); entry references `module_instance (tenant_id, id) on delete cascade`, share references `m_expenses_entry (tenant_id, id) on delete cascade`. Index `(tenant_id, instance_id, spent_on desc)`. No foreign key to residents (modules do not depend on core tables). Balances and statistics are computed per request with one aggregate query per resident and kind (no stored balance to drift). Migration: `20261122100000_init.sql`.

## Widget and tile

**Widget** (detail view), two tabs:

- **Salden** (default): one row per listed resident (V3, a muted "· ausgezogen" after the name of one who moved out) with balance ("bekommt 12,50 €" accent tone / "schuldet 8,00 €" danger tone / "ausgeglichen") and the muted line "bezahlt 30,00 € · Anteil 10,00 €" (own row: "Du · bezahlt …"); own row uses the "yours" highlight. Then "Statistik": "Gesamtausgaben", and for an actor with a resident "Meine Ausgaben" (own share) and "Von mir bezahlt". Below "So wird ausgeglichen": the settlements "Ben zahlt Anna" with the amount, each with a button "Als bezahlt eintragen" (creates the transfer, dated today, toast with undo = delete). Nothing to settle: "Alles ausgeglichen."
- **Ausgaben**: entries newest first (title, muted "Anna hat bezahlt · 3 Personen · 21.11.", amount right-aligned; transfers with the title or "Rückzahlung" and the muted line "Ben an Anna · 18.11.", incomes with the muted prefix "Einnahme · Ben hat erhalten …" and a "+" amount in the accent tone), "Mehr laden" for paging. Tap → edit dialog with a delete button (confirm dialog).

A primary "+ Eintrag" button opens the **entry dialog**: "Art" (RadioGroup *Ausgabe* / *Einnahme* / *Rückzahlung*, only for a new entry; the kind of an existing entry cannot change), title (not for a transfer; focused), amount (text input, `inputmode="decimal"`, parsed to cents; "12", "12,5", "12.50" and "1.234,56" are valid, "1,234" is not), **Few clicks for the usual case:** a new expense or income shows only kind, title and amount plus one muted summary line ("Anna hat bezahlt · heute · gleichmäßig auf 3 Personen", "… hat erhalten …" for an income) and an "Anpassen" button, so the standard entry is title, amount, "Eintragen". "Anpassen" reveals the details below. They are always shown when an entry is edited, for a transfer (amount, from, to, date are its whole point), for a kiosk (no own resident, the payer must be chosen) and as soon as a split error or a `422` on the split needs them. Details: date (DatePicker, default today), "Bezahlt von" (Select, default own resident; "Erhalten von" for an income; a transfer has "An" instead of the split), "Aufteilen" (RadioGroup *gleichmäßig* with a checkbox per resident living in the flat today, preselected (V1; when an entry is edited, residents it already involves stay in the list and selected, also if they moved out); *nach Anteilen* with a whole number 1–100 per resident, preset to 1, blank or 0 leaves somebody out (row dimmed, amount "–"), and next to each row the resulting amount, computed in the frontend with the backend algorithm of EX4a (`weightedShares` in `money.ts`); *Beträge* with an amount input per resident and the live remainder "noch 3,20 € zu verteilen" / "… zu viel verteilt"). Every split row keeps the name on the left and a fixed-width input on the right (`w-24 shrink-0` wrapper; `className` widths on `Input` do not override its full width). The same residents are listed in all three modes; the typed parts of each mode survive switching. A `422` on `shares`/`weights`/`participants` is shown at the split section. States: loading skeleton, empty ("Noch keine Ausgaben." + add action), error with retry, stale notice. Amounts via `useFormat().number(cents / 100, {style: "currency", currency})`.

**Tile** (display-only; sizes `1x1 2x1 3x1 4x1 1x2 2x2 3x2 4x2`; rules in [tiles](tiles.md)):

| Tile content | Actor with linked resident | Kiosk / no resident |
|---|---|---|
| `figure` (`1x1`) | own balance, `value` digits, `unit` currency symbol, caption "bekommst du" / "schuldest du" / "ausgeglichen", tone accent/danger | total of the open settlements, `unit` currency symbol, caption "offen" |
| `summary` | "+12,50 €" / "−8,00 €" / "Ausgeglichen" | "{n} Ausgleiche" |
| `lines` | settlements involving them: `primary` "An Anna" / "Von Ben", `trailing` amount | all settlements: `primary` "Ben an Anna", `trailing` amount |
| `message` | unreachable: "Ausgaben nicht erreichbar"; no entries: "Noch keine Ausgaben."; all even: "Alles ausgeglichen." | same |

## Golden test cases

| # | Given | Expected |
|---|---|---|
| EG1 | 10,00 € equal among A, B, C | shares 3,34 / 3,33 / 3,33 (remainder to the first in resident order), sum 10,00 |
| EG2 | 0,01 € equal among A, B | 0,01 / 0,00 |
| EG3 | amounts 5,00 + 4,00 for 10,00 € | `422 split_mismatch` |
| EG4 | A pays 30 € for A, B, C | balances A +20, B −10, C −10 |
| EG5 | EG4 + transfer B → A 10 € | A +10, B 0, C −10 |
| EG6 | A +20, B −10, C −10 | settlements B → A 10, C → A 10 |
| EG7 | A +15, B +5, C −12, D −8 | C → A 12, D → B 5, D → A 3 (3 transfers ≤ n − 1) |
| EG8 | everybody even | no settlements |
| EG9 | transfer to the payer themself | `422 invalid_transfer` |
| EG10 | balances of any entry set | sum is 0 |
| EG11 | share for a resident of another tenant | `422 unknown_resident` |
| EG12 | 10,00 € by shares with weights 2:1 (A 2, B 1); 10,00 € by 1:1:1 | 6,67 / 3,33 (leftover cent to the first in resident order); 3,34 / 3,33 / 3,33; weights kept in the share rows |
| EG13 | income of 90,00 € received by A for A, B, C | balances A −60, B +30, C +30; settlement A → B 30, A → C 30; no statistics |
| EG14 | expenses 30,00 (A pays, A/B/C) and 10,00 (B pays, A/B), income 6,00 (C receives, A/B/C), transfer B → A 7,00 | balances A +10,00, B +4,00, C −14,00, sum 0; `paid`/`share` A 30,00/15,00, B 10,00/15,00, C 0/10,00; Σ = `total_spent` 40,00 |

The V3 rule (VG3, VG4 of [residents](residents.md#who-is-shown)) is the table test `listed_while_present_or_open` and `only_residents_with_something_open_are_listed`. EG1–EG10 and EG12–EG14 are table tests in `backend/modules/expenses/src/domain.rs` (EG12–EG14 also against PostgreSQL); route actions and config validation in `tests/module.rs`; store, balances SQL, EG11 and RLS against a real PostgreSQL in `tests/database.rs` (ignored without `FLUR_TEST_DATABASE_URL`).

## Source map

| Topic | Path |
|---|---|
| Config, validation | `backend/modules/expenses/src/config.rs` |
| Split, balances, statistics, settlement EG1–EG14 | `backend/modules/expenses/src/domain.rs` |
| SQL | `backend/modules/expenses/src/store.rs` |
| Routes, validation EX1–EX11 | `backend/modules/expenses/src/routes.rs` |
| Migration | `backend/modules/expenses/migrations/20261122100000_init.sql` |
| Tests | `backend/modules/expenses/tests/{module,database}.rs` |
| Widget, tile, entry dialog, money parsing | `frontend/modules/expenses/{Widget,Tile,EntryDialog}.tsx`, `money.ts` |
| Frontend tests | `frontend/modules/expenses/__tests__/` |
