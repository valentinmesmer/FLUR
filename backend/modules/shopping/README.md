# shopping

The flat's shopping list: one instance is one list. Everybody adds items, ticks them off and removes them; the items live in the module's own table.

- **Concept:** [module-shopping](../../../support/docs/concept/module-shopping.md).
- **Status:** config, table, routes, events and audit rows are implemented. The widget and the tile are implemented in the frontend.

## Configuration

`CONFIG_VERSION = 1`. The module has no settings: `{}` is the whole configuration, unknown fields are rejected. Example: [`examples/config.yaml`](examples/config.yaml) (checked by `tests/module.rs`).

## Code

| File | Content |
|---|---|
| `src/config.rs` | the empty `Config` |
| `src/domain.rs` | the name rule SH1 (pure, table-driven tests) |
| `src/store.rs` | SQL on `m_shopping_item` (instance filter only; tenant isolation is RLS) |
| `src/routes.rs` | `GET/POST /items`, `PATCH/DELETE /items/{id}`, SH2, SH3, OpenAPI |
| `migrations/` | the table with forced RLS |

## Tests

`cargo test -p flur-module-shopping` runs the unit and contract tests. The database test (golden cases SG1–SG7, RLS isolation) needs a PostgreSQL with the core migration applied:

```bash
FLUR_TEST_DATABASE_URL=postgres://postgres@localhost:55432/flur_test \
  cargo test -p flur-module-shopping --test database -- --ignored
```

## Privacy

Items are stored in FLUR's database only; the module talks to no other service.
