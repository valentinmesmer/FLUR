// SPDX-License-Identifier: MIT

//! Authorization: the only permission decision in the codebase (rule P2).
//!
//! ```text
//! Principal ──┐
//!             ├──► authorize(principal, action) ──► Ok | Forbidden
//! Action ─────┘
//! ```
//!
//! Endpoints declare *what kind* of action they are; [`authorize`] decides
//! *who* may perform it (concept doc `roles-and-permissions`, matrix R10).
//! Modules receive the decision through [`CoreAuthorizer`], the implementation
//! of the [`Authorizer`] contract the core injects into every tenant context.
//! The route builder [`router::CoreRouter`] makes the action mandatory for core
//! routes, like `ModuleRouter` does for module routes (rule P1).

pub mod router;

use flur_module_api::{Action, Authorizer, AuthzError, Principal, TenantRole};

/// Decides whether `principal` may perform `action`.
///
/// Users and kiosks are equal actors: both may `Read` and `Act` for any resident.
/// Only administration is role-bound.
///
/// | Action | Global admin | Tenant admin | Member | Kiosk |
/// |---|:-:|:-:|:-:|:-:|
/// | `Read` | yes | yes | yes | yes |
/// | `Act` | yes | yes | yes | yes |
/// | `Manage` | yes | yes | no | no |
/// | `Platform` | yes | no | no | no |
///
/// # Errors
/// [`AuthzError::Forbidden`].
pub fn authorize(principal: &Principal, action: &Action) -> Result<(), AuthzError> {
    use Action::{Act, Manage, Platform, Read};
    match (principal, action) {
        (
            Principal::User {
                global_admin: true, ..
            },
            _,
        ) => Ok(()),
        (_, Platform) => Err(AuthzError::Forbidden),
        (
            Principal::User {
                role: Some(TenantRole::TenantAdmin),
                ..
            },
            _,
        ) => Ok(()),
        (_, Manage) => Err(AuthzError::Forbidden),
        (_, Read | Act) => Ok(()),
    }
}

/// The core's [`Authorizer`]: delegates to [`authorize`].
#[derive(Clone, Copy, Debug, Default)]
pub struct CoreAuthorizer;

impl Authorizer for CoreAuthorizer {
    fn authorize(&self, principal: &Principal, action: &Action) -> Result<(), AuthzError> {
        authorize(principal, action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flur_module_api::{KioskId, ResidentId, TenantId, UserId};

    fn user(
        global_admin: bool,
        role: Option<TenantRole>,
        resident: Option<ResidentId>,
    ) -> Principal {
        Principal::User {
            user_id: UserId::new(),
            global_admin,
            role,
            resident,
        }
    }

    #[test]
    fn matrix_is_the_documented_one() {
        let principals = [
            (
                "global admin",
                user(true, None, None),
                [true, true, true, true],
            ),
            (
                "tenant admin",
                user(false, Some(TenantRole::TenantAdmin), None),
                [true, true, true, false],
            ),
            (
                "member",
                user(false, Some(TenantRole::Member), Some(ResidentId::new())),
                [true, true, false, false],
            ),
            (
                "member without resident",
                user(false, Some(TenantRole::Member), None),
                [true, true, false, false],
            ),
            (
                "kiosk",
                Principal::Kiosk {
                    kiosk_id: KioskId::new(),
                    tenant_id: TenantId::new(),
                },
                [true, true, false, false],
            ),
        ];
        let actions = [Action::Read, Action::Act, Action::Manage, Action::Platform];
        for (name, principal, expected) in principals {
            for (action, allowed) in actions.iter().zip(expected) {
                assert_eq!(
                    authorize(&principal, action).is_ok(),
                    allowed,
                    "{name} / {action:?}"
                );
            }
        }
    }
}
