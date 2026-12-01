# 2. Constraints

## 2.1 Technical

| Constraint | Explanation |
|---|---|
| Backend in **Rust** (stable, edition 2024) | axum, tokio, sqlx; one binary. |
| Frontend in **Next.js** (App Router, TypeScript strict) | Runtime and package manager **Bun**, linter/formatter **Biome**. |
| **PostgreSQL** ≥ 17 | Single source of domain data; FORCE row-level security. |
| **Redis-compatible store** (Valkey or Redis) | Mandatory: cache, pub/sub for realtime, rate limits. |
| **OIDC** identity provider | Reference and docs: Authentik. Other IdPs must issue asymmetrically signed JWTs, expose JWKS and a groups claim. |
| Delivery as **Docker images** | `linux/amd64` and `linux/arm64`, published to GHCR. |
| Browsers | Current Safari, Chrome, Firefox, Edge (minimum as supported by Next.js). No legacy devices ([ADR-012](09-architecture-decisions.md#adr-012--current-browsers-only-no-legacy-devices)). |
| No runtime plugins | Modules are compiled in ([ADR-004](09-architecture-decisions.md#adr-004--compiled-in-modules-with-instances)). |

## 2.2 Organizational

| Constraint | Explanation |
|---|---|
| License **MIT** | Dependencies must be permissive or MPL-2.0; no GPL, LGPL or AGPL ([ADR-013](09-architecture-decisions.md#adr-013--license-mit)). |
| Hosted on **GitHub** | Issues, pull requests, Actions, GHCR, security advisories. |
| Single maintainer + community | Architecture must be understandable without tribal knowledge; docs are part of every delivery. |
| Incremental implementation | Milestones; every step ships code, tests and docs together. |

## 2.3 Conventions

| Topic | Convention |
|---|---|
| Language | Everything in the repository is English (code, identifiers, commits, docs). UI text comes from message catalogs; German is the first shipped UI language ([ADR-019](09-architecture-decisions.md#adr-019--internationalized-ui-german-first)). |
| Commits | Conventional Commits, DCO sign-off. |
| File header | `SPDX-License-Identifier: MIT` |
| Documentation | arc42 (structure) + concept docs (domain, cross-cutting) in the repository, Markdown, Mermaid diagrams. |
| API | REST/JSON, `snake_case`, RFC 7807 errors with stable codes, OpenAPI generated from code. |
| Time | Instants in UTC (`timestamptz`), calendar days in the tenant time zone ([time-handling](../concept/time-handling.md)). |
