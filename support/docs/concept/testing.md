# Testing

Design notes for the testing strategy. Tests are written **with** every step, never afterwards ([ADR-016](../arc42/09-architecture-decisions.md#adr-016--docs-and-tests-grow-with-every-step)). The MVP has **only unit tests**: no end-to-end, integration (no Redis, no containers), visual-regression or load tests. Related: [module-development](module-development.md), [design-system](design-system.md#governance).

## Pyramid

| Level | Backend | Frontend |
|---|---|---|
| Unit | Pure domain functions, table-driven from the golden cases in concept docs (`#[rstest]`); in-module `#[cfg(test)]` tests with an injected `Clock` | Utilities, hooks, formatters, components with Testing Library (Vitest) |
| Contract | CI diffs the generated OpenAPI against `backend/openapi.json`; `crates/module-api/tests/contract.rs` (no database) | Generated types compile; registry consistency test (`frontend/modules/registry.test.ts`) |

Not in the MVP: testcontainers, `wiremock`-backed HTTP tests, migration lint, tenant isolation and role matrix tests over a live server. The exception to unit tests are a few database tests for what only SQL can show (RLS, residency rules): they are `#[ignore]`d, need `FLUR_TEST_DATABASE_URL` pointing to a migrated, empty PostgreSQL and do not run in CI.

## Required tests per change

| Change | Required |
|---|---|
| Domain rule (core or module) | unit tests incl. all golden cases of the concept doc |
| New/changed endpoint | unit tests of the handler logic and its error mapping (stable error codes) |
| New table | migration must keep the RLS template shape (unit check) |
| Config struct | validation tests, `examples/config.yaml` valid |
| UI component | catalog entry + component test |
| Module widget/page | component tests for the four states |
| Bug fix | unit regression test reproducing the bug |

## Conventions

- Test names describe behaviour: `completes_previous_period_within_catch_up_window`.
- Golden case IDs from concept docs appear in test names or comments (`// C19`) so docs and tests stay linked.
- Time: always an injected `Clock` (fake in tests); no sleeps.
- No network in tests. External API clients are tested through their pure parsing and mapping code.
- No test starts Docker containers or needs Redis; only ignored tests need a database.
- Coverage gates: domain modules ≥ 90 %, overall backend ≥ 75 %, frontend components ≥ 70 %.

## Commands

```bash
cd backend && cargo test --workspace                 # all backend unit tests
cd backend && cargo test -p flur-module-chores         # one crate
cd frontend && bun run test                          # Vitest
```

## Source map (*implemented*)

| Topic | Path |
|---|---|
| Module contract tests (no database) | `backend/crates/module-api/tests/contract.rs` |
| Unit tests | `#[cfg(test)]` modules in `backend/crates/*/src` and `backend/modules/*/src` |
