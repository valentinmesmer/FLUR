# chores

The cleaning plan ("Putzplan"): tasks are handed out in rounds of a configurable number of days (for example Wednesday to Tuesday), move one person on every round like a wheel (with a number of tasks per person; rarer tasks have their own turn on top), and can be done late within a catch-up window.

- **Concept:** [module-chores](../../../support/docs/concept/module-chores.md) (rules CH1–CH12, golden cases CG1–CG26).
- **Config:** the plan (rhythm and tasks), see the concept doc; complete example in [`examples/config.yaml`](examples/config.yaml) (checked by `tests/module.rs`).
- **Tests:** `cargo test -p flur-module-chores`. The database tests run with `FLUR_TEST_DATABASE_URL=postgres://… cargo test -p flur-module-chores --test database -- --ignored` as the superuser against an empty database that has the core and module migrations applied.

## Privacy

Everything stays in FLUR's database: the dates of the rounds, which resident has which task and when it was done. No external service is called.
