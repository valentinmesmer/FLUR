# Observability

Design notes for logging, tracing and health. Code: `backend/crates/server/src/{telemetry,health}.rs` (*implemented*, including the Redis readiness check; `/metrics` is *planned*). Related: [scalability](scalability.md).

## Logging

- `tracing` with JSON output in production (`FLUR_LOG_FORMAT=json`), pretty in development.
- Every request gets `request_id` (incoming `X-Request-Id` or generated; returned in the response). The BFF forwards it.
- Span fields: `request_id`, `tenant_id`, `instance_id`, `module_type`, `principal_kind`, `actor_id`, `route`, `status`, `duration_ms`.
- Levels: `error` = needs attention, `warn` = degraded (integration down, Redis error), `info` = lifecycle and one line per request, `debug` = development.
- Never log secrets, tokens, request bodies or personal data (names, birthdays). IDs only.

## Health

| Endpoint | Meaning |
|---|---|
| `GET /health` | process alive |
| `GET /ready` | database reachable, migrations applied, Redis reachable |
| `GET /api/v1/admin/system` | the same checks plus the server version, for the platform admin UI (`Action::Platform`, goes through the BFF; `backend/crates/server/src/health.rs`) |
| `GET /metrics` (internal port 9090) | Prometheus: request counts/latency per route, DB pool, job runs/failures, integration errors per module, SSE connections |

Frontend: `GET /healthz`.

## Source map

`backend/crates/server/src/{telemetry,health}.rs` (*implemented*), `frontend/app/healthz/route.ts` (*implemented*), `/metrics` (*planned*).
