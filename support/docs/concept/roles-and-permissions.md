# Roles & permissions

Design notes for authorization. Code: `backend/crates/module-api/src/authz.rs` (types, *implemented*), `backend/crates/core/src/authz/` (decision, *implemented*). Related: [multi-tenancy](multi-tenancy.md), [kiosk](kiosk.md), [residents](residents.md).

## Mental model

```
Principal ──┐
            ├──► authorize(principal, action) ──► Ok | Forbidden
Action ─────┘        (core::authz, the only place)
```

Endpoints declare *what kind* of action they are. The core decides *who* may do it. Modules never inspect roles; they learn *who is acting* from the context ([actor principle](#the-actor-principle)).

## Roles

| Role | Source | Scope | Purpose |
|---|---|---|---|
| **Global admin** | IdP group `OIDC_ADMIN_GROUP` (default `flur-admins`) | platform | Operates the platform: tenants, module types, system status; support access to all tenants (audited) |
| **Tenant admin** | `membership.role = tenant_admin` | one tenant | Manages the flat: members, residents, module instances and their secrets, tenant view, kiosks |
| **User** | `membership.role = member` | one tenant | Uses the flat |
| **Kiosk** | paired device | one tenant | Wall tablet; uses the flat, no administration |

A user can be tenant admin in flat A and member in flat B. Global admin applies in addition to any membership.

## The actor principle

**User and kiosk are equal actors.** Whoever uses the flat – a signed-in person or the wall tablet – may read everything and do everything a member may do, for any resident. There is no "only for themselves" and no "kiosk acts for all": permissions do not depend on *which kind* of actor it is. Only administration (`Manage`, `Platform`) stays bound to roles.

What the actor changes is exactly two things:

1. **The audit trail.** An account is recorded with its **user id**, a kiosk only with its **kiosk device id** ([audit-log](audit-log.md)). Whom the action concerns is the audit *subject*, set by the module.
2. **What is already known.** The context tells every module who is acting, so it need not ask what the context answers:

| Actor | `resident` (the implicit subject) | Consequence for modules |
|---|---|---|
| User with linked resident | that resident | "for whom?" is not asked: an absence entered by a user is the user's own |
| User without link | none | ask where it matters |
| Kiosk | none | ask where it matters (who is entering the absence? who did the chore?) |

A module asks "for whom?" or "as whom?" only where the answer is not obvious and matters (an absence needs a resident; a chore tick does not, the chore already belongs to someone). A user may still pick another resident where a module offers it.

```rust
// backend: module-api, `ctx.actor()` on every context
pub enum Actor {
    User { user_id: UserId, resident: Option<ResidentId> },
    Kiosk { kiosk_id: KioskId },
}
actor.resident()   // Some(own resident) | None → ask
actor.is_kiosk()
```

```ts
// frontend: @/module-sdk, `useActor()`; the host surface (dashboard, kiosk, …) declares the kind
interface Actor { kind: "user" | "kiosk"; resident: ResidentOption | null; isAdmin: boolean }
```

## Actions

```rust
pub enum Action {
    Read,    // read tenant content
    Act,     // domain action (write in a module); any resident
    Manage,  // administer the tenant
    Platform // administer the platform
}
```

| Action | Global admin | Tenant admin | Member | Kiosk |
|---|:-:|:-:|:-:|:-:|
| `Read` | ✓ | ✓ | ✓ | ✓ |
| `Act` | ✓ | ✓ | ✓ | ✓ |
| `Manage` | ✓ | ✓ | – | – |
| `Platform` | ✓ | – | – | – |

```rust
pub fn authorize(p: &Principal, a: &Action) -> Result<(), AuthzError> {
    match (p, a) {
        (User { global_admin: true, .. }, _) => Ok(()),
        (_, Platform) => Err(AuthzError::Forbidden),
        (User { role: Some(TenantAdmin), .. }, _) => Ok(()),
        (_, Manage) => Err(AuthzError::Forbidden),
        (_, Read | Act) => Ok(()),
    }
}
```

## Rules

1. **P1** Every route is registered with exactly one `Action` (route builder requires it; no action → compile error). Module routes use `ModuleRouter`, core routes `CoreRouter` (`core/src/authz/router.rs`); handlers take `TenantCtx` (tenant routes) or `UserCtx` (`/me`, `/admin/…`) as their first argument, which authenticates, resolves the tenant (404), authorizes the declared action (403) and lets the body be parsed only afterwards. A route that answers successfully without having authorized is turned into a 500 by the scope middleware.
2. **P2** `authorize()` is the only permission decision in the codebase. No role checks in handlers, modules or SQL.
3. **P3** *Actor principle:* `Read` and `Act` are open to every actor. A module never restricts a domain action to "the own resident"; it never inspects roles or the kind of principal to decide a permission. It reads `ctx.actor()` only to default or ask ("for whom?").
4. **P4** Every `Act`/`Manage`/`Platform` write records an audit event with the actor (user id **or** kiosk id) and, where a resident is concerned, the subject ([audit-log](audit-log.md)).
5. **P5** Responses expose capabilities the UI needs (e.g. `can_complete`: "is the round still open?") computed by the module's domain rules; permission differences exist only for `Manage`, which the UI learns from `useActor().isAdmin`. The frontend never re-implements rules.
6. **P6** A disabled user (`app_user.disabled_at`) or revoked kiosk gets 401 on every request.
7. **P7** At least one tenant admin must remain per tenant (`last_tenant_admin`). This guards demoting, removing and leaving. A move-out never takes an admin away (P9).
9. **P9** *Entry rule:* member and tenant admin are two separate things, and the residency binds only the member. A member enters a flat (and sees it in `/me`) only while the linked resident lives there today; a member without a resident link is out. A tenant admin always enters: without a resident link, and also when the linked resident has moved out or has not moved in yet. Their access ends only when another admin demotes or removes them. A user acts as their linked resident only while that resident lives in the flat; otherwise the principal has no resident, so "for whom?" defaults stay empty. Global admins are not bound by the entry rule. Everyone else gets `404` like a non-member. For a member the rule is derived on every request from the resident's dates: "moved out" means `exit_date ≤ today` in the tenant's time zone (the move-out day already counts), nothing is stored and no job runs, so a future-dated move-out takes effect by itself. Open realtime streams end at their next re-check (RT5). The IdP account is never touched. Code: `Tenancy::resolve` / `may_enter` / `memberships_of`. *implemented*.

## Golden test cases

| # | Principal | Action | Expected |
|---|---|---|---|
| R1 | global admin without membership | `GET /tenants/{t}/instances` | 200, audit `actor_role = global_admin` for writes |
| R2 | tenant admin of tenant A | any endpoint of tenant B | 404 |
| R3 | member | `PUT /tenants/{t}/instances/{id}` | 403 |
| R4 | kiosk | `PUT /tenants/{t}/views/tenant/kiosk`, `POST /residents/move-in` | 403 |
| R5 | kiosk | `PUT /tenants/{t}/views/me/{layout}` | 403 |
| R6 | member without resident | any tenant endpoint | 404 (P9) |
| R6b | tenant admin without resident | `GET /tenants/{t}/members` | 200 |
| R6c | member whose resident has `exit_date` ≤ today, or `entry_date` in the future | tenant endpoint, `/me`, open stream | 404, flat not listed, stream ends (P9) |
| R6d | member whose resident has `exit_date` = tomorrow | tenant endpoint | allowed (P9) |
| R6e | tenant admin whose resident has `exit_date` ≤ today, or `entry_date` in the future | tenant endpoint, `/me`, open stream | allowed, flat listed, stream stays open (P9) |
| R12 | the only tenant admin | demote, remove or leave | 409 `last_tenant_admin` (P7); with any other tenant admin, also one who moved out: allowed; the move-out of their resident: always allowed |
| R7 | member with resident R2 | complete chore of R3 | 200, audit actor = user id, subject R3 |
| R8 | kiosk | complete chore of R3 | 200, audit actor = kiosk id, subject R3 |
| R9 | disabled user | any | 401 |
| R10 | full matrix | 4 principals × 4 action kinds | table test equals matrix above (`core/src/authz/mod.rs`) |
| R11 | user with resident / kiosk | create an absence without `resident_id` | own resident / 422 |

Tests: R6–R6e `entry_rule` and `a_member_loses_the_flat_on_the_move_out_day` (also the acting resident) in `core/src/tenancy/mod.rs`; R12 `any_other_admin_counts_as_the_remaining_one` in `core/src/tenants/members.rs` (database tests need `FLUR_TEST_DATABASE_URL`); R7 and R8 `module-api/tests/contract.rs` (`every_actor_may_act`) and the module database tests; R10 `matrix_is_the_documented_one` in `core/src/authz/mod.rs`; R11 `modules/calendar/tests/database.rs`. R1–R5 and R9 have no test yet.

## Source map

| Topic | Path |
|---|---|
| `Principal`, `Actor`, `Action` (*implemented*) | `backend/crates/module-api/src/authz.rs` |
| `authorize()`, `CoreAuthorizer` (*implemented*) | `backend/crates/core/src/authz/mod.rs` |
| Core route builder with mandatory action (*implemented*) | `backend/crates/core/src/authz/router.rs` |
| Route builder enforcing actions (*implemented*) | `backend/crates/module-api/src/router.rs` |
