# Realtime

Design notes for live updates. Code: `backend/crates/core/src/events/` (*implemented*, T09), `frontend/lib/realtime/` (*implemented*, T19). Related: [scalability](scalability.md), [ADR-010](../arc42/09-architecture-decisions.md#adr-010--realtime-via-sse-with-thin-events).

## Mental model

```
handler ─(commit)─► events.publish(e) ─► Redis PUBLISH flur:events
                                               │
                         every backend instance SUBSCRIBE
                                               │
                         local SSE connections of tenant e.tenant_id
                                               │
                         browser: invalidate queries of e.instance_id ─► re-fetch (authorized)
```

## Endpoint

`GET /api/v1/tenants/{t}/events` – `text/event-stream`, action `Read`. The BFF streams it through unchanged. Heartbeat comment every 25 s; `retry: 5000`.

## Event types (thin)

| `event:` | `data` | Client reaction |
|---|---|---|
| `instance.data_changed` | `{ "instance_id": "…" }` | invalidate queries of that instance |
| `instance.changed` | `{ "instance_id": "…" }` | invalidate instance list + that instance (config/name/enabled) |
| `view.changed` | `{ "scope": "tenant" }` | invalidate tenant view (and personal view source) |
| `residents.changed` | `{}` | invalidate residents, all instances |
| `session.revoked` | `{}` | kiosk: go to pairing; user: reload |

## Client (implemented)

`useRealtime(tenantId)` is mounted once per page (dashboard, module page, admin pages). Events map to query-key prefixes (`[tenantId, "instance", id]`, `[tenantId, "instances"]`, `[tenantId, "views"]`, ...), are coalesced for 150 ms and invalidate the queries. When the browser gives up the connection (e.g. 401), the client reconnects with a jittered exponential delay (1 s doubling to 30 s) and re-fetches all queries of the tenant after the gap (RT4). Without a working stream `useInstanceQuery` polls every 60 s while the page is visible. `session.revoked` reloads the page (kiosk shell passes its own handler). The route `GET /tenants/{t}/events` is not part of the OpenAPI document.

## Rules

1. **RT1** Events are published **after commit** only (`ctx.events.publish` queues until commit).
2. **RT2** Events carry no domain data and no personal data – only type and IDs.
3. **RT3** Delivery is tenant-scoped: an instance delivers only to connections whose `TenantCtx` matches `tenant_id`.
4. **RT4** Delivery is best effort. Clients re-fetch on reconnect and keep a fallback poll (60 s) per visible instance.
5. **RT5** The connection is closed when the principal becomes invalid (token expiry checked every 60 s, kiosk revoked) with `session.revoked`.
6. **RT6** Modules publish only `instance.data_changed` for their own instance.

## Golden test cases

| # | Given | Expected |
|---|---|---|
| RTT1 | completion on backend instance 2, kiosk connected to instance 1 | kiosk receives `instance.data_changed` |
| RTT2 | event for tenant A | no delivery to tenant B connections |
| RTT3 | transaction rolled back | no event |
| RTT4 | kiosk revoked while connected | `session.revoked`, stream closed |

Status: RT1–RT4 and the shutdown retry hint are *implemented*. RT5 covers kiosk revocation, removed memberships, moved-out members, not tenant admins ([P9](roles-and-permissions.md#rules)) and disabled users (re-checked every 60 s). Expiry of the user access token is not yet checked: the verified identity does not carry `exp` yet (follow-up for the auth area).

## Source map

| Topic | Path |
|---|---|
| Queue (commit-gated), publisher, hub, Redis subscriber (*implemented*) | `backend/crates/core/src/events/mod.rs`, `backend/crates/core/src/events/hub.rs` |
| SSE handler, principal re-check (*implemented*) | `backend/crates/core/src/events/sse.rs` |
| BFF streaming | `frontend/app/api/backend/[...path]/route.ts` |
| Client: `startRealtime` (EventSource via BFF, 150 ms debounced invalidation, jittered exponential reconnect 1–30 s, full tenant re-fetch after a reconnect), `useRealtime(tenantId)`, event-to-key map | `frontend/lib/realtime/{client,events,keys}.ts`, `frontend/lib/realtime/use-realtime.tsx` |
| Client tests (debounce, reconnect, key mapping) | `frontend/lib/realtime/realtime.test.ts` |
