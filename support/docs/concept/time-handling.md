# Time handling

Design notes for dates, times and time zones. Code: `backend/crates/module-api/src/time.rs` (*implemented*).

## Mental model

| Concept | Type | Storage | Example |
|---|---|---|---|
| Instant (something happened) | `DateTime<Utc>` | `timestamptz` | chore completed at |
| Calendar day of the flat | `NaiveDate` | `date` | birthday, completion day |
| Wall-clock time of the flat | `NaiveTime` + tenant zone | in config | e.g. a daily reminder at 07:00 |
| Tenant time zone | IANA name | `tenant.timezone` | `Europe/Berlin` |

"Today" always means `clock.today_in(tenant.timezone)`, never the server's local date.

## Rules

1. **T1** Code never calls `Utc::now()`/`Local::now()` directly; it uses the injected `Clock` from the context. Tests use `FakeClock`.
2. **T2** Converting wall-clock to instants uses `chrono-tz`; ambiguous times (DST fall-back) take the earlier instant, non-existent times (spring-forward) move forward to the first valid instant.
3. **T3** Day arithmetic happens on `NaiveDate`, never by adding 24 h to instants.
4. **T4** The API returns instants in UTC and days as `YYYY-MM-DD`; the frontend formats with `Intl` using the tenant time zone (kiosk and dashboard) and the active locale.
5. **T5** "Completed on day X" is the tenant-local date of the completion instant.
6. **T6** No ISO-week arithmetic in modules; time spans are stored with explicit start and end instants.

## Golden test cases

| # | Given | Expected |
|---|---|---|
| TH1 | completion at 23:30 Europe/Berlin (22:30 UTC) | completion day = Berlin date |
| TH2 | week Monday 2026-03-23 00:00 → Monday 2026-03-30 00:00 Europe/Berlin | duration 167 h |
| TH3 | wall time 02:30 on 2026-03-29 Europe/Berlin | resolves to 03:00 local |
| TH4 | wall time 02:30 on 2026-10-25 Europe/Berlin | resolves to the earlier 02:30 (CEST) |

## Source map

| Topic | Path |
|---|---|
| `Clock`, `SystemClock`, `FakeClock`, `TenantTz` (conversions T2/T5), golden cases TH1–TH4 as unit tests (*implemented*) | `backend/crates/module-api/src/time.rs` |
| `FakeClock` re-export for tests (*implemented*) | `FakeClock` in unit tests |
| Frontend formatting (*implemented*) | `frontend/lib/format.ts` |
