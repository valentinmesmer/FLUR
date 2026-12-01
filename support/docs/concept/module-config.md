# Module configuration

Design notes for how module instances are configured. Code: `backend/crates/core/src/instances/config.rs` (*implemented*), `frontend/components/config-editor/` (*implemented*). Related: [module-system](module-system.md), [secrets](secrets.md), [ADR-005](../arc42/09-architecture-decisions.md#adr-005--configuration-as-typed-schema-yaml-only-in-the-frontend).

## Mental model

```
Rust struct M::Config ──schemars──► JSON Schema ──► GET /module-types
        ▲                                                │
        │ serde (deny_unknown_fields) + validate()       ▼
 PUT JSON ◄────── frontend config editor ──────► [ Form tab | YAML tab ]
        │                                          same JS object
        ▼
module_instance.config (jsonb) + config_version
```

One source of truth (the stored JSON), one schema, two editing surfaces. YAML exists only in the browser.

## Rules

1. **C1** Each config is a Rust struct with `#[derive(Serialize, Deserialize, JsonSchema)]` and `#[serde(deny_unknown_fields)]`. Typos are rejected, not ignored.
2. **C2** Doc comments become schema `description`s (English). User-facing labels and help texts come from the module's message catalog, keyed by JSON path (`config.tasks.items.name.label`), falling back to the schema description.
3. **C3** `impl Default` returns a valid, sensible starting configuration; new instances start from it.
4. **C4** Validation runs in two steps: structural and semantic (`Module::validate`, e.g. unique keys, referenced resident belongs to tenant). Both produce `422 validation_failed` with JSON paths **relative to the config root** (`tasks[3].key`, `station.global_id`). The structural step walks the module's JSON Schema in the core and reports every problem at once with its precise path and a code: `unknown_field`, `required`, `invalid_type`, `invalid_value` (not in the enum). The semantic step (and the final deserialization) runs only on a structurally sound document.
5. **C5** Secrets are never config values; the module type declares them and the admin sets them per instance ([secrets](secrets.md)). A configuration is therefore always safe to display and export.
6. **C6** Lists whose items are referenced by data have a stable `key` (`[a-z0-9-]{1,40}`, unique); positions are never used as identity.
7. **C7** Incompatible changes bump `CONFIG_VERSION` and add a `migrate_config` step with a test. Stored configs are migrated on load and persisted on the next save.
8. **C8** The API speaks JSON only. `?dry_run=true` validates without saving and answers `200 {"valid": true}`. A body that is not valid JSON for the endpoint (or carries unknown top-level fields) is `422` with `path: ""`, `code: invalid_json`.
9. **C9** Saving a config publishes `instance.changed`; modules must cope with config changes at any time (e.g. a module applies changes from the next cycle).
10. **C10** One rule for every module: *an enabled instance has a valid config.* A **disabled** instance may keep an unfinished or faulty config (`PUT` stores it without validation). The config is validated (structural + `Module::validate`) whenever the result of a `PUT` is enabled – saving an enabled instance or enabling a disabled one – and for `?dry_run=true`; the first failure is `422 validation_failed` and nothing is stored. A new instance starts with the type's default config and is **always enabled**, even when that default is still incomplete (an account to fill in); the first save validates it, and switching it off first allows saving an unfinished config.

## Editor (frontend)

- **Form tab:** the module's `ConfigForm` if provided, otherwise a generic schema form (`@rjsf/core` themed with `components/ui`).
- **YAML tab:** Monaco with `monaco-yaml` (validation and completion from the JSON Schema); the `yaml` library parses and stringifies.
- Switching tabs is lossless (both edit the same object); invalid YAML blocks switching and shows the parse error.
- Server errors are mapped by path to the field (form) or line (YAML).
- "Als YAML exportieren" downloads the current object; "YAML importieren" loads a file and replaces the configuration. Nothing else is offered for the file handling.

Implementation notes: the generic form first normalises the schema (`$ref`s inlined, nullable `anyOf`/type arrays collapsed, enums as labelled options) and takes labels, help and option names from the module catalog (`config.<path>.label|help|options.<value>`, array items as `items`), falling back to the schema. The form never validates itself; **Check** sends `PUT ?dry_run=true`, server errors (`meta.errors`) are shown at the fields (form) or as editor markers plus an error list (YAML). The YAML tab validates against the schema while typing (`monaco-yaml`). Monaco is bundled locally and loaded only when a YAML tab or the catalog is opened.

## Example (mvg)

```yaml
station:
  global_id: "de:09162:130"
  name: "Josephsplatz"
transport_types: [UBAHN]
delay_threshold_minutes: 2
```

## Golden test cases

| # | Given | Expected |
|---|---|---|
| Y1 | unknown field `taks:` | 422, path `taks`, code `unknown_field` |
| Y2 | a list of keys with duplicate `key: bad` | 422, path `items[3].key`, code `duplicate` |
| Y3 | secrets are read per instance and name | another instance or name yields none |
| Y4 | `mvg.station.global_id: "https://evil"` | 422, path `station.global_id` |
| Y5 | `?dry_run=true` with valid config | 200, nothing stored |
| Y6 | stored `config_version: 1`, module at 2 | GET returns migrated config; next PUT stores version 2 |
| Y7 | YAML → form → YAML in the editor | no change (property test over all `examples/config.yaml`) |
| Y8 | instance of a platform-disabled type | module endpoints 404 `module_type_disabled` |

## Pipeline details

- **Create:** the type's default config; the instance is always enabled, uniformly for every module (C10). Name errors (`name`) are returned alone, so config paths are never ambiguous.
- **Read:** the stored config is migrated on the fly (`GET /instances`, `GET /instances/{id}`, mounted routes); the database is not touched.
- **Save (`PUT`):** the migrated config is persisted with the module's current `config_version` on *every* save (also when only the name changes); a supplied config is validated first.
- **Newer than the module** (downgrade): `500 internal_error`, never a silent reinterpretation.
- Events: a successful save publishes `instance.changed` after the commit (C9).

## Source map

| Topic | Path |
|---|---|
| `ModuleDescriptor::validate` (structural + semantic), `ValidationErrors` (*implemented*) | `backend/crates/module-api/src/{module,validation}.rs` |
| Pipeline (structural walk with precise paths, migrate, validate) (*implemented*) | `backend/crates/core/src/instances/config.rs` |
| Editor: form tab (`SchemaForm`, rjsf with `components/ui` widgets, schema preparation), YAML tab (`CodeEditor`, `yaml`), error path mapping, Check/Save/Delete (*implemented*) | `frontend/components/config-editor/{ConfigEditor,SchemaForm,InstanceEditor,ModulesAdmin,schema,yaml,errors}.ts(x)`, pages `app/t/[slug]/admin/modules/` |
| Y7 property test over all `examples/config.yaml` (*implemented*) | `frontend/components/config-editor/config-editor.test.ts` |
| Example configs | `backend/modules/<type>/examples/config.yaml` |
