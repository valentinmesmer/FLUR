// SPDX-License-Identifier: MIT
// explicit tenant filter: `membership` is a platform table without RLS (multi-tenancy rule M2),
// so every query in this file filters by tenant_id by hand.

//! Memberships of a flat: list, role and resident link, removal.
//!
//! The last tenant admin cannot be demoted or removed (rule P8, golden case
//! `last_tenant_admin`). A resident link is validated through the residents
//! reader (it must exist in the flat) and can belong to one membership only (ID6).

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use flur_module_api::{
    ApiError, ApiJson, ResidentId, TenantId, TenantRole, UserId, ValidationErrors,
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use utoipa::ToSchema;

use super::invitations::revoke_active_created_by;
use super::{ResidentsProvider, audit_record, db_error, into_error, is_unique_violation, role_str};
use crate::audit::{AuditActor, write_event};
use crate::auth::UserCtx;
use crate::tenancy::{Tenancy, TenantCtx, parse_role};

/// A member of the flat as the admin sees it.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct MemberView {
    /// The user.
    #[schema(value_type = String, format = Uuid)]
    pub user_id: UserId,
    /// E-mail address from the IdP.
    pub email: Option<String>,
    /// Display name from the IdP.
    pub display_name: Option<String>,
    /// Role in the flat.
    pub role: TenantRole,
    /// The resident linked to the membership, if any.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub resident_id: Option<ResidentId>,
    /// When the user joined.
    pub joined_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct MemberRow {
    user_id: UserId,
    email: Option<String>,
    display_name: Option<String>,
    role: String,
    resident_id: Option<ResidentId>,
    joined_at: DateTime<Utc>,
}

impl MemberRow {
    fn into_view(self) -> Result<MemberView, ApiError> {
        Ok(MemberView {
            user_id: self.user_id,
            email: self.email,
            display_name: self.display_name,
            role: parse_role(&self.role)?,
            resident_id: self.resident_id,
            joined_at: self.joined_at,
        })
    }
}

async fn fetch_member(
    conn: &mut PgConnection,
    tenant_id: flur_module_api::TenantId,
    user_id: UserId,
) -> Result<Option<MemberView>, ApiError> {
    let row: Option<MemberRow> = sqlx::query_as(
        "select m.user_id, u.email, u.display_name, m.role::text as role, m.resident_id, m.joined_at \
         from membership m join app_user u on u.id = m.user_id \
         where m.tenant_id = $1 and m.user_id = $2",
    )
        .bind(tenant_id)
        .bind(user_id)
        .fetch_optional(conn)
        .await
        .map_err(db_error)?;
    row.map(MemberRow::into_view).transpose()
}

/// Parses the `{user_id}` path segment; a malformed id names no member.
fn user_from_path(raw: &str) -> Result<UserId, ApiError> {
    raw.parse().map_err(|_| ApiError::not_found())
}

/// The members of the flat (tenant admins).
#[utoipa::path(
    get,
    path = "/api/v1/tenants/{tenant_id}/members", operation_id = "listMembers",
    params(("tenant_id" = String, Path, description = "The flat")),
    responses(
        (status = 200, description = "All members", body = [MemberView]),
        (status = 403, description = "Not a tenant admin", body = flur_module_api::Problem),
    ),
    tag = "tenants"
)]
pub async fn list(ctx: TenantCtx) -> Result<Json<Vec<MemberView>>, ApiError> {
    let rows: Vec<MemberRow> = {
        let mut conn = ctx.tx().await?;
        sqlx::query_as(
            "select m.user_id, u.email, u.display_name, m.role::text as role, m.resident_id, m.joined_at \
             from membership m join app_user u on u.id = m.user_id \
             where m.tenant_id = $1 order by m.joined_at, m.user_id",
        )
            .bind(ctx.tenant_id())
            .fetch_all(&mut *conn)
            .await
            .map_err(db_error)?
    };
    rows.into_iter()
        .map(MemberRow::into_view)
        .collect::<Result<Vec<_>, _>>()
        .map(Json)
}

/// Body of `PATCH …/members/{user_id}`: absent fields stay. A resident link can
/// be moved to another resident, never removed.
#[derive(Debug, Deserialize, ToSchema)]
pub struct MemberUpdate {
    /// New role.
    pub role: Option<TenantRole>,
    /// New resident link.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub resident_id: Option<ResidentId>,
}

/// Changes role and/or resident link of a member.
#[utoipa::path(
    patch,
    path = "/api/v1/tenants/{tenant_id}/members/{user_id}", operation_id = "updateMember",
    params(
        ("tenant_id" = String, Path, description = "The flat"),
        ("user_id" = String, Path, description = "The member"),
    ),
    request_body = MemberUpdate,
    responses(
        (status = 200, description = "The updated member", body = MemberView),
        (status = 404, description = "No such member", body = flur_module_api::Problem),
        (status = 409, description = "Last tenant admin or resident already linked", body = flur_module_api::Problem),
        (status = 422, description = "Unknown resident", body = flur_module_api::Problem),
    ),
    tag = "tenants"
)]
pub async fn update(
    ctx: TenantCtx,
    Path((_tenant, raw_user)): Path<(String, String)>,
    State(residents): State<Arc<dyn ResidentsProvider>>,
    ApiJson(body): ApiJson<MemberUpdate>,
) -> Result<Json<MemberView>, ApiError> {
    let user_id = user_from_path(&raw_user)?;

    // The residents reader may open the request transaction itself: check before locking.
    if let Some(resident) = body.resident_id {
        let reader = residents.reader(&ctx).await?;
        if reader.get(resident).await?.is_none() {
            let mut errors = ValidationErrors::new();
            errors.push("resident_id", "unknown");
            into_error(errors)?;
        }
    }

    let (view, revoked) = {
        let mut conn = ctx.tx().await?;
        let current: Option<(String, Option<ResidentId>)> = sqlx::query_as(
            "select role::text, resident_id from membership \
             where tenant_id = $1 and user_id = $2 for update",
        )
        .bind(ctx.tenant_id())
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db_error)?;
        let (current_role, current_resident) = current.ok_or_else(ApiError::not_found)?;
        let current_role = parse_role(&current_role)?;
        let new_role = body.role.unwrap_or(current_role);
        let new_resident = body.resident_id.or(current_resident);
        let mut revoked = Vec::new();

        if current_role == TenantRole::TenantAdmin {
            // P7: demoting, or linking to a resident who does not stay, takes an admin away.
            let loses_admin = new_role == TenantRole::Member
                || match new_resident {
                    Some(resident) if Some(resident) != current_resident => {
                        !stays(&mut conn, resident, ctx.today()).await?
                    }
                    _ => false,
                };
            if loses_admin {
                ensure_other_admin(&mut conn, ctx.tenant_id(), user_id, ctx.today()).await?;
            }
        }
        if current_role == TenantRole::TenantAdmin && new_role == TenantRole::Member {
            revoked = revoke_active_created_by(&mut conn, ctx.tenant_id(), user_id).await?;
        }
        if let Some(resident) = new_resident {
            if Some(resident) != current_resident {
                ensure_resident_free(&mut conn, ctx.tenant_id(), resident, user_id).await?;
            }
        }

        sqlx::query(
            "update membership set role = $3::tenant_role, resident_id = $4 \
             where tenant_id = $1 and user_id = $2",
        )
        .bind(ctx.tenant_id())
        .bind(user_id)
        .bind(role_str(new_role))
        .bind(new_resident)
        .execute(&mut *conn)
        .await
        .map_err(|e| {
            if is_unique_violation(&e) {
                ApiError::conflict("resident_already_linked")
            } else {
                db_error(e)
            }
        })?;
        let view = fetch_member(&mut conn, ctx.tenant_id(), user_id)
            .await?
            .ok_or_else(ApiError::not_found)?;
        (view, revoked)
    };
    record_revoked(&ctx, revoked).await?;
    ctx.record_audit(audit_record(
        "tenant.membership.updated",
        user_id.as_uuid(),
        None,
    ))
    .await?;
    Ok(Json(view))
}

/// Removes a member from the flat.
#[utoipa::path(
    delete,
    path = "/api/v1/tenants/{tenant_id}/members/{user_id}", operation_id = "removeMember",
    params(
        ("tenant_id" = String, Path, description = "The flat"),
        ("user_id" = String, Path, description = "The member"),
    ),
    responses(
        (status = 204, description = "Removed"),
        (status = 404, description = "No such member", body = flur_module_api::Problem),
        (status = 409, description = "Last tenant admin", body = flur_module_api::Problem),
    ),
    tag = "tenants"
)]
pub async fn remove(
    ctx: TenantCtx,
    Path((_tenant, raw_user)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let user_id = user_from_path(&raw_user)?;
    let revoked = {
        let mut conn = ctx.tx().await?;
        let role: Option<String> = sqlx::query_scalar(
            "select role::text from membership where tenant_id = $1 and user_id = $2 for update",
        )
        .bind(ctx.tenant_id())
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db_error)?;
        let role = parse_role(&role.ok_or_else(ApiError::not_found)?)?;
        if role == TenantRole::TenantAdmin {
            ensure_other_admin(&mut conn, ctx.tenant_id(), user_id, ctx.today()).await?;
        }
        sqlx::query("delete from membership where tenant_id = $1 and user_id = $2")
            .bind(ctx.tenant_id())
            .bind(user_id)
            .execute(&mut *conn)
            .await
            .map_err(db_error)?;
        revoke_active_created_by(&mut conn, ctx.tenant_id(), user_id).await?
    };
    record_revoked(&ctx, revoked).await?;
    ctx.record_audit(audit_record(
        "tenant.membership.removed",
        user_id.as_uuid(),
        None,
    ))
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Leaves a flat on one's own behalf (`DELETE /api/v1/me/memberships/{tenant_id}`).
///
/// Every member may leave, global admins included: the global role is not a membership.
/// The last tenant admin cannot leave (P8, `last_tenant_admin`).
#[utoipa::path(
    delete,
    path = "/api/v1/me/memberships/{tenant_id}", operation_id = "leaveFlat",
    params(("tenant_id" = String, Path, description = "The flat")),
    responses(
        (status = 204, description = "Left the flat"),
        (status = 404, description = "No membership in this flat", body = flur_module_api::Problem),
        (status = 409, description = "Last tenant admin", body = flur_module_api::Problem),
    ),
    tag = "tenants"
)]
pub async fn leave(
    ctx: UserCtx,
    Path(raw_tenant): Path<String>,
    State(tenancy): State<Tenancy>,
) -> Result<StatusCode, ApiError> {
    let tenant_id: TenantId = raw_tenant.parse().map_err(|_| ApiError::not_found())?;
    let user_id = ctx.user().user_id;
    let actor = AuditActor::from_principal(ctx.principal());

    let today = tenancy.today(tenant_id).await?;

    let tx = tenancy.jobs().tenant_tx(tenant_id).await?;
    {
        let mut conn = tx.conn().await?;
        let role: Option<String> = sqlx::query_scalar(
            "select role::text from membership where tenant_id = $1 and user_id = $2 for update",
        )
        .bind(tenant_id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db_error)?;
        let role = parse_role(&role.ok_or_else(ApiError::not_found)?)?;
        if role == TenantRole::TenantAdmin {
            ensure_other_admin(&mut conn, tenant_id, user_id, today).await?;
        }
        sqlx::query("delete from membership where tenant_id = $1 and user_id = $2")
            .bind(tenant_id)
            .bind(user_id)
            .execute(&mut *conn)
            .await
            .map_err(db_error)?;
        let revoked = revoke_active_created_by(&mut conn, tenant_id, user_id).await?;
        write_event(
            &mut conn,
            Some(tenant_id),
            actor,
            &audit_record("tenant.membership.left", user_id.as_uuid(), None),
        )
        .await?;
        for id in revoked {
            write_event(
                &mut conn,
                Some(tenant_id),
                actor,
                &audit_record("tenant.invitation.revoked", id, None),
            )
            .await?;
        }
    }
    tx.commit().await.map_err(db_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Audits the invitations revoked together with a membership change like a manual revoke (I8).
async fn record_revoked(ctx: &TenantCtx, revoked: Vec<uuid::Uuid>) -> Result<(), ApiError> {
    for id in revoked {
        ctx.record_audit(audit_record("tenant.invitation.revoked", id, None))
            .await?;
    }
    Ok(())
}

/// P7: a tenant admin other than `user_id` who stays must remain: one without a resident, or
/// one who lives here and has no move-out day. Otherwise P9 would soon leave the flat without
/// anyone to administer it. `conn` must be scoped to the tenant (`resident` is RLS-bound).
pub(crate) async fn ensure_other_admin(
    conn: &mut PgConnection,
    tenant_id: flur_module_api::TenantId,
    user_id: UserId,
    today: NaiveDate,
) -> Result<(), ApiError> {
    // Locks all admin rows of the flat, so two admins leaving at once cannot both pass.
    sqlx::query(
        "select user_id from membership \
         where tenant_id = $1 and role = 'tenant_admin' for update",
    )
    .bind(tenant_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_error)?;
    let remains: bool = sqlx::query_scalar(
        "select exists(select 1 from membership m \
         where m.tenant_id = $1 and m.role = 'tenant_admin' and m.user_id <> $2 \
         and (m.resident_id is null or exists(select 1 from residency s \
              where s.resident_id = m.resident_id and s.entry_date <= $3 and s.exit_date is null)))",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(today)
    .fetch_one(conn)
    .await
    .map_err(db_error)?;
    if !remains {
        return Err(ApiError::conflict("last_tenant_admin"));
    }
    Ok(())
}

/// Whether the resident lives here and has no move-out day.
async fn stays(
    conn: &mut PgConnection,
    resident: ResidentId,
    today: NaiveDate,
) -> Result<bool, ApiError> {
    sqlx::query_scalar(
        "select exists(select 1 from residency \
         where resident_id = $1 and entry_date <= $2 and exit_date is null)",
    )
    .bind(resident)
    .bind(today)
    .fetch_one(conn)
    .await
    .map_err(db_error)
}

/// ID6: a resident belongs to at most one membership of the flat.
pub(crate) async fn ensure_resident_free(
    conn: &mut PgConnection,
    tenant_id: flur_module_api::TenantId,
    resident: ResidentId,
    user_id: UserId,
) -> Result<(), ApiError> {
    let taken: bool = sqlx::query_scalar(
        "select exists(select 1 from membership \
         where tenant_id = $1 and resident_id = $2 and user_id <> $3)",
    )
    .bind(tenant_id)
    .bind(resident)
    .bind(user_id)
    .fetch_one(conn)
    .await
    .map_err(db_error)?;
    if taken {
        return Err(ApiError::conflict("resident_already_linked"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::Connection;

    use super::*;

    // R12: moved out or leaving admins do not count as the remaining admin (P7).
    #[tokio::test]
    #[ignore = "needs FLUR_TEST_DATABASE_URL"]
    async fn only_an_admin_who_stays_counts_as_the_remaining_one() {
        let url = std::env::var("FLUR_TEST_DATABASE_URL").expect("FLUR_TEST_DATABASE_URL");
        let mut conn = PgConnection::connect(&url).await.expect("database");
        let mut tx = conn.begin().await.unwrap();
        let day = |d: &str| d.parse::<NaiveDate>().unwrap();
        let today = day("2026-11-26");
        let tenant: flur_module_api::TenantId = sqlx::query_scalar(
            "insert into tenant (slug, name, timezone) values ('p7-flat', 'F', 'Europe/Berlin') \
             returning id",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        sqlx::query("select set_config('app.tenant_id', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await
            .unwrap();

        // (entry, exit of the other admin's resident, counts)
        let cases = [
            ("2026-01-01", None, true),
            ("2026-01-01", Some("2027-01-01"), false),
            ("2026-01-01", Some("2026-09-01"), false),
            ("2027-01-01", None, false),
        ];
        let first = admin(&mut tx, tenant, None).await;
        for (entry, exit, counts) in cases {
            let resident: ResidentId = sqlx::query_scalar(
                "insert into resident (tenant_id, first_name, last_name) \
                 values ($1, 'A', 'B') returning id",
            )
            .bind(tenant)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
            sqlx::query(
                "insert into residency (tenant_id, resident_id, entry_date, exit_date) \
                 values ($1, $2, $3, $4)",
            )
            .bind(tenant)
            .bind(resident)
            .bind(day(entry))
            .bind(exit.map(day))
            .execute(&mut *tx)
            .await
            .unwrap();
            let other = admin(&mut tx, tenant, Some(resident)).await;
            let result = ensure_other_admin(&mut tx, tenant, first, today).await;
            assert_eq!(result.is_ok(), counts, "{entry} {exit:?}");
            // The admin without a resident always counts for the others.
            ensure_other_admin(&mut tx, tenant, other, today)
                .await
                .unwrap();
            sqlx::query("delete from membership where user_id = $1")
                .bind(other)
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        tx.rollback().await.unwrap();
    }

    async fn admin(
        conn: &mut PgConnection,
        tenant: flur_module_api::TenantId,
        resident: Option<ResidentId>,
    ) -> UserId {
        let user: UserId = sqlx::query_scalar(
            "insert into app_user (oidc_sub) values (gen_random_uuid()::text) returning id",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        sqlx::query(
            "insert into membership (tenant_id, user_id, role, resident_id) \
             values ($1, $2, 'tenant_admin', $3)",
        )
        .bind(tenant)
        .bind(user)
        .bind(resident)
        .execute(conn)
        .await
        .unwrap();
        user
    }
}
