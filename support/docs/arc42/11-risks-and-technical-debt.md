# 11. Risks and technical debt

> Status: updated for the implemented system (M0–M4 merged). Debt items are the open items of the MVP.

## 11.1 Risks

| ID | Risk | Impact | Mitigation |
|---|---|---|---|
| R1 | Tenant context missing in a code path (job, hook) | Empty results or failing writes, wrong assumptions in code | The transaction helper is the only database access for domain tables (`TenantCtx::tx()`, `JobCtx::tenant_tx()`); no automated isolation test yet |
| R2 | External APIs (Bring!, MVG, Transitous) are unofficial and change | Modules break | Isolated in modules, recorded fixtures, `integration_unavailable`, last known state in the UI. Wire formats are not yet verified against live responses (see 11.2) |
| R3 | Low-quality community modules | Security or UX issues | Strict module contract (`flur-module-api`), checklist, mandatory tests, maintainer review, module types can be disabled per platform |
| R4 | Parts of the Rust ecosystem are young (schema generation, Redis client) | Upgrade effort | Few, widely used crates; new dependencies only after approval (AGENTS.md) |
| R5 | Single maintainer as bottleneck | Slow reviews | Docs first, AI working rules, small changes |
| R6 | Time logic (periods, DST, time zones) | Wrong assignments or days | Injected `Clock`, central time functions, golden tests incl. DST |
| R7 | Redis outage in scaled operation | No live updates, more DB load | Treat errors as cache miss; the kiosk and clients re-fetch on reconnect |
| R8 | Permissive licence allows closed forks | Improvements of hosted variants may not flow back | Accepted deliberately: adoption and contributions matter more (ADR-013) |

## 11.2 Technical debt

### Deliberate simplifications (product level)

| ID | Simplification | Re-evaluate when |
|---|---|---|
| T1 | One tenant view for all kiosk devices | Flats need several kiosks with different content |
| T2 | Invitations are links only, no email delivery in v1 | Before the public hosted launch |
| T3 | No retention/erasure periods except audit (12 months) | Before the public hosted launch (GDPR concept) |
| T4 | No per-resident data export (GDPR access request) | Before the public hosted launch |
| T5 | Only `de` UI catalogs; no locale-change endpoint yet | A second language is requested |

### Open items (*to fix*)

| ID | Debt | Where |
|---|---|---|
| D1 | Input border contrast below 3:1 (WCAG 1.4.11) | `frontend/styles/tokens.css` |
| D2 | SSE route not in the OpenAPI document; token-expiry check (RT5) open because identity tokens carry no `exp` in the current model | `backend/crates/core/src/events/sse.rs`, `auth/` |
| D3 | Coverage not measured (no llvm-cov in CI); the coverage gates in [testing](../concept/testing.md) are not enforced | core |
| D4 | MVG, Transitous and Bring! upstream wire formats not verified against live responses; MVG line colours not in the API; Bring! client key | `backend/modules/mvg/`, `backend/modules/transit/`, `backend/modules/bring/` |
| D6 | Images and the CI release have not run on GitHub yet; CODEOWNERS is a placeholder | `.github/`, `support/docker/` |
| D7 | `next-auth` v5 is still a beta release | `frontend/package.json` |
| D8 | No end-to-end, visual-regression, a11y-scan or load tests (MVP cut) | – |
