# Module system

Design notes for module types, instances and the module contract. Code: `backend/crates/module-api/`, `backend/crates/core/src/{instances,hooks}/` (*implemented*), `frontend/module-sdk/` (*implemented*). Related: [module-config](module-config.md), [views](views.md), [module-development](module-development.md), [ADR-004](../arc42/09-architecture-decisions.md#adr-004--compiled-in-modules-with-instances).

## Mental model

```
module type (code)  ──1:n──►  module instance (tenant, name, config, data)  ──n:m──►  views
  shopping                     "Shopping list", "Flat shopping"                      tenant view, personal views
  mvg                          "U2 Josephsplatz", "Bus Görresstraße"
```

| Who | What |
|---|---|
| Global admin | enables/disables module types platform-wide (`platform_module_type.enabled`). Compiled in ≠ enabled. |
| Tenant admin | creates instances of enabled types, names, configures, enables/disables and deletes them. |
| Everyone | sees enabled instances through views. |

Lifecycle of an instance: `enabled` ⇄ `disabled` → `deleted`. Disabled keeps data (endpoints 404 `instance_disabled`, views skip it); its name, config and secrets can still be edited, also with an unfinished or faulty config. Deleted removes instance and module data (`on delete cascade`), with confirmation and audit.

## Principles

1. **MS1** Small core, domain in modules. Modules depend on `module-api` (backend) / `module-sdk` + `components/ui` (frontend) only.
2. **MS2** Modules never call or import each other. Shared data (residents, birthdays) is core; reactions go through core hooks. A missing hook is added to the core. The one exception is MS2a.
2a. **MS2a** A module may *require* other module types (`Module::REQUIRES`) and read their public `GET` routes through the core ([below](#requiring-other-modules)).
3. **MS3** One module = one thing. Another data source (another shopping app, another transit network) is another module, not a provider switch.
4. **MS4** Every module route declares its `Action`; modules contain no role logic.
5. **MS5** Module tables are named `m_<type>_*`, carry `tenant_id` (FORCE RLS) and reference `module_instance (tenant_id, id) on delete cascade`.

## Core tables

```sql
create table platform_module_type (
  module_type text primary key,
  enabled     boolean not null default true
);

create table module_instance (
  id             uuid primary key default gen_random_uuid(),
  tenant_id      uuid not null references tenant on delete cascade,
  module_type    text not null references platform_module_type,
  name           text not null,
  enabled        boolean not null default true,
  config         jsonb not null,
  config_version int not null,
  created_at     timestamptz not null default now(),
  updated_at     timestamptz not null default now(),
  unique (tenant_id, id),
  unique (tenant_id, name)
);
-- module_instance: FORCE RLS
```

At startup the server upserts every compiled-in and enabled (`FLUR_ENABLED_MODULES`) type into `platform_module_type` (`on conflict do nothing`: a flag set by the platform operator survives restarts). Instances of types that are not compiled in, or disabled by the platform, are listed with `available: false` and are not routable (`404 module_type_disabled`).

## Backend contract

```rust
// backend/crates/module-api/src/module.rs
pub trait Module: Send + Sync + 'static {
    const TYPE: &'static str;           // "shopping" – stable forever
    const CONFIG_VERSION: u32;
    type Config: Serialize + DeserializeOwned + JsonSchema + Default + Send + Sync + 'static;

    // async (semantic checks need residents); impls simply write `async fn validate`
    fn validate(cfg: &Self::Config, ctx: &ValidationCtx)
        -> impl Future<Output = Result<(), ValidationErrors>> + Send;
    fn migrate_config(from: u32, cfg: serde_json::Value) -> anyhow::Result<serde_json::Value> { Ok(cfg) }
    fn routes() -> ModuleRoutes<Self>;                       // mounted under /instances/{id}/
    fn config_helpers() -> Option<HelperRoutes> { None }     // mounted under /module-types/{TYPE}/helpers/
    fn migrations() -> sqlx::migrate::Migrator;
    fn jobs() -> Vec<JobSpec<Self>> { vec![] }
    fn hooks() -> Hooks<Self> { Hooks::<Self>::default() }
}
```

Registration – the only place modules are listed in the backend:

```rust
// backend/crates/server/src/modules.rs
pub fn registry() -> ModuleRegistry {
    ModuleRegistry::new()
        .register::<flur_module_mvg::MvgModule>()
        .register::<flur_module_mvg::MvgModule>()
        .register::<flur_module_shopping::ShoppingModule>()
        .register::<flur_module_mvg::MvgModule>()
        .register::<flur_module_shopping::ShoppingModule>()
}
```

`register::<M>()` builds a type-erased `ModuleDescriptor` (draft-07 JSON Schema, default config, routers, validator, migrator with `ignore_missing`, jobs, hooks). `FLUR_ENABLED_MODULES` filters the registry at startup; unknown names stop the server.

**What a module gets** (`InstanceCtx<C>`, dereferences to `TenantContext`): tenant id, the actor (`actor()`: user with their resident, or kiosk), the typed and migrated config `C`, a transaction with RLS (`ctx.tx()`), read access to residents (`residents()`), `secret(name)` (one of the names the module declares in `Module::SECRETS`), `publish_data_changed()`, `audit(...)`, `cache()`, `clock()`/`today()`, `authorize`, tenant time zone. Nothing else. Services are bound to the request: they carry no tenant arguments.

**Routes** are built with `ModuleRouter`; every route method takes the action as a required argument (`Action::Read`, `Action::Act`, `Action::Manage`), so a route without an action does not compile (compile-fail doc test). The router calls `authorize` before the handler runs and lists all routes with their actions (`ModuleRoutes::inventory()`) (`contract.rs`). The core mounts a module by inserting an `InstanceEnv` into the request extensions.

### Mounting (core)

```
/tenants/{t}/instances/{id}/<rest>
  TenantCtx (authenticate → tenant 404 → Read)
  → load instance (RLS)            404 not_found
  → type compiled in + enabled?    404 module_type_disabled   (Y8)
  → instance enabled?              404 instance_disabled
  → migrate config → InstanceEnv in the request extensions → module router (authorizes the route's declared action)
```

Two catch-all routes in the core (`instances/mount.rs`): `/tenants/{t}/instances/{id}/{*rest}` (declared `Read`; the module router decides the real action) and `/tenants/{t}/module-types/{type}/helpers/{*rest}` (`Manage`, `GET`/`POST`). The module handler runs in the request's transaction. The mount itself commits after a successful module response and only then delivers the events the module queued (rule RT1), and rolls back on any error status. Unknown paths inside a module answer problem JSON like everywhere else. `instances::module_route_inventory(&registry)` lists the mounted module and helper routes (full paths, declared actions).

The module-facing `TenantContext` is built by `ContextFactory` (`instances/context.rs`): secrets reader and audit recorder bound to the transaction, `TenantServices` (`CoreServices`: residents reader from the residents area, the shared cache) and an `EventQueue` (core events `instance.changed`, `view.changed`; module events `instance.data_changed`).

### Requiring other modules

`const REQUIRES: &[&str] = &["chores", "calendar"]` on the `Module` trait. Reading goes through `ctx.peer_get::<T>("chores", "/history?from=…&to=…")` (`Ok(None)` when the flat has no such instance) and `ctx.peer_exists("chores")`; both live in `TenantContext`/`InstanceCtx` and are backed by the core's `PeerReader` (`backend/crates/core/src/instances/peers.rs`, ADR-023).

| Rule | |
|---|---|
| **RQ1** | The peer is the **oldest enabled instance** of the required type. No instance id in the config. |
| **RQ2** | Only `GET`, only types in `REQUIRES` (anything else is an internal error), run in the caller's context and transaction; the peer route authorizes its own action. Do not hold `ctx.tx()` across the call. |
| **RQ3** | The contract is the peer's documented JSON; the caller deserializes only the fields it uses and never reads the peer's tables. |
| **RQ4** | Startup fails when a required type is not registered (`ModuleRegistry::check_requirements`). `GET /module-types` lists `requires`; the module picker offers the type once the flat has an enabled instance of each; `validate` answers `requires_<type>` for an enabled config without them; routes answer the module's own `409 <type>_requirement_missing` when a peer vanished later. |

### Hooks

| Hook | Purpose | Used by |
|---|---|---|
| `residency_guard(InstanceCtx<C>, MoveInRequest) -> Result<(), ApiError>` | reject a move-in that breaks module rules (return the module's own error, converted via `ModuleError`) | (hook example) |
| `on_resident_changed(InstanceCtx<C>, ResidentChange)` | react to move-in/out | (hook example) |

Hooks receive owned copies of the event data and the instance context. The core invokes them through the `ModuleHooksDispatcher` service (implemented by the server on top of the registry), so the core never names a module type.

Hooks run for every enabled instance of the module (type enabled by the platform), inside the core's transaction for guards and after commit for `on_*`. `RegistryHooksDispatcher` (`Instances::hooks_dispatcher()`) implements the contract: guards use the caller's `TenantContext` (its transaction), the first rejection is returned with the module's own code; `on_*` hooks run per instance in a fresh tenant transaction each (committed on success, rolled back and logged on failure, never propagated).

### Jobs

`Instances` implements the jobs area's `ModuleJobDispatcher`: `declarations()` lists `Module::jobs()` (all per tenant), `run(job, tenant, jobs)` runs the job once for each enabled instance of the declaring module in its own `JobCtx::tenant_tx` (principal without any role, audit actor `system`), commits and then delivers queued events; a failing instance is logged and skipped. The server registers it with `JobRunner::register_module_jobs`.

### Migrations

Each module crate has `migrations/` with timestamp-versioned files (`20261112120000_init.sql`). At startup the server runs the core migrator, then every module migrator, all against `_sqlx_migrations` with `ignore_missing = true`. Timestamps make collisions practically impossible.

## Frontend contract

```ts
// frontend/modules/shopping/index.ts
import { defineModule } from "@/module-sdk";

export default defineModule({
  type: "shopping",
  icon: "shopping-cart",                // name from the design system icon set
  sizes: ["1x1", "2x1"],            // the tile sizes the widget is offered in; see tiles.md
  Tile,                             // ({ instance }) – returns the UI kit tile with the module's content, never reads the size
  Widget,                           // ({ instance }) – the detail view a tap on any size opens
  ConfigForm,                       // optional: custom form; otherwise the schema form
  messages: { de: () => import("./messages/de.json") },
});
```

```ts
// frontend/modules/registry.ts – the only frontend list
export const modules: readonly RegisteredModule[] = [mvg, shopping];
```

Deviation from the first draft: `icon` is a `lucide-react` icon component (not a name string), so only used icons are bundled. The `icon`, `sizes`, `Tile`, `Widget`, `Page`, `ConfigForm` and `messages` fields are typed in `module-sdk/types.ts`; every export has TSDoc.

**SDK surface** (`@/module-sdk`): `defineModule`; hooks `useInstanceQuery`, `useInstanceMutation` (with optimistic update and rollback), `useModuleTranslations`, `useModuleErrorMessage`, `useFormat` (tenant time zone), `useNow`, `useConfigHelpers`, `useResidents` (residents living there today: id, display name, nickname, initials), `useActor` (who is acting: `kind` user or kiosk, the linked `resident` or `null`, `isAdmin` offer-only; see [actor principle](roles-and-permissions.md#the-actor-principle)) ([ADR-022](../arc42/09-architecture-decisions.md)); `ModuleHost` (rendered by the host surfaces, provides tenant id, actor kind, time zone and module type; module tests wrap in it); prop and data types; `ApiError`. Module catalogs live under `modules.<type>` and carry `meta.name`/`meta.description` (type picker), `config.<path>.label|help|options.<value>` (generic form) and `errors.<code>` (module error codes). The `Widget` is the detail view; `sizes` and `Tile` are what the home screen shows ([tiles](tiles.md)). Only `@/module-sdk` and `@/components/ui` may be imported (Biome rule).

`frontend/modules/registry.test.ts` compares the frontend registry with the backend's.

## Endpoints (core)

| Method | Path | Action |
|---|---|---|
| GET | `/api/v1/module-types` | any user – enabled types with JSON Schema and default config |
| GET | `/api/v1/tenants/{t}/instances` | Read – all instances incl. disabled/unavailable, ordered by name |
| POST | `/api/v1/tenants/{t}/instances` | Manage – `{module_type, name}`; the instance starts with the type's default config, always **enabled**, also when the default is only a starting point (an account to fill in); see rule C10 |
| GET/PUT/DELETE | `/api/v1/tenants/{t}/instances/{id}/secrets[/{name}]` | Manage – [secrets](secrets.md) |
| GET/PUT/DELETE | `/api/v1/tenants/{t}/instances/{id}` | Read / Manage / Manage – `PUT {name?, enabled?, config?}` (omitted fields stay), `?dry_run=true` |
| ANY | `/api/v1/tenants/{t}/instances/{id}/…` | module routes (own actions) |
| GET/POST | `/api/v1/tenants/{t}/module-types/{type}/helpers/…` | Manage |
| GET | `/api/v1/admin/module-types[/{type}]` | Platform – `{module_type, enabled, compiled_in, config_version}` |
| PATCH | `/api/v1/admin/module-types/{type}` | Platform – `{enabled}`; platform audit event `instances.module_type.updated` |

The instance object is `{id, module_type, name, enabled, available, config, config_version, created_at, updated_at}`; `config` is always migrated to the module's current version. Name rules: trimmed, 1–60 characters (`name` / `invalid`), unique per tenant (`name` / `duplicate`). Create and update audit as `instances.instance.created|updated|deleted` and publish `instance.changed` after the commit; delete also removes the instance from all views.

## Source map

| Topic | Path |
|---|---|
| Contract (*implemented*) | `backend/crates/module-api/src/{module,router,hooks,jobs,context,services,authz}.rs` |
| Registry list (*implemented*) | `backend/crates/server/src/modules.rs` |
| Mounting, instance lifecycle, context factory, module jobs (*implemented*) | `backend/crates/core/src/instances/{mod,mount,routes,store,context,jobs}.rs` |
| Peer reads (*implemented*) | `backend/crates/core/src/instances/peers.rs`, `module-api/src/{services,context}.rs` |
| Hook dispatcher (*implemented*) | `backend/crates/core/src/hooks/mod.rs` |
| Migration (`platform_module_type`, `module_instance`, `instance_secret`, `view_layout`) | `backend/migrations/20261113100000_init.sql` |

| RLS template for module tables | `backend/crates/module-api/sql/rls_template.sql` |
| Contract tests | `backend/crates/module-api/tests/contract.rs` |
| Frontend SDK (*implemented*, frozen after T19) | `frontend/module-sdk/{index,define,types,context,hooks,helpers,request,tenant}.ts(x)` |
| Frontend registry, consistency test (*implemented*) | `frontend/modules/registry.ts`, `registry.test.ts` |
| Reference module (*implemented*) | `backend/modules/transit/`, `frontend/modules/transit/` |
