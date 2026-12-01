# analytics

Evaluations of the cleaning plan ("Auswertung"): participation per resident (absences from the calendar taken into account), completion per task, completions by hour of the day and by day of the round, for a period chosen in the view. It requires the `chores` and `calendar` modules and stores nothing: every report is computed from their data when it is asked for.

- **Concept:** [module-analytics](../../../support/docs/concept/module-analytics.md) (rules AN1–AN9, golden cases ANG1–ANG7).
- **Config:** which evaluations, in which order, and the period the view opens with; complete example in [`examples/config.yaml`](examples/config.yaml) (checked by `tests/module.rs`).
- **Tests:** `cargo test -p flur-module-analytics`.

## Privacy

Everything stays in FLUR's database. The report shows who did how many tasks and when they were away, to every member of the flat who can see the module. No external service is called and nothing is copied.
