# 6. Runtime view

## 6.1 Request pipeline (every tenant request)

```mermaid
sequenceDiagram
  participant B as Browser
  participant W as frontend (BFF)
  participant A as backend
  participant P as PostgreSQL
  participant R as Redis
  B->>W: POST /api/backend/v1/tenants/{t}/instances/{i}/assignments/{a}/complete (cookie)
  W->>W: read session, refresh token if needed
  W->>A: same request + Authorization: Bearer <jwt>
  A->>A: verify JWT (JWKS cache) → principal
  A->>P: load membership (t, user) → TenantCtx
  A->>A: load instance, module type enabled? migrate/deserialize config
  A->>A: authorize(principal, Act{on_behalf_of: assignment.resident})
  A->>P: BEGIN; set_config('app.tenant_id', t, true); UPDATE …; INSERT audit; COMMIT
  A->>R: PUBLISH flur:events {tenant t, instance i, data_changed}
  A-->>W: 200 JSON
  W-->>B: 200 JSON
```

Any failure produces an RFC 7807 response; foreign tenants and unknown instances are 404.

## 6.2 Live update on the kiosk

```mermaid
sequenceDiagram
  participant K as Kiosk browser
  participant W as frontend
  participant A1 as backend instance 1
  participant A2 as backend instance 2
  participant R as Redis
  K->>W: GET /api/backend/v1/tenants/{t}/events (SSE)
  W->>A1: SSE streamed, Authorization: Device <token>
  Note over A2: a phone completes a chore (6.1) on instance 2
  A2->>R: PUBLISH flur:events
  R-->>A1: message
  A1-->>K: event: instance.data_changed {instance_id}
  K->>W: re-fetch instance data (normally authorized)
```

Events carry no domain data ("thin"); authorization happens on re-fetch.

## 6.3 Pairing a kiosk

1. Tenant admin: `POST /tenants/{t}/kiosk-devices {name}` → pairing code (10 min, single use).
2. Tablet opens `/kiosk/pair` and enters the code. The BFF route `app/kiosk/pair/submit` forwards it to `POST /api/v1/kiosk/pair` → device token (returned once, stored only as hash).
3. BFF sets httpOnly cookie `flur_kiosk`; all further requests carry `Authorization: Device <token>`.
4. Tenant admin revokes → next request 401 → pairing page.

## 6.4 Configuring a module instance

1. Tenant admin opens the instance; the frontend loads config (JSON) and schema (`GET /module-types`).
2. Editing in the form tab or the YAML tab; YAML is parsed in the browser and pre-validated against the schema.
3. "Check" → `PUT …/instances/{id}?dry_run=true` (JSON); "Save" → `PUT …/instances/{id}`.
4. Backend: deserialize with `deny_unknown_fields` → `validate()` (e.g. referenced resident exists) → store with `config_version` → audit → event `instance.changed`.
5. Errors come back with paths (`tasks[2].key`) and are shown in place in the active tab.

## 6.5 Move-in with module checks

1. `POST /tenants/{t}/residents/move-in` (manage).
2. Core validates the input.
3. Core calls `residency_guard` of all enabled module instances (a module may check capacity); the first rejection → 409 with the module's code.
4. Persist, audit, hook `on_resident_changed` to all instances (e.g. sync periods), event `residents.changed`.
