// SPDX-License-Identifier: MIT

//! Context of routes that are not tenant-scoped (`/api/v1/me`, `/api/v1/admin/…`).

use axum::extract::{FromRef, FromRequestParts};
use axum::http::request::Parts;
use flur_module_api::{ApiError, Principal};

use super::{AuthUser, Authenticator, Identity};
use crate::audit::AuditActor;
use crate::authz::authorize;
use crate::tenancy::scope::RouteScope;

/// The authenticated user of a route outside a tenant. Taking it as an
/// extractor authenticates the caller and authorizes the route's declared
/// action (`Read` for `/me`, `Platform` for `/admin/…`) against a principal
/// without tenant role.
///
/// Devices are rejected with `403 forbidden`: kiosks have no personal or
/// platform surface.
#[derive(Clone, Debug)]
pub struct UserCtx {
    user: AuthUser,
    principal: Principal,
}

impl UserCtx {
    /// The authenticated user.
    #[must_use]
    pub fn user(&self) -> &AuthUser {
        &self.user
    }

    /// The principal (without tenant role).
    #[must_use]
    pub fn principal(&self) -> &Principal {
        &self.principal
    }

    /// The audit actor of this request.
    #[must_use]
    pub fn actor(&self) -> AuditActor {
        AuditActor::from_principal(&self.principal)
    }

    /// Checks the principal against an action decided by the handler.
    ///
    /// # Errors
    /// `403 forbidden`.
    pub fn authorize(&self, action: &flur_module_api::Action) -> Result<(), ApiError> {
        authorize(&self.principal, action).map_err(ApiError::from)
    }
}

impl<S> FromRequestParts<S> for UserCtx
where
    S: Send + Sync,
    Authenticator: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let scope = RouteScope::from_parts(parts)?;
        let identity = Identity::from_request_parts(parts, state).await?;
        let Identity::User(user) = identity else {
            return Err(ApiError::forbidden());
        };
        let principal = Principal::User {
            user_id: user.user_id,
            global_admin: user.global_admin,
            role: None,
            resident: None,
        };
        authorize(&principal, &scope.action()).map_err(ApiError::from)?;
        scope.mark_authorized();
        Ok(Self { user, principal })
    }
}
