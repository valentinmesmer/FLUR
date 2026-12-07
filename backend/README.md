# FLUR backend

Rust workspace: API server, core and the module contract. Concept docs: [`support/docs/concept/00-index.md`](../support/docs/concept/00-index.md), building blocks: [arc42 chapter 5](../support/docs/arc42/05-building-block-view.md).

```
backend/
├─ crates/
│  ├─ module-api/   frozen contract for modules (ids, Principal, Action, Module, ModuleRouter, contexts, hooks, errors, time)
│  ├─ core/         core areas (skeleton: routes.rs, http/)
│  ├─ server/       binary: config, router assembly, module registry, migrations, health, openapi
├─ modules/         one crate per module type (mvg, weather, transit, shopping, chores, calendar, expenses)
├─ migrations/      core migrations
└─ openapi.json     generated API snapshot (CI fails on drift)
```

Dependency rules: `server → core → module-api`, `server → modules/* → module-api`; modules never depend on `core` or on each other.

## Commands

```bash
cargo build                                   # everything
cargo test --workspace                        # all tests
cargo test -p flur-module-api                 # the contract crate (unit, contract, doc tests)
cargo fmt && cargo clippy --all-targets -- -D warnings
cargo run -p flur-server -- openapi > openapi.json   # regenerate the API snapshot
cargo deny check                              # licences (needs cargo-deny)
```

### Running the server

```bash
docker run -d --rm --name flur-pg -p 5432:5432 -e POSTGRES_PASSWORD=flur postgres:17
export DATABASE_URL=postgres://postgres:flur@localhost:5432/postgres
cargo run -p flur-server            # migrates, then serves on 0.0.0.0:8080
curl localhost:8080/health          # {"status":"ok"}
curl localhost:8080/ready           # database + migrations
```

`flur-server openapi` prints the OpenAPI document without needing a database.

### Configuration (environment only)

| Variable | Meaning | Default |
|---|---|---|
| `DATABASE_URL` | app role connection | required |
| `DATABASE_MIGRATION_URL` | migration owner role | `DATABASE_URL` |
| `DATABASE_POOL_SIZE` | max pool connections | `10` |
| `REDIS_URL` | cache, pub/sub (used from T09) | – |
| `OIDC_ISSUER`, `OIDC_AUDIENCE`, `OIDC_GROUPS_CLAIM`, `OIDC_ADMIN_GROUP` | token verification (used from T04) | –, –, `groups`, `flur-admins` |
| `SECRETS_KEY` | 32 bytes base64, instance secrets (used from T12) | – |
| `PUBLIC_URL` | invitation links, CSRF origin | – |
| `AUTHENTIK_API_TOKEN` | registration links and account locks (Authentik) | – |
| `FLUR_ENABLED_MODULES` | comma-separated subset of compiled-in modules | all |
| `FLUR_LOG_FORMAT` | `json` or `pretty` | `pretty` |
| `FLUR_BIND` | listen address | `0.0.0.0:8080` |

Logging honours `RUST_LOG` (default `info`). Every response carries `X-Request-Id`.

## Tests

The backend has unit tests only. They need no database, Redis or Docker:

```bash
cargo test --workspace
```

## Writing a module

See [module development](../support/docs/concept/module-development.md). The contract lives in `crates/module-api`; the SQL template for module tables is `crates/module-api/sql/rls_template.sql`. Register the module in `crates/server/src/modules.rs` (one line) and add the crate dependency to `crates/server/Cargo.toml`.
