# expenses

Splitting shared costs ("Ausgaben teilen"), Tricount style. One instance is one shared pot ("WG-Kasse", "Urlaub Gardasee"). Everything is an entry: somebody paid an amount and it is split into shares of residents, an expense or an income (split equally, by shares or by exact amounts) or a transfer that pays somebody back. Balances and a short list of settlement suggestions are computed per request; recording a suggestion is an ordinary transfer.

- **Concept:** [module-expenses](../../../support/docs/concept/module-expenses.md) (rules EX1–EX13, golden cases EG1–EG14).
- **Config:** the currency of the pot, complete example in [`examples/config.yaml`](examples/config.yaml) (checked by `tests/module.rs`).
- **Tests:** `cargo test -p flur-module-expenses`. The database tests run with `FLUR_TEST_DATABASE_URL=postgres://… cargo test -p flur-module-expenses --test database -- --ignored` against a database with the core and all module migrations applied; they run as an ordinary role so that row level security applies.

## Privacy

Everything stays in FLUR's database: titles, amounts and who owes whom. No external service is called.
