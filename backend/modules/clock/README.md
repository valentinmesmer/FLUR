# clock

Date and time in the tenant time zone. The smallest complete module and the reference implementation of the module contract ([module-development](../../../support/docs/concept/module-development.md)).

- **Widget:** date line and `HH:mm[:ss]` in the **tenant** time zone (not the browser's), updated on the tick. Rendering is frontend-only.
- **Backend:** config schema, defaults and registration only. No routes, tables, jobs or hooks.
- **Concept:** [module-clock](../../../support/docs/concept/module-clock.md).

## Configuration

`CONFIG_VERSION = 1`. Unknown fields are rejected.

| Field | Type | Default | Meaning |
|---|---|---|---|
| `show_seconds` | bool | `true` | Show seconds; without them the clock updates on the minute change |

Complete example: [`examples/config.yaml`](examples/config.yaml) (checked by `tests/module.rs`).

## Privacy

No data leaves the instance. The module stores nothing and calls no external service.

## Using this crate as a template

1. `Config` in `src/config.rs`: `deny_unknown_fields`, English doc comments, `Default`, `CONFIG_VERSION`.
2. `impl Module` in `src/lib.rs`: `TYPE`, `CONFIG_VERSION`, `validate`, `routes`, `migrations`.
3. `tests/module.rs`: the module through `ModuleRegistry`/`ModuleDescriptor` exactly like the core uses it; `tests/support.rs` builds a `ValidationCtx` with stub services.
