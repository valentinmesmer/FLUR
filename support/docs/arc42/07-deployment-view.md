# 7. Deployment view

> Status: the local development stack and the CI release of two images are *implemented*. Production deployment (compose, reverse proxy, backups, operations) is out of scope of this repository and lives in another repository.

## 7.1 Local development (*implemented*, `support/dev/`)

`support/dev/compose/docker-compose.dev.yml` provides the dependencies; backend and frontend run on the host.

| Node | Image / process | Port | Role |
|---|---|---|---|
| postgres | `postgres:17-alpine` | 5432 | FLUR database (roles `flur_migrator`, `flur_app`) |
| valkey | `valkey/valkey:8-alpine` | 6379 | Cache, pub/sub |
| authentik server/worker (+ own Postgres) | Authentik | 9000 | IdP, configured by a blueprint (`support/dev/authentik-blueprints/`): provider, application, group `flur-admins`, test users |
| backend (host) | `cargo run -p flur-server` | 8080 | API |
| frontend (host) | `bun dev` | 3000 | UI + BFF |

`support/dev/setup.sh` generates env files with dev secrets; `support/dev/scripts/start-docker.sh` starts the dependencies, `check-db-roles.sh` and `reset-docker.sh` support them. Host ports are overridable (`FLUR_DEV_*_PORT`). Details, logins and blueprint workflow: [`support/dev/DEV.md`](../../dev/DEV.md).

## 7.2 Production

Out of scope of this repository. The images from 7.3 are the interface; the topology is defined by the deploying repository. Horizontal-scaling requirements: [scalability](../concept/scalability.md).

## 7.3 Images and configuration (*implemented*: `support/docker/`, `.github/workflows/ci.yml`)

| Image | Content |
|---|---|
| `ghcr.io/<owner>/<repo>/backend` | Rust binary on `gcr.io/distroless/cc-debian12:nonroot`; runs migrations at startup (`migrate.rs`, separate migration URL) |
| `ghcr.io/<owner>/<repo>/frontend` | Next.js `standalone` output on `oven/bun:1-slim`, runs as `bun` |

| Tag | When | Mutable |
|---|---|---|
| `X.Y.Z` | every release (`X.Y.Z-dev.N` prerelease from `development`) | no |
| `X.Y`, `latest` | stable release from `main` | yes |
| `dev` | release from `development` | yes |

Both images always share the same version. Single architecture (the CI runner's); no multi-arch build, SBOM or tag-immutability check in the MVP.

Configuration only via environment variables, (development values: `support/dev/setup.sh`). The frontend reads them at runtime on the server (no build-time variables) – one image for every operator.

| Variable | Service | Purpose |
|---|---|---|
| `DATABASE_URL`, `DATABASE_POOL_SIZE` | backend | App role (no ownership, no `BYPASSRLS`) |
| `DATABASE_MIGRATION_URL` | backend | Migration owner role |
| `REDIS_URL` | backend | Cache, pub/sub |
| `OIDC_ISSUER`, `OIDC_AUDIENCE`, `OIDC_GROUPS_CLAIM`, `OIDC_ADMIN_GROUP` | backend | Token verification, global admin |
| `SECRETS_KEY` | backend | 32 bytes, base64, AEAD for instance secrets |
| `AUTHENTIK_API_TOKEN` | backend | Registration links for invitations (Authentik service account) |
| `PUBLIC_URL` | both | Invitation links, CSRF origin |
| `AUTH_SECRET`, `OIDC_ISSUER`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET` | frontend | Auth.js |
| `AUTH_URL` | frontend | Public origin; set it in production (Auth.js uses `trustHost`). The reverse proxy must overwrite `Host`, `X-Forwarded-Host` and `X-Forwarded-For`. |
| `API_INTERNAL_URL` | frontend | BFF target |
| `FLUR_ENABLED_MODULES` | backend | optional: subset of compiled-in modules |
| `FLUR_LOCALES` | frontend | enabled UI languages, default `de` |
| `FLUR_IMPRINT_URL`, `FLUR_PRIVACY_URL` | frontend | optional: the operator's imprint and privacy notice (absolute `http(s)` URLs), linked in the account sheet and on the kiosk pairing and invitation pages; unset or invalid = no link. The sign-in page is the IdP's: set the same links there |

## 7.4 CI and release (GitHub Actions, *implemented*: `.github/workflows/ci.yml`)

| Job | Content |
|---|---|
| `commit-lint` (PRs) | Conventional Commits and sign-off for every commit of the PR |
| `scripts` | SPDX headers, doc paths and links, script tests, dev-setup test, actionlint |
| `lint` | `cargo fmt --check`, clippy (`-D warnings`) |
| `deny` | `cargo deny check` (licences, advisories) |
| `test` | `cargo test --workspace`, OpenAPI snapshot must match `backend/openapi.json` |
| `frontend` | `bun run lint`, `bun run test`, `bun run build` |
| `release` (push) | semantic-release (`.releaserc.json`): prerelease `-dev.N` on `development`, stable on `main` |
| `release-image` | builds and pushes the backend and frontend image of the new version to ghcr.io |

All repository tooling scripts (`support/scripts/`) are TypeScript run with Bun; git hooks are installed with `support/scripts/install-git-hooks.sh`. The release has not run on GitHub yet, see [11.2](11-risks-and-technical-debt.md#112-technical-debt).
