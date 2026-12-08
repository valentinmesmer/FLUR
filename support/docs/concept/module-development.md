# Module development

Guide for writing a module – for the bundled modules and for contributors. Contract: [module-system](module-system.md). Reference implementation: `transit`.

## When is something a module?

A module is a self-contained feature that a flat may use several times with different configuration and that works without other modules.

| Question | If yes |
|---|---|
| Do several modules need this data (e.g. birthdays)? | It belongs in the **core**; propose an ADR. |
| Is it another data source for something existing (another shopping app, another transit network)? | **Own module** (`todoist`, `vvs`), no provider switch inside an existing module. |
| Must the module react to another module? | A **core hook** is missing; propose it, never call the other module. |
| Does it evaluate or combine the data of other modules? | Declare `REQUIRES` and read their public `GET` routes with `ctx.peer_get` ([MS2a](module-system.md#requiring-other-modules)); never their tables. |

## Layout

```
backend/modules/<type>/              # crate flur-module-<type>
├─ Cargo.toml                        # depends on flur-module-api (+ external crates), NEVER flur-core
├─ README.md                         # purpose, screenshot, config reference, privacy note (which data goes where)
├─ examples/config.yaml              # complete example config, validated in CI
├─ migrations/                       # <YYYYMMDDHHMMSS>_<name>.sql, tables m_<type>_*
└─ src/
   ├─ lib.rs                         # impl Module
   ├─ config.rs                      # Config struct, validate(), migrate_config()
   ├─ domain.rs                      # pure logic, no IO, table-driven tests
   ├─ routes.rs                      # handlers, every route with an Action
   └─ integration.rs                 # external API client (optional)

frontend/modules/<type>/
├─ index.ts                          # defineModule(...)
├─ Widget.tsx
├─ Page.tsx                          # optional
├─ ConfigForm.tsx                    # optional
├─ messages/de.json                  # all UI text of the module (more locales later)
└─ __tests__/
```

## Backend step by step

### Configuration

```rust
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Stop to show departures for.
    pub station: Station,
    /// A departure is delayed after this many minutes.
    #[serde(default = "default_delay")]
    #[schemars(range(min = 0, max = 30))]
    pub delay_threshold_minutes: u8,
}
```

- `deny_unknown_fields` always; sensible `Default`; doc comments in English.
- Credentials only as instance secrets: declare the names in `Module::SECRETS`, read them with `ctx.secret(name)`; never as config fields.
- Stable `key`s for list items that data refers to.
- Incompatible change → bump `CONFIG_VERSION`, add `migrate_config` + test.

### Routes and permissions

```rust
fn routes() -> ModuleRoutes<Self> {
    ModuleRouter::new()
        .get("/departures", Action::Read, departures)
        .post("/items", Action::Act, add_item)
        .build()
}
```

- No route without an `Action`; no role checks in handlers. `Act` is open to every actor (user or kiosk) for any resident: never restrict a domain action to "the own resident".
- `ctx.actor()` says who is acting: `Actor::User { user_id, resident }` or `Actor::Kiosk { kiosk_id }`. Use `ctx.actor().resident()` (the linked resident, only while it lives in the flat) to default "for whom?" and ask only when it is `None`; the frontend counterpart is `useActor()`. Who concerned is the audit subject: `ctx.audit(action, entity, subject)`; the actor itself is recorded by the core.
- Database access only through the context transaction (RLS active); never filter by `tenant_id` manually. The `ctx.tx()` guard is a short, scoped borrow: never hold it while calling `ctx.residents()`, `ctx.secret()`, `ctx.peer_get()`, `ctx.audit()` or a helper that locks it again; take it in a tight block after those calls ([M8](multi-tenancy.md#rules)). A second lock fails with an internal error.
- Writes call `ctx.audit.record(...)` and `ctx.events.publish(DataChanged)`.
- Errors: own enum, codes prefixed `<type>_`, mapped to RFC 7807 by `module-api`.
- OpenAPI: annotate every handler with `#[utoipa::path(…)]` (relative path, unique `operation_id` prefixed with the module type, `tag = "<type>"`), derive `ToSchema` / `IntoParams` on its types, and expose `pub fn openapi()` from the crate; `flur-server/src/openapi.rs` lists it in `module_docs()`. Config helpers use paths starting with `/helpers`.
- Values derived from secrets (sessions, tokens) are cached only with `ctx.cache().set_sealed(ctx.tenant_id(), …)` / `get_sealed`, never with plain `set` (CA4).

### External integrations

- Target URLs are built in code from validated IDs – never taken from requests or free-text config.
- Timeout ≤ 5 s, cache in Redis via `ctx.cache`, serve stale on error; `integration_unavailable` only without cache.
- Tests against recorded responses (`wiremock`), no live calls in CI.

### Migrations

- Tables `m_<type>_*` with `tenant_id`, FORCE RLS (template `backend/crates/module-api/sql/rls_template.sql`), referencing `module_instance (tenant_id, id) on delete cascade`.
- Forward-only, compatible with the previous release.

## Frontend step by step

- **Widget** is the detail view (what a tap on any size opens); it receives `{ instance }` and loads data only via `useInstanceQuery(instance, path)` / `useInstanceMutation`.
- Must work on the kiosk (touch, landscape, no hover, readable from distance) and on a 360 px phone.
- Show actions based on capability fields from the API (`can_complete`), never re-implement roles.
- **ConfigForm** receives `{ value, onChange, schema, errors, helpers }` and edits the same object as the YAML tab. Only provide one when the generic form is not good enough.
- All text via the module's messages; dates and numbers via `useFormat()`.
- Only `components/ui` and design tokens – see [design-system](design-system.md).
- `index.ts` default-exports `defineModule({ type, icon, sizes, Tile, Widget, ConfigForm?, messages })`; `icon` is a `lucide-react` component, `messages.de` a static `() => import("./messages/de.json")`. Add one import and array entry in `frontend/modules/registry.ts`.
- The catalog must contain `meta.name` and `meta.description` (type picker and lists), `config.<path>.label|help|options.<value>` for the generic form (array items are `items`, e.g. `config.tasks.items.name.label`) and `errors.<code>` for the module's own error codes (`useModuleErrorMessage`).
- **Sizes**: `sizes: ["1x1", "2x1", …]` in `defineModule` (at least one, no duplicates; sizes are `<width>x<height>` cells, listed in `TILE_SIZES`) and one `Tile` component `({ instance })`. A tap on the tile opens the `Widget`. The view editor offers exactly these sizes. Rules: [tiles](tiles.md).
- Data refreshes through realtime invalidation; `useInstanceQuery` also polls every 60 s (override with `refetchInterval`, e.g. from `refresh_seconds`).
- Component tests wrap the widget in `ModuleHost` (`tenantId`, `timeZone`, `moduleType`), `NextIntlClientProvider` with the module catalog under `modules.<type>`, and `ThemeProvider` when the widget reads the scale; see `frontend/modules/transit/__tests__/`.

### Tiles

A tile describes *what* the module knows; the UI kit decides how it looks in each size. Reference: `frontend/modules/transit/Tile.tsx`. Rules and detail per size: [tiles](tiles.md).

- One `Tile` component per module; it returns the UI kit's `Tile` and never reads the size (the host sets it through `TileSizeProvider`).
- `label` (muted top line, usually the instance name), `figure` (the one key fact, shown at `1x1` only: `value` digits only, `unit`, `caption`, `lead`, `tone`), `summary` (the key fact in a few words, right in the header of every larger size), `facts` (up to two short muted lines, figure-only tiles only), `lines` (the list; omit it for a figure-only tile; `group` headings must be short), `loading` (skeleton), `message` (one muted sentence: empty or unreachable).
- Pick `sizes` that each add detail over the next smaller one.
- No controls in a tile, except `TileToggle` as a line's `toggle` to tick something off ([TL17](tiles.md#rules)).

```tsx
export function NextTile({ instance }: TileProps<MyConfig>) {
  const t = useModuleTranslations();
  const query = useInstanceQuery<Items>(instance, "/items");
  const items = query.data?.items ?? [];
  const message = !query.data ? t("tile.unknown") : items.length === 0 ? t("tile.empty") : undefined;
  return (
    <Tile
      label={instance.name}
      loading={query.isPending}
      message={message}
      figure={{ value: items.length, caption: t("tile.caption") }}
      summary={t("tile.summary", { count: items.length })}
      lines={items.map((item) => ({ key: item.id, primary: item.name }))}
    />
  );
}
```

## Register

1. `backend/Cargo.toml` workspace member + `backend/crates/server/Cargo.toml` dependency.
2. `backend/crates/server/src/modules.rs`: one `.register::<…>()` line.
3. `frontend/modules/registry.ts`: one import + one array entry.
4. CI checks: registries consistent, example config valid, dependency rules, design lint.

## Merge checklist

- [ ] README with purpose, screenshot, config reference, privacy note
- [ ] `examples/config.yaml` complete and valid
- [ ] Domain tests (coverage ≥ 90 %), config validation and migration tests
- [ ] Every route has an `Action`
- [ ] No dependency on core or other modules
- [ ] No URLs from user input, no secrets in config or logs
- [ ] All UI text in `messages/de.json`, no hard-coded strings
- [ ] Widget checked on kiosk layout and at 360 px; component tests
- [ ] Concept doc `support/docs/concept/module-<type>.md` written (genre contract)
