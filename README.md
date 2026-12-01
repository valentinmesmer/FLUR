# FLUR

The notice board in your flat's hallway (*Flur*), as a web app. Shopping list, public transport departures and the time on a wall-mounted tablet and on everyone's phone.

**Status:** MVP. Backend and frontend are implemented; there are no end-to-end tests.

## Features

- **Modules.** Each flat builds its dashboard from module instances, for example two transit stops, a clock and a Bring! list. Each instance is configured as a form or as YAML.
- **Multi-tenant.** One deployment serves many flats, isolated by PostgreSQL row-level security.
- **Kiosk.** A paired tablet is an actor like a signed-in person: everyone can do everything, only the audit log tells them apart (user id or kiosk id). Everyone also has a personal view.
- **Self-hostable.** Docker images for backend and frontend.
- **German UI.** All text comes from message catalogs, so more languages can be added.

## Stack

| Layer | Technology |
|---|---|
| Backend | Rust (axum, sqlx, tokio) |
| Frontend | Next.js (App Router), React, Bun |
| Data | PostgreSQL, Redis-compatible store (Valkey/Redis) |
| Identity | OIDC (reference IdP: Authentik) |
| Realtime | Server-Sent Events, Redis pub/sub |

## Documentation

| Path | Content |
|---|---|
| [`support/docs/arc42/`](support/docs/arc42/00-index.md) | Architecture and decisions |
| [`support/docs/concept/`](support/docs/concept/00-index.md) | Concepts: modules, roles, tenancy, design |
| [`support/dev/DEV.md`](support/dev/DEV.md) | Local development stack |
| [`AGENTS.md`](AGENTS.md) | Working rules for AI assistants |

Code, commits and docs are written in English.

## Contributing and security

[`CONTRIBUTING.md`](CONTRIBUTING.md), [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md), [`SECURITY.md`](SECURITY.md).

## License

Licensed under the [MIT License](LICENSE). Any contribution you submit is licensed the same way, without any additional terms or conditions. Rationale: [ADR-013](support/docs/arc42/09-architecture-decisions.md#adr-013--license-mit).
