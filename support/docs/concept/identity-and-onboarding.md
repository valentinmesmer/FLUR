# Identity & onboarding

Design notes for authentication, users, tenants and invitations. Code: `backend/crates/core/src/auth/` (*implemented*), `backend/crates/core/src/tenants/` (*implemented*), `frontend/app/sign-in/`, `frontend/app/api/auth/` (login, sign-out, session: *implemented*; `/invite/[token]`: *implemented*, T18). Related: [roles-and-permissions](roles-and-permissions.md), [kiosk](kiosk.md).

## Mental model

```
Global admin ──creates──► tenant
Admin ──personal invitation (e-mail, resident, role)──► one link
                                     │
person without account ──► IdP registration (address fixed) ──┐
person with account ─────► sign-in ───────────────────────────┴─► membership(tenant, user, role, resident)
```

An admin gives access in one step and sends one link. The IdP is invite-only; FLUR creates no accounts and sets no passwords, it only asks the IdP for a personal registration link when the invited person wants an account ([ADR-003](../arc42/09-architecture-decisions.md#adr-003--oidc-idp-for-identity-memberships-in-flur), [ADR-017](../arc42/09-architecture-decisions.md#adr-017--flats-are-created-by-global-admins-only)). Every access is linked to a resident; only a tenant admin may be invited without one (e.g. a landlord).

## Token verification (backend, *implemented*)

The access token comes in `Authorization: Bearer <jwt>`; devices use `Authorization: Device <token>` ([kiosk](kiosk.md)). Every failure is the same `401 unauthenticated`; the reason is only logged. Without `OIDC_ISSUER` and `OIDC_AUDIENCE` every request is rejected (a warning is logged at startup).

| Check | Rule |
|---|---|
| Signature | Asymmetric (RS256/ES256) via JWKS (`jwks_uri` discovered from `<issuer>/.well-known/openid-configuration`, whose `issuer` must match); cache, refresh on unknown `kid` – at most once per 10 s, so random `kid`s cannot flood the IdP; full refresh after 6 h; keys that cannot be parsed are skipped |
| Claims | `iss == OIDC_ISSUER`, `aud` contains `OIDC_AUDIENCE`, `exp`/`nbf` with 60 s leeway |
| Identity | `sub` → `app_user.oidc_sub` (JIT insert); `email`, `name` (fallback `preferred_username`) updated on change, absent claims never erase stored values; `last_login_at` refreshed at most every 15 min |
| Global admin | `OIDC_GROUPS_CLAIM` (default `groups`) contains `OIDC_ADMIN_GROUP` |
| Disabled | `app_user.disabled_at` set → 401 |

## `GET /api/v1/me`

The caller: `{ user: {id, email, display_name, locale}, global_admin, memberships: [{tenant_id, slug, name, role, resident_id}] }`. Memberships of archived flats are omitted. A kiosk device gets 403 (no personal surface).

## Tables

`app_user`, `tenant`, `membership` and `invitation` are *implemented* in the single initial migration `backend/migrations/20261113100000_init.sql` (platform tables without RLS, filtered explicitly by tenant); `membership(tenant_id, resident_id)` references `resident`.

```sql
create table app_user (
  id            uuid primary key default gen_random_uuid(),
  oidc_sub      text not null unique,
  email         text,
  display_name  text,
  locale        text,                      -- preferred UI language, null = tenant/default
  disabled_at   timestamptz,
  created_at    timestamptz not null default now(),
  last_login_at timestamptz
);

create table tenant (
  id          uuid primary key default gen_random_uuid(),
  slug        text not null unique check (slug ~ '^[a-z0-9-]{3,40}$'),
  name        text not null,
  timezone    text not null,               -- IANA, validated
  locale      text not null default 'de',
  created_at  timestamptz not null default now(),
  archived_at timestamptz
);

create type tenant_role as enum ('tenant_admin', 'member');

create table membership (
  tenant_id   uuid not null references tenant on delete cascade,
  user_id     uuid not null references app_user on delete cascade,
  role        tenant_role not null default 'member',
  resident_id uuid,                        -- FK (tenant_id, resident_id) → resident
  joined_at   timestamptz not null default now(),
  primary key (tenant_id, user_id)
);
create unique index membership_resident_unique on membership (tenant_id, resident_id) where resident_id is not null;

create table invitation (
  id          uuid primary key default gen_random_uuid(),
  tenant_id   uuid not null references tenant on delete cascade,
  token_hash  bytea not null unique,
  role        tenant_role not null default 'member',
  email       text not null,               -- lowercased
  resident_id uuid not null,
  created_by  uuid not null references app_user,
  created_at  timestamptz not null default now(),
  expires_at  timestamptz not null,
  used_at     timestamptz,
  revoked_at  timestamptz
);
```

## Flows

All *implemented*.

**Create a flat (global admin):** `POST /api/v1/admin/tenants {name, slug, timezone, locale}` → the flat. The UI then opens the invitation dialog for its first admin.

**Invite (tenant admin, or global admin for the role `tenant_admin` from the platform flat list):** `POST /api/v1/tenants/{t}/invitations {role, email, resident_id | new_resident {first_name, last_name} | without_resident: true}` (`without_resident` only with `role: tenant_admin`, otherwise 422; the invitation then has `resident_id: null`) → link `PUBLIC_URL/invite/<token>`, shown once with a ready-to-send message, share, copy and QR code. A new person moves in today, in the same transaction. A resident who already has access gets 409 `resident_already_linked`. FLUR sends no mail.

**Open the link, no account:** "Konto erstellen" calls the public `POST /api/v1/invitations/{token}/registration` → FLUR creates a single-use Authentik invitation (valid 1 hour, name and e-mail as `fixed_data`) and redirects to its enrollment link. The person sets a user name and password (the address is read-only) and confirms the e-mail. Authentik can only redirect to itself, so the link ends at the application's launch URL (= `PUBLIC_URL`); a cookie (`flur_invite`, 1 hour, httpOnly) set before leaving makes the start page continue with the invitation. In another browser the person opens the invitation link again.

**Open the link, signed in:** the page asks for confirmation; the button calls `POST /api/v1/invitations/{token}/accept` → membership linked to the resident → `/t/[slug]`.

**Change a link:** `PATCH …/members/{user_id}` can move the resident link, never remove it.

**Leave (any member, self):** `DELETE /api/v1/me/memberships/{tenant_id}` → 204; the membership is removed and `tenant.membership.left` is audited. A global admin without membership has nothing to leave. The last tenant admin gets 409 `last_tenant_admin` (P8).

**No flat:** a logged-in user without membership sees an empty state explaining that a flat admin must invite them.

## Rules

1. **I1** Tokens (invitation, pairing) are 256-bit random, base64url, stored as SHA-256 only.
2. **I2** Accepting is idempotent for an existing member (no second membership, role unchanged).
3. **I3** Expired, revoked or already used invitations → 400 `invitation_invalid` (no detail which).
4. **I4** Invitations with role `tenant_admin` can be created by tenant admins and global admins.
5. **I5** Accepting is rate-limited (10/min per user, scope `invitation_accept`, 429 `rate_limited`); without Redis it admits everything.
6. **I6** An invitation is valid for 7 days.
7. **I7** Registration links are rate-limited per invitation (scope `invitation_registration`, 5 per 10 minutes). Without a usable invitation: 400 `invitation_invalid`. Without `AUTHENTIK_API_TOKEN` or when the IdP fails: 503 `registration_unavailable`.
8. **I8** *(implemented)* When a member leaves, is removed or is demoted from `tenant_admin` to `member`, every still-active invitation of that flat that this user created is revoked (`revoked_at`) in the same transaction and audited like a manual revoke (`tenant.invitation.revoked`). Used, expired and already revoked invitations, invitations of other creators (global admins without membership included) and of other flats are untouched.
9. **I9** *(implemented)* The token is part of the URL, so the frontend answers `/invite/*` with `Referrer-Policy: no-referrer`, `Cache-Control: no-store` and `X-Robots-Tag: noindex, nofollow` (`frontend/next.config.ts`).
10. **I10** Only an account whose e-mail equals the invited address (ignoring case) can accept; otherwise 403 `invitation_email_mismatch`. *(implemented)* If the access token says `email_verified: false`, a matching address is refused with 403 `invitation_email_unverified`. A token without the claim is accepted, so the IdP must guarantee that users cannot give themselves an unverified address.
11. **I11** *(implemented)* *Account lock.* The job `accounts.lock` (every 5 minutes, only with `AUTHENTIK_API_TOKEN`) deactivates the Authentik user whose linked resident has moved out and who is needed nowhere else: no membership with a resident who lives there or will, no tenant admin role without a resident, no open invitation to their address. It marks the user with the attribute `flur_locked` and reactivates only marked users, as soon as one of those conditions holds again (an invitation is enough, so inviting someone again unlocks them). Superusers, members of `OIDC_ADMIN_GROUP` and already inactive users are left alone. Nothing is stored in FLUR. A membership removed before the job ran leaves no move-out behind and locks nothing. The OIDC subject must be the Authentik user id (provider `sub_mode: user_id`).

Implementation notes (*implemented*): validity (revoked, expired, not yet used) is decided in database time (`now()`) so that list, registration and accept agree. Accepting an invitation of an existing member returns the membership unchanged and does not count as a second use (I2). The `invitations.prune` job (invitations that expired or were revoked more than 30 days ago; `tenants::invitations::prune`) is registered with the job runner in `jobs/builtin.rs`. Resident links are checked through the `ResidentsProvider` seam, backed by `residents::read::CoreResidents` in the server (`NoResidents`, which refuses every link, remains for tests).

## Authentik reference setup

Provider "OAuth2/OpenID": confidential client, redirect `PUBLIC_URL/api/auth/callback/oidc`, **signing key = certificate** (otherwise HS256, not verifiable via JWKS), scopes `openid email profile offline_access`, access token 5–10 min, refresh token 30 days. Group `flur-admins`. **Invite-only enrollment:** the enrollment flow `default-enrollment-flow` (email verification enabled, SMTP configured) starts with an *Invitation stage* (`continue_flow_without_invitation: false`) with the lowest order; the login identification stage has no enrollment flow. The `email` prompt is of type **`text_read_only`**, so the address cannot differ from the invitation's. Users must not be able to change their address afterwards. The email scope mapping may omit `email_verified`; if it sends the claim, it must be true for verified addresses, otherwise nobody can accept. The application's launch URL is `PUBLIC_URL`. The provider's subject mode is **"based on the user's ID"** (`sub_mode: user_id`). A service account with an API token (backend `AUTHENTIK_API_TOKEN`) has exactly the permissions `add_invitation`, `view_flow`, `view_user` and `change_user`. Base URL and application slug come from `OIDC_ISSUER`. The dev stack ships all of this as a blueprint (`support/dev/authentik-blueprints/`). The production Authentik is deployed from another repository and needs the same settings. With another IdP, or without the token, only people who already have an account can accept.

The first global admin is the IdP's bootstrap account; everyone else arrives through an invitation.

Network isolation (VPN, IP allow-lists) is deliberately not part of the setup.

## Golden test cases

| # | Given | Expected |
|---|---|---|
| ID1 | Token signed HS256 | 401 |
| ID2 | Token with foreign `aud` | 401 |
| ID3 | New `sub` | `app_user` created, `/me` returns no memberships |
| ID4 | User in group `flur-admins` | `/me.global_admin = true` |
| ID5 | Invitation accepted twice by same user | one membership |
| ID6 | Invitation for a resident already linked to someone else | 409 `resident_already_linked` |
| ID7 | Expired invitation | 400 `invitation_invalid` |
| ID8 | Account `Anna@Example.org` accepts an invitation for `anna@example.org` | accepted |
| ID9 | Account with another or no address accepts | 403 `invitation_email_mismatch` |
| ID10 | Registration without `AUTHENTIK_API_TOKEN` | 503 `registration_unavailable` |
| ID14 | Token with `email_verified: false` accepts an invitation for its address | 403 `invitation_email_unverified`; without the claim: accepted |
| ID13 | resident moved out, no other flat | account locked (I11); with another flat or an open invitation it stays or is reactivated |

Tests: ID8–ID9 are table tests in `invitations.rs`, ID10 is a test in `tenants/idp.rs`, ID14 covers the claim parsing in `auth/oidc.rs`, ID13 table tests in `tenants/account_lock.rs` and `tenants/idp.rs`; the invitation revocation of I8 is an ignored database test (`FLUR_TEST_DATABASE_URL`) in `invitations.rs`, called by leave, remove and demote (`members.rs`). Token verification and group claims have unit tests in `auth/`; the other cases have no test.

## Source map

| Topic | Path |
|---|---|
| JWKS, token verification (*implemented*) | `backend/crates/core/src/auth/oidc.rs` |
| `Authenticator`, `Identity`, extractors (*implemented*) | `backend/crates/core/src/auth/mod.rs`, `auth/ctx.rs` |
| JIT user provisioning (*implemented*) | `backend/crates/core/src/auth/users.rs` |
| Opaque tokens: generate, SHA-256 (rule I1) (*implemented*) | `backend/crates/core/src/auth/token.rs` |
| `GET /api/v1/me` (*implemented*) | `backend/crates/core/src/auth/me.rs` |
| ~~Fake IdP and signed test tokens~~ (removed, see [testing](testing.md)) | – |
| Tenants, memberships, invitations (*implemented*) | `backend/crates/core/src/tenants/` (`tenant.rs`, `members.rs`, `invitations.rs`, `audit.rs`) |
| IdP client: registration links, account locks (*implemented*) | `backend/crates/core/src/tenants/idp.rs` |
| Account lock job (*implemented*) | `backend/crates/core/src/tenants/account_lock.rs` |
| Global admin API (*implemented*) | `backend/crates/core/src/tenants/admin.rs` |
| Auth.js config | `frontend/lib/auth.ts` |
| Invite pages | `frontend/app/(auth)/invite/[token]/` |
| Invite page headers (I9) | `frontend/next.config.ts` |
