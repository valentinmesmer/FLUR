// SPDX-License-Identifier: MIT

//! `GET /api/v1/me`: the caller, global-admin flag and memberships.

use axum::Json;
use axum::extract::{FromRef, State};
use flur_module_api::{Action, ApiError, ResidentId, TenantId, TenantRole, UserId};
use serde::Serialize;
use utoipa::ToSchema;

use super::{Authenticator, UserCtx};
use crate::authz::router::{CoreRouter, CoreRoutes};
use crate::tenancy::{Tenancy, parse_role};

/// The caller.
#[derive(Debug, Serialize, ToSchema)]
pub struct MeUser {
    /// The user's id.
    pub id: UserId,
    /// E-mail address from the IdP.
    pub email: Option<String>,
    /// Display name from the IdP.
    pub display_name: Option<String>,
    /// Preferred UI language; `null` = tenant default.
    pub locale: Option<String>,
}

/// A membership of the caller.
#[derive(Debug, Serialize, ToSchema)]
pub struct MeMembership {
    /// The flat.
    pub tenant_id: TenantId,
    /// URL slug of the flat.
    pub slug: String,
    /// Name of the flat.
    pub name: String,
    /// The caller's role there.
    pub role: TenantRole,
    /// The resident linked to the membership, if any.
    pub resident_id: Option<ResidentId>,
}

/// Body of `GET /api/v1/me`.
#[derive(Debug, Serialize, ToSchema)]
pub struct Me {
    /// The caller.
    pub user: MeUser,
    /// `true` for members of the IdP's admin group.
    pub global_admin: bool,
    /// The flats the caller belongs to.
    pub memberships: Vec<MeMembership>,
}

/// The caller's identity and memberships.
#[utoipa::path(
    get,
    path = "/api/v1/me", operation_id = "getMe",
    responses(
        (status = 200, description = "The caller", body = Me),
        (status = 401, description = "Not authenticated", body = flur_module_api::Problem),
    ),
    tag = "me"
)]
pub async fn me(ctx: UserCtx, State(tenancy): State<Tenancy>) -> Result<Json<Me>, ApiError> {
    let user = ctx.user();
    let memberships = tenancy
        .memberships_of(user.user_id, ctx.user().global_admin)
        .await?
        .into_iter()
        .map(|m| {
            Ok(MeMembership {
                tenant_id: m.tenant_id,
                slug: m.slug,
                name: m.name,
                role: parse_role(&m.role)?,
                resident_id: m.resident_id,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(Json(Me {
        user: MeUser {
            id: user.user_id,
            email: user.email.clone(),
            display_name: user.display_name.clone(),
            locale: user.locale.clone(),
        },
        global_admin: user.global_admin,
        memberships,
    }))
}

/// The self surface (`/me`).
#[must_use]
pub fn routes<S>() -> CoreRoutes<S>
where
    S: Clone + Send + Sync + 'static,
    Authenticator: FromRef<S>,
    Tenancy: FromRef<S>,
{
    CoreRouter::new().get("/me", Action::Read, me).build()
}
