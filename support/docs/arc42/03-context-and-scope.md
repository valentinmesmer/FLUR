# 3. Context and scope

## 3.1 Business context

```mermaid
flowchart LR
  GA([Global admin]) -- creates flats, invites tenant admins --> FLUR
  TA([Tenant admin]) -- manages flat, modules, view, kiosks --> FLUR
  U([User]) -- uses dashboard, acts for themselves --> FLUR
  K([Kiosk tablet]) -- shows tenant view, acts like a user --> FLUR
  FLUR -- login --> IDP[[OIDC IdP]]
  FLUR -- shopping lists --> BRING[[Bring! API]]
  FLUR -- departures --> MVG[[MVG API]]
  FLUR -- departures outside Munich --> TRANSITOUS[[Transitous API]]
```

| Partner | Input to FLUR | Output from FLUR |
|---|---|---|
| Global admin | Tenants, enabling module types | System status, platform audit |
| Tenant admin | Members, residents, module instances + configuration + secrets, tenant view, kiosk devices | Tenant audit |
| User | Completing chores, entries, shopping list, personal view | Dashboard, detail pages |
| Kiosk | Same domain actions as users (actor principle); audited by device id | Tenant view in full screen |
| OIDC IdP | Identity (`sub`, email, name, groups) | – |
| Bring! | List contents | Add/complete items on behalf of the flat |
| MVG | Departures, stop search | – |
| Transitous | Departures outside Munich, stop search (non-commercial, best effort) | – |

Further external services are added exclusively through new modules.

## 3.2 Technical context

```mermaid
flowchart LR
  B[Browser / tablet] -- HTTPS --> RP[Reverse proxy]
  RP --> WEB[frontend: Next.js BFF]
  WEB -- OIDC code flow + PKCE --> IDP[[OIDC IdP]]
  WEB -- internal HTTP, Bearer/Device --> API[backend: Rust API]
  API -- JWKS --> IDP
  API --> PG[(PostgreSQL)]
  API --> RD[(Redis / Valkey)]
  API -- HTTPS --> EXT[[Bring!, MVG, Transitous]]
```

| Interface | Protocol | Note |
|---|---|---|
| Browser ↔ frontend | HTTPS, httpOnly cookies (session or kiosk token) | Only public origin |
| frontend ↔ IdP | OIDC authorization code + PKCE, refresh token | Auth.js |
| frontend ↔ backend | HTTP/JSON on the internal network; SSE streamed | `Authorization: Bearer <jwt>` or `Device <token>` |
| backend ↔ IdP | JWKS over HTTPS | Signature verification, cached |
| backend ↔ PostgreSQL | Postgres protocol | Transaction-local GUCs, PgBouncer-compatible |
| backend ↔ Redis | RESP | Cache, pub/sub, counters |
| backend ↔ Bring!/MVG/Transitous | HTTPS/JSON | Only from modules; target URLs fixed in code |

## 3.3 Out of scope

- Native apps, mobile push notifications (backlog).
- Own user management with passwords (always the IdP).
- Billing for the hosted service.
- Devices with outdated browsers.
