// SPDX-License-Identifier: MIT

//! Principals, actors, roles and actions (concept doc `roles-and-permissions`).
//!
//! Endpoints declare *what kind* of action they are ([`Action`]); the core
//! decides *who* may perform it (`authorize(principal, action)`, implemented in
//! `flur-core`, exposed to modules through [`Authorizer`](crate::Authorizer)).
//! Modules never inspect roles; they ask who is acting through [`Actor`].

use std::future::Future;
use std::pin::Pin;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::ids::{KioskId, ResidentId, TenantId, UserId};

/// Boxed, sendable future used by type-erased async callbacks.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Role of a user inside one tenant (`membership.role`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TenantRole {
    /// Manages the flat: members, residents, instances, secrets, views, kiosks.
    TenantAdmin,
    /// Uses the flat.
    Member,
}

/// The authenticated caller of a request.
///
/// A user can be tenant admin in one flat and member in another, so `role` and
/// `resident` are relative to the tenant of the current request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Principal {
    /// A human, authenticated via OIDC.
    User {
        /// The user.
        user_id: UserId,
        /// Member of the IdP group for global admins; applies in addition to any membership.
        global_admin: bool,
        /// Role in the request's tenant; `None` without membership (e.g. global admin support access).
        role: Option<TenantRole>,
        /// The resident linked to the membership, if any. Without it only shared actions are possible.
        resident: Option<ResidentId>,
    },
    /// A paired wall tablet, bound to one tenant.
    Kiosk {
        /// The device.
        kiosk_id: KioskId,
        /// The tenant it is paired with.
        tenant_id: TenantId,
    },
}

impl Principal {
    /// Who is acting, as module code sees it: no roles, only the kind of caller.
    #[must_use]
    pub fn actor(&self) -> Actor {
        match self {
            Self::User {
                user_id, resident, ..
            } => Actor::User {
                user_id: *user_id,
                resident: *resident,
            },
            Self::Kiosk { kiosk_id, .. } => Actor::Kiosk {
                kiosk_id: *kiosk_id,
            },
        }
    }
}

/// Who is acting in the current request (the *actor principle*, concept doc
/// `roles-and-permissions`).
///
/// Every actor may do everything a flat member may do – which kind of caller it
/// is changes nothing about permissions, only about the audit trail (user id
/// versus kiosk id) and about what is already known: a user with a linked
/// resident acts as that resident, a kiosk acts as nobody in particular.
/// Modules use [`Actor::resident`] to skip a "for whom?" question and ask only
/// when it is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Actor {
    /// A signed-in person.
    User {
        /// The user.
        user_id: UserId,
        /// The resident linked to the user in this flat, if any.
        resident: Option<ResidentId>,
    },
    /// A paired wall tablet.
    Kiosk {
        /// The device.
        kiosk_id: KioskId,
    },
}

impl Actor {
    /// The resident the actor is, if any: the linked resident of a user. A kiosk
    /// and a user without link have none; modules ask for whom the action is.
    #[must_use]
    pub fn resident(&self) -> Option<ResidentId> {
        match self {
            Self::User { resident, .. } => *resident,
            Self::Kiosk { .. } => None,
        }
    }

    /// `true` for a kiosk device.
    #[must_use]
    pub fn is_kiosk(&self) -> bool {
        matches!(self, Self::Kiosk { .. })
    }
}

/// What kind of operation an endpoint performs. Every route declares exactly one
/// (rule P1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Read tenant content. Every actor.
    Read,
    /// A domain action (write something in a module). Every actor, for any
    /// resident; who it concerns is recorded as the audit subject.
    Act,
    /// Administer the tenant. Tenant admins.
    Manage,
    /// Administer the platform. Global admins.
    Platform,
}

/// The authorization decision failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AuthzError {
    /// The principal may not perform the action (maps to 403 `forbidden`).
    #[error("forbidden")]
    Forbidden,
}
