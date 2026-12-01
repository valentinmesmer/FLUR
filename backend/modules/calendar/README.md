# calendar

The flat's shared calendar ("Kalender"). The administration chooses which kinds of entries it offers: todos for the flat (they can repeat as a series), birthdays (read-only, derived from the residents' profiles) and absences of residents. New kinds are one variant plus a shape (stored) or a function (derived), see the concept doc.

- **Concept:** [module-calendar](../../../support/docs/concept/module-calendar.md) (rules CA1–CA14, golden cases CG1–CG21).
- **Config:** the set of kinds, complete example in [`examples/config.yaml`](examples/config.yaml) (checked by `tests/module.rs`).
- **Tests:** `cargo test -p flur-module-calendar`. The database tests run with `FLUR_TEST_DATABASE_URL=postgres://… cargo test -p flur-module-calendar --test database -- --ignored` against a database with the core and the module migration applied; they run as an ordinary role so that row level security applies.

## Privacy

Everything stays in FLUR's database: todo texts, who is away and when. Birthdays are read from the residents' profiles and not copied. No external service is called.
