// SPDX-License-Identifier: MIT
// explicit tenant filter: `invitation` is a platform table without RLS (multi-tenancy rule M2),
// so every query in this file filters by tenant_id by hand.

//! Invitations: personal links that give one person access to a flat (concept
//! doc `identity-and-onboarding`, rules I1–I10).
//!
//! * A token is 256 random bits, shown once, stored as SHA-256 only (I1).
//! * Every invitation names an e-mail address and a resident; accepting needs
//!   an account with that address and links it to that resident.
//! * Validity (not revoked, not expired, not yet used) is evaluated against
//!   database time: the self routes have no tenant clock, and a single source
//!   of "now" keeps the status shown to admins and the decision at accept time
//!   consistent.
//! * Accepting is idempotent for members (I2) and refuses unusable links with
//!   the single code `invitation_invalid` (I3).
//! * Accepting (I5) and the registration link (I7) are rate-limited.
//! * A link is valid for 7 days (I6). Invitations of a user who leaves, is
//!   removed or loses the admin role are revoked (I8).

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use flur_module_api::{
    ApiError, ApiJson, Page, PageParams, ResidentId, TenantId, TenantRole, UserId, ValidationErrors,
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use super::idp::Idp;
use super::members::ensure_resident_free;
use super::{
    ResidentsProvider, acting_user, audit_record, db_error, into_error, is_unique_violation,
    role_str,
};
use crate::audit::{AuditActor, write_event};
use crate::auth::UserCtx;
use crate::auth::token::{generate_token, hash_token};
use crate::cache::ratelimit::RateLimiter;
use crate::instances::Instances;
use crate::residents::repo;
use crate::residents::routes::Write;
use crate::residents::service::{self, MoveIn};
use crate::tenancy::scope::RouteScope;
use crate::tenancy::{Tenancy, TenantCtx, parse_role};

/// Days an invitation stays valid (rule I6).
const VALID_DAYS: i32 = 7;
/// Invitations of a finished state are pruned after this long.
const PRUNE_AFTER_DAYS: i64 = 30;

/// Rate limit of accepting (I5): scope, hits and window per user.
const ACCEPT_LIMIT_SCOPE: &str = "invitation_accept";
const ACCEPT_LIMIT: u32 = 10;
const ACCEPT_WINDOW: Duration = Duration::from_secs(60);

/// Rate limit of registration links (I7): scope, hits and window per invitation.
const REGISTRATION_LIMIT_SCOPE: &str = "invitation_registration";
const REGISTRATION_LIMIT: u32 = 5;
const REGISTRATION_WINDOW: Duration = Duration::from_secs(600);

/// The address of an invitation, trimmed and lowercased; `None` if implausible.
fn normalize_email(raw: &str) -> Option<String> {
    let email = raw.trim().to_lowercase();
    let (local, domain) = email.split_once('@')?;
    let plausible = !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && email.len() <= 254
        && !email.chars().any(|c| c.is_whitespace() || c.is_control());
    plausible.then_some(email)
}

/// `true` if the account's address is the invited one (rule I10).
fn email_matches(account: Option<&str>, invited: &str) -> bool {
    account.is_some_and(|account| account.trim().to_lowercase() == invited)
}

/// Lifecycle of an invitation, evaluated in database time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InvitationStatus {
    /// Can be accepted.
    Active,
    /// Past its expiry.
    Expired,
    /// Revoked by an admin.
    Revoked,
    /// Already accepted (single use).
    Used,
}

fn parse_status(raw: &str) -> Result<InvitationStatus, ApiError> {
    match raw {
        "active" => Ok(InvitationStatus::Active),
        "expired" => Ok(InvitationStatus::Expired),
        "revoked" => Ok(InvitationStatus::Revoked),
        "used" => Ok(InvitationStatus::Used),
        other => Err(ApiError::internal(&format!(
            "unknown invitation status `{other}`"
        ))),
    }
}

// The `status` column of every invitation query is computed in SQL (`now()` of
// the same transaction), so "active" means the same to list, preview and accept.

/// An invitation as admins see it (never the token).
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct InvitationView {
    /// The invitation.
    #[schema(value_type = String, format = Uuid)]
    pub id: Uuid,
    /// Role granted on acceptance.
    pub role: TenantRole,
    /// The invited address.
    pub email: String,
    /// Resident linked on acceptance; none for an access without a resident.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub resident_id: Option<ResidentId>,
    /// Creation instant.
    pub created_at: DateTime<Utc>,
    /// Expiry instant.
    pub expires_at: DateTime<Utc>,
    /// Current state.
    pub status: InvitationStatus,
}

#[derive(FromRow)]
struct InvitationRow {
    id: Uuid,
    role: String,
    email: String,
    resident_id: Option<ResidentId>,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    status: String,
}

impl InvitationRow {
    fn into_view(self) -> Result<InvitationView, ApiError> {
        Ok(InvitationView {
            id: self.id,
            role: parse_role(&self.role)?,
            email: self.email,
            resident_id: self.resident_id,
            created_at: self.created_at,
            expires_at: self.expires_at,
            status: parse_status(&self.status)?,
        })
    }
}

/// A freshly created invitation: the token is returned exactly once.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct CreatedInvitation {
    /// The invitation.
    pub invitation: InvitationView,
    /// The secret token (base64url). Only its hash is stored.
    pub token: String,
    /// Path of the link in the frontend, `/invite/<token>`.
    pub invite_path: String,
}

/// A new token and its stored hash (rule I1).
pub(crate) fn new_token() -> (String, Vec<u8>) {
    let token = generate_token();
    let hash = hash_token(&token);
    (token, hash)
}

/// Frontend path of an invitation link.
pub(crate) fn invite_path(token: &str) -> String {
    format!("/invite/{token}")
}

/// What a new invitation grants.
#[derive(Clone, Debug)]
pub(crate) struct NewInvitation {
    pub tenant_id: TenantId,
    pub role: TenantRole,
    pub email: String,
    pub resident: Option<ResidentId>,
    pub created_by: UserId,
}

/// Inserts an invitation (platform table, explicit tenant) and returns its view.
pub(crate) async fn insert(
    conn: &mut PgConnection,
    new: NewInvitation,
    token_hash: &[u8],
) -> Result<InvitationView, ApiError> {
    let row: InvitationRow = sqlx::query_as(
        "insert into invitation \
           (tenant_id, token_hash, role, email, resident_id, created_by, expires_at) \
         values ($1, $2, $3::tenant_role, $4, $5, $6, now() + make_interval(days => $7)) \
         returning id, role::text as role, email, resident_id, created_at, expires_at, case \
             when revoked_at is not null then 'revoked' \
             when expires_at <= now() then 'expired' \
             when used_at is not null then 'used' \
             else 'active' end as status",
    )
    .bind(new.tenant_id)
    .bind(token_hash)
    .bind(role_str(new.role))
    .bind(new.email)
    .bind(new.resident)
    .bind(new.created_by)
    .bind(VALID_DAYS)
    .fetch_one(conn)
    .await
    .map_err(db_error)?;
    row.into_view()
}

/// Lists the invitations of the flat, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/tenants/{tenant_id}/invitations", operation_id = "listInvitations",
    params(("tenant_id" = String, Path, description = "The flat"), PageParams),
    responses(
        (status = 200, description = "A page of invitations", body = Page<InvitationView>),
        (status = 403, description = "Not a tenant admin", body = flur_module_api::Problem),
    ),
    tag = "tenants"
)]
pub async fn list(
    ctx: TenantCtx,
    page: PageParams,
) -> Result<Json<Page<InvitationView>>, ApiError> {
    let mut conn = ctx.tx().await?;
    let total: i64 = sqlx::query_scalar("select count(*) from invitation where tenant_id = $1")
        .bind(ctx.tenant_id())
        .fetch_one(&mut *conn)
        .await
        .map_err(db_error)?;
    let rows: Vec<InvitationRow> = sqlx::query_as(
        "select id, role::text as role, email, resident_id, created_at, expires_at, \
           case \
             when revoked_at is not null then 'revoked' \
             when expires_at <= now() then 'expired' \
             when used_at is not null then 'used' \
             else 'active' end as status \
         from invitation where tenant_id = $1 \
         order by created_at desc, id desc limit $2 offset $3",
    )
    .bind(ctx.tenant_id())
    .bind(page.limit())
    .bind(page.offset())
    .fetch_all(&mut *conn)
    .await
    .map_err(db_error)?;
    let items = rows
        .into_iter()
        .map(InvitationRow::into_view)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Page::new(
        items,
        page,
        u64::try_from(total).unwrap_or(0),
    )))
}

/// Body of `POST /tenants/{tenant_id}/invitations`: exactly one of `resident_id`,
/// `new_resident` and `without_resident`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct InvitationCreate {
    /// Role granted on acceptance (`tenant_admin` may be invited by tenant admins and global admins, rule I4).
    pub role: TenantRole,
    /// The invited person's address; only an account with it can accept.
    pub email: String,
    /// The resident to link on acceptance.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub resident_id: Option<ResidentId>,
    /// A person who is not a resident yet; moves in today.
    pub new_resident: Option<NewResidentName>,
    /// An access without a resident (only for the role `tenant_admin`, e.g. a landlord).
    #[serde(default)]
    pub without_resident: bool,
}

/// Name of a resident created together with the invitation.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NewResidentName {
    /// First name, not blank.
    pub first_name: String,
    /// Last name, not blank.
    pub last_name: String,
}

/// Whom an invitation is for.
enum Target {
    Existing(ResidentId),
    New(NewResidentName),
    None,
}

/// Creates a personal invitation; the link is returned once.
#[utoipa::path(
    post,
    path = "/api/v1/tenants/{tenant_id}/invitations", operation_id = "createInvitation",
    params(("tenant_id" = String, Path, description = "The flat")),
    request_body = InvitationCreate,
    responses(
        (status = 201, description = "Created; the token is shown once", body = CreatedInvitation),
        (status = 409, description = "Resident already has access, or a module rejected the move-in", body = flur_module_api::Problem),
        (status = 422, description = "Invalid field or unknown resident", body = flur_module_api::Problem),
    ),
    tag = "tenants"
)]
pub async fn create(
    ctx: TenantCtx,
    State(residents): State<Arc<dyn ResidentsProvider>>,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    ApiJson(body): ApiJson<InvitationCreate>,
) -> Result<(StatusCode, Json<CreatedInvitation>), ApiError> {
    let mut errors = ValidationErrors::new();
    let email = normalize_email(&body.email);
    if email.is_none() {
        errors.push("email", "invalid");
    }
    let target = match (body.resident_id, body.new_resident, body.without_resident) {
        (Some(resident), None, false) => Some(Target::Existing(resident)),
        (None, Some(name), false) => Some(Target::New(name)),
        (None, None, true) if body.role == TenantRole::TenantAdmin => Some(Target::None),
        (None, None, true) => {
            errors.push("without_resident", "admin_only");
            None
        }
        _ => {
            errors.push("resident_id", "required");
            None
        }
    };
    into_error(errors)?;
    let (Some(email), Some(target)) = (email, target) else {
        return Err(ApiError::internal(
            &"invitation input passed validation without values",
        ));
    };

    // A new person moves in on the request transaction, committed with the invitation below.
    let mut moved_in = None;
    let resident = match target {
        Target::Existing(resident) => {
            let reader = residents.reader(&ctx).await?;
            if reader.get(resident).await?.is_none() {
                let mut errors = ValidationErrors::new();
                errors.push("resident_id", "unknown");
                into_error(errors)?;
            }
            Some(resident)
        }
        Target::None => None,
        Target::New(name) => {
            let write = Write::begin(instances.clone(), &ctx, &scope).await?;
            let change = service::move_in(
                write.tenant(),
                &*instances.hooks_dispatcher(),
                MoveIn {
                    first_name: name.first_name,
                    last_name: name.last_name,
                    nickname: None,
                    birth_date: None,
                    entry_date: write.tenant().today(),
                },
            )
            .await?;
            let resident = change.resident_id;
            moved_in = Some((write, change));
            Some(resident)
        }
    };

    let (token, hash) = new_token();
    let created_by = acting_user(&ctx)?;
    let view = {
        let mut conn = ctx.tx().await?;
        // A nil user matches no membership: any existing link of the resident is a conflict.
        if let Some(resident) = resident {
            ensure_resident_free(&mut conn, ctx.tenant_id(), resident, UserId::new()).await?;
        }
        insert(
            &mut conn,
            NewInvitation {
                tenant_id: ctx.tenant_id(),
                role: body.role,
                email,
                resident,
                created_by,
            },
            &hash,
        )
        .await?
    };
    ctx.record_audit(audit_record("tenant.invitation.created", view.id, resident))
        .await?;
    if let Some((write, change)) = moved_in {
        write.commit_resident(Some(&change)).await?;
    }
    let invite_path = invite_path(&token);
    Ok((
        StatusCode::CREATED,
        Json(CreatedInvitation {
            invitation: view,
            token,
            invite_path,
        }),
    ))
}

/// Revokes an invitation (idempotent).
#[utoipa::path(
    delete,
    path = "/api/v1/tenants/{tenant_id}/invitations/{id}", operation_id = "revokeInvitation",
    params(
        ("tenant_id" = String, Path, description = "The flat"),
        ("id" = String, Path, description = "The invitation"),
    ),
    responses(
        (status = 204, description = "Revoked"),
        (status = 404, description = "No such invitation", body = flur_module_api::Problem),
    ),
    tag = "tenants"
)]
pub async fn revoke(
    ctx: TenantCtx,
    Path((_tenant, raw_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let id: Uuid = raw_id.parse().map_err(|_| ApiError::not_found())?;
    {
        let mut conn = ctx.tx().await?;
        let result = sqlx::query(
            "update invitation set revoked_at = coalesce(revoked_at, now()) \
             where id = $1 and tenant_id = $2",
        )
        .bind(id)
        .bind(ctx.tenant_id())
        .execute(&mut *conn)
        .await
        .map_err(db_error)?;
        if result.rows_affected() == 0 {
            return Err(ApiError::not_found());
        }
    }
    ctx.record_audit(audit_record("tenant.invitation.revoked", id, None))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Revokes every still-active invitation of the flat that `user_id` created (rule I8): called in the
/// transaction in which the user leaves, is removed or loses the admin role. Invitations of
/// other creators and of other flats stay untouched; so do used, expired and revoked ones.
/// Returns the ids, so the caller audits each like a manual revoke.
pub(crate) async fn revoke_active_created_by(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    user_id: UserId,
) -> Result<Vec<Uuid>, ApiError> {
    sqlx::query_scalar(
        "update invitation set revoked_at = now() \
         where tenant_id = $1 and created_by = $2 \
           and revoked_at is null and used_at is null and expires_at > now() \
         returning id",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_all(conn)
    .await
    .map_err(db_error)
}

/// Lookup of an invitation by token, across tenants (the self routes know only the token).
#[derive(FromRow)]
struct TokenLookup {
    id: Uuid,
    tenant_id: TenantId,
    slug: String,
    email: String,
    resident_id: Option<ResidentId>,
    status: String,
}

async fn find_by_token(pool: &PgPool, token: &str) -> Result<Option<TokenLookup>, ApiError> {
    sqlx::query_as(
        "select i.id, i.tenant_id, t.slug, i.email, i.resident_id, \
           case \
             when i.revoked_at is not null then 'revoked' \
             when i.expires_at <= now() then 'expired' \
             when i.used_at is not null then 'used' \
             else 'active' end as status \
         from invitation i join tenant t on t.id = i.tenant_id \
         where i.token_hash = $1 and t.archived_at is null",
    )
    .bind(hash_token(token))
    .fetch_optional(pool)
    .await
    .map_err(db_error)
}

/// The single error for every unusable link (rule I3): no detail says which.
fn invalid() -> ApiError {
    ApiError::new(axum::http::StatusCode::BAD_REQUEST, "invitation_invalid")
}

/// Where the invited person creates their account.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Registration {
    /// Single-use enrollment link of the identity provider.
    pub url: String,
}

/// Public: an enrollment link of the IdP for the holder of a usable invitation.
#[utoipa::path(
    post,
    path = "/api/v1/invitations/{token}/registration", operation_id = "registerInvitation",
    params(("token" = String, Path, description = "The invitation token")),
    responses(
        (status = 200, description = "The enrollment link", body = Registration),
        (status = 400, description = "Unusable invitation (code invitation_invalid)", body = flur_module_api::Problem),
        (status = 429, description = "More than 5 links in 10 minutes (code rate_limited)", body = flur_module_api::Problem),
        (status = 503, description = "The IdP cannot register (code registration_unavailable)", body = flur_module_api::Problem),
    ),
    security(()),
    tag = "invitations"
)]
pub async fn registration(
    Path(token): Path<String>,
    State(pool): State<PgPool>,
    State(tenancy): State<Tenancy>,
    State(limiter): State<RateLimiter>,
    State(idp): State<Idp>,
) -> Result<Json<Registration>, ApiError> {
    let lookup = find_by_token(&pool, &token).await?.ok_or_else(invalid)?;
    if parse_status(&lookup.status)? != InvitationStatus::Active {
        return Err(invalid());
    }
    if !limiter
        .hit(
            REGISTRATION_LIMIT_SCOPE,
            &lookup.id.to_string(),
            REGISTRATION_LIMIT,
            REGISTRATION_WINDOW,
        )
        .await
        .is_allowed()
    {
        return Err(ApiError::rate_limited());
    }
    let tx = tenancy.jobs().tenant_tx(lookup.tenant_id).await?;
    let name = match lookup.resident_id {
        Some(resident) => {
            let mut conn = tx.conn().await?;
            repo::get_resident(&mut conn, resident)
                .await?
                .map(|r| format!("{} {}", r.first_name, r.last_name))
                .ok_or_else(invalid)?
        }
        None => lookup.email.clone(),
    };
    tx.commit().await.map_err(db_error)?;
    let url = idp
        .registration_url(&lookup.email, &name, Utc::now())
        .await?;
    Ok(Json(Registration { url }))
}

/// Result of accepting an invitation: where the caller now belongs.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AcceptResult {
    /// The flat.
    #[schema(value_type = String, format = Uuid)]
    pub tenant_id: TenantId,
    /// URL slug of the flat, for the redirect.
    pub slug: String,
    /// The caller's role there.
    pub role: TenantRole,
    /// The resident linked there, if any.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub resident_id: Option<ResidentId>,
}

/// Accepts an invitation. Idempotent for members: an existing membership is
/// returned unchanged and consumes no use (I2).
#[utoipa::path(
    post,
    path = "/api/v1/invitations/{token}/accept", operation_id = "acceptInvitation",
    params(("token" = String, Path, description = "The invitation token")),
    responses(
        (status = 200, description = "Membership (existing or new)", body = AcceptResult),
        (status = 400, description = "Unusable invitation (code invitation_invalid)", body = flur_module_api::Problem),
        (status = 401, description = "Not logged in", body = flur_module_api::Problem),
        (status = 403, description = "The account has another address (code invitation_email_mismatch) or an unverified one (code invitation_email_unverified)", body = flur_module_api::Problem),
        (status = 409, description = "Resident already linked to someone else", body = flur_module_api::Problem),
        (status = 429, description = "More than 10 accepts per minute (code rate_limited)", body = flur_module_api::Problem),
    ),
    tag = "invitations"
)]
pub async fn accept(
    ctx: UserCtx,
    Path(token): Path<String>,
    State(pool): State<PgPool>,
    State(tenancy): State<Tenancy>,
    State(limiter): State<RateLimiter>,
) -> Result<Json<AcceptResult>, ApiError> {
    let user_id = ctx.user().user_id;
    if !limiter
        .hit(
            ACCEPT_LIMIT_SCOPE,
            &user_id.to_string(),
            ACCEPT_LIMIT,
            ACCEPT_WINDOW,
        )
        .await
        .is_allowed()
    {
        return Err(ApiError::rate_limited());
    }
    let lookup = find_by_token(&pool, &token).await?.ok_or_else(invalid)?;
    let tenant_id = lookup.tenant_id;
    let actor = AuditActor::from_principal(ctx.principal());

    let tx = tenancy.jobs().tenant_tx(tenant_id).await?;
    let result = {
        let mut conn = tx.conn().await?;
        let existing: Option<(String, Option<ResidentId>)> = sqlx::query_as(
            "select role::text, resident_id from membership where tenant_id = $1 and user_id = $2",
        )
        .bind(tenant_id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db_error)?;
        if let Some((role, resident_id)) = existing {
            AcceptResult {
                tenant_id,
                slug: lookup.slug.clone(),
                role: parse_role(&role)?,
                resident_id,
            }
        } else {
            let invitation: InvitationRow = sqlx::query_as(
                "select id, role::text as role, email, resident_id, created_at, expires_at, case \
                     when revoked_at is not null then 'revoked' \
                     when expires_at <= now() then 'expired' \
                     when used_at is not null then 'used' \
                     else 'active' end as status \
                 from invitation where id = $1 for update",
            )
            .bind(lookup.id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db_error)?;
            if parse_status(&invitation.status)? != InvitationStatus::Active {
                return Err(invalid());
            }
            if !email_matches(ctx.user().email.as_deref(), &lookup.email) {
                return Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    "invitation_email_mismatch",
                ));
            }
            if ctx.user().email_unverified {
                return Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    "invitation_email_unverified",
                ));
            }
            let role = parse_role(&invitation.role)?;
            let resident = invitation.resident_id;
            if let Some(resident) = resident {
                ensure_resident_free(&mut conn, tenant_id, resident, user_id).await?;
            }
            sqlx::query(
                "insert into membership (tenant_id, user_id, role, resident_id) \
                 values ($1, $2, $3::tenant_role, $4) \
                 on conflict (tenant_id, user_id) do nothing",
            )
            .bind(tenant_id)
            .bind(user_id)
            .bind(role_str(role))
            .bind(resident)
            .execute(&mut *conn)
            .await
            .map_err(|e| {
                if is_unique_violation(&e) {
                    ApiError::conflict("resident_already_linked")
                } else {
                    db_error(e)
                }
            })?;
            sqlx::query("update invitation set used_at = now() where id = $1")
                .bind(lookup.id)
                .execute(&mut *conn)
                .await
                .map_err(db_error)?;
            write_event(
                &mut conn,
                Some(tenant_id),
                actor,
                &audit_record("tenant.membership.joined", user_id.as_uuid(), resident),
            )
            .await?;
            AcceptResult {
                tenant_id,
                slug: lookup.slug.clone(),
                role,
                resident_id: resident,
            }
        }
    };
    tx.commit().await.map_err(db_error)?;
    Ok(Json(result))
}

/// Removes invitations that expired or were revoked long ago (job `invitations.prune`).
///
/// Invitations are a platform table, so one statement covers all flats. The
/// job `invitations.prune` (`jobs::builtin`) runs this function.
///
/// # Errors
/// Database errors (as internal errors).
pub async fn prune(pool: &PgPool) -> Result<u64, ApiError> {
    let result = sqlx::query(
        "delete from invitation \
         where expires_at < now() - make_interval(days => $1) \
            or revoked_at < now() - make_interval(days => $1)",
    )
    .bind(i32::try_from(PRUNE_AFTER_DAYS).unwrap_or(30))
    .execute(pool)
    .await
    .map_err(db_error)?;
    Ok(result.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;
    use sqlx::{Connection, Transaction};

    #[rstest]
    #[case(" Anna@Example.org ", Some("anna@example.org"))]
    #[case("a@b", Some("a@b"))]
    #[case("anna", None)]
    #[case("@example.org", None)]
    #[case("anna@", None)]
    #[case("a@b@c", None)]
    #[case("an na@example.org", None)]
    fn addresses_are_normalized(#[case] raw: &str, #[case] expected: Option<&str>) {
        assert_eq!(normalize_email(raw).as_deref(), expected);
    }

    // I10: only the invited address may accept.
    #[rstest]
    #[case(Some("anna@example.org"), true)]
    #[case(Some("Anna@Example.org"), true)]
    #[case(Some("ben@example.org"), false)]
    #[case(None, false)]
    fn only_the_invited_address_matches(#[case] account: Option<&str>, #[case] ok: bool) {
        assert_eq!(email_matches(account, "anna@example.org"), ok);
    }

    async fn tenant(tx: &mut Transaction<'_, sqlx::Postgres>, slug: &str) -> TenantId {
        sqlx::query_scalar(
            "insert into tenant (slug, name, timezone) values ($1, 'Flat', 'Europe/Berlin') \
             returning id",
        )
        .bind(slug)
        .fetch_one(&mut **tx)
        .await
        .unwrap()
    }

    async fn user(tx: &mut Transaction<'_, sqlx::Postgres>) -> UserId {
        sqlx::query_scalar(
            "insert into app_user (oidc_sub) values (gen_random_uuid()::text) returning id",
        )
        .fetch_one(&mut **tx)
        .await
        .unwrap()
    }

    async fn invite(
        tx: &mut Transaction<'_, sqlx::Postgres>,
        tenant_id: TenantId,
        created_by: UserId,
    ) -> Uuid {
        let (_, hash) = new_token();
        sqlx::query("select set_config('app.tenant_id', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut **tx)
            .await
            .unwrap();
        let resident: ResidentId = sqlx::query_scalar(
            "insert into resident (tenant_id, first_name, last_name) \
             values ($1, 'A', 'B') returning id",
        )
        .bind(tenant_id)
        .fetch_one(&mut **tx)
        .await
        .unwrap();
        sqlx::query(
            "insert into residency (tenant_id, resident_id, entry_date) \
             values ($1, $2, current_date)",
        )
        .bind(tenant_id)
        .bind(resident)
        .execute(&mut **tx)
        .await
        .unwrap();
        insert(
            tx,
            NewInvitation {
                tenant_id,
                role: TenantRole::Member,
                email: "a@example.org".to_owned(),
                resident: Some(resident),
                created_by,
            },
            &hash,
        )
        .await
        .unwrap()
        .id
    }

    async fn status(tx: &mut Transaction<'_, sqlx::Postgres>, id: Uuid) -> String {
        sqlx::query_scalar(
            "select case when revoked_at is not null then 'revoked' \
               when expires_at <= now() then 'expired' \
               when used_at is not null then 'used' else 'active' end \
             from invitation where id = $1",
        )
        .bind(id)
        .fetch_one(&mut **tx)
        .await
        .unwrap()
    }

    // An access without a resident is stored and listed with `resident_id: None`.
    #[tokio::test]
    #[ignore = "needs FLUR_TEST_DATABASE_URL"]
    async fn an_invitation_may_have_no_resident() {
        let url = std::env::var("FLUR_TEST_DATABASE_URL").expect("FLUR_TEST_DATABASE_URL");
        let mut conn = PgConnection::connect(&url).await.expect("database");
        let mut tx = conn.begin().await.unwrap();
        let flat = tenant(&mut tx, "inv-no-resident").await;
        let admin = user(&mut tx).await;
        let (_, hash) = new_token();
        let view = insert(
            &mut tx,
            NewInvitation {
                tenant_id: flat,
                role: TenantRole::TenantAdmin,
                email: "landlord@example.org".to_owned(),
                resident: None,
                created_by: admin,
            },
            &hash,
        )
        .await
        .unwrap();
        assert_eq!(view.resident_id, None);
        assert_eq!(status(&mut tx, view.id).await, "active");
    }

    // I8: leaving, removal and demotion all call this function in their own transaction.
    #[tokio::test]
    #[ignore = "needs FLUR_TEST_DATABASE_URL"]
    async fn revokes_only_the_active_invitations_the_user_created_in_that_flat() {
        let url = std::env::var("FLUR_TEST_DATABASE_URL").expect("FLUR_TEST_DATABASE_URL");
        let mut conn = PgConnection::connect(&url).await.expect("database");
        let mut tx = conn.begin().await.unwrap();

        let flat = tenant(&mut tx, "inv-flat-a").await;
        let other_flat = tenant(&mut tx, "inv-flat-b").await;
        let leaver = user(&mut tx).await;
        let colleague = user(&mut tx).await;
        let global_admin = user(&mut tx).await; // creates invitations without a membership

        let active_one = invite(&mut tx, flat, leaver).await;
        let active_two = invite(&mut tx, flat, leaver).await;
        let used = invite(&mut tx, flat, leaver).await;
        sqlx::query("update invitation set used_at = now() where id = $1")
            .bind(used)
            .execute(&mut *tx)
            .await
            .unwrap();
        let expired = invite(&mut tx, flat, leaver).await;
        sqlx::query("update invitation set expires_at = now() - interval '1 day' where id = $1")
            .bind(expired)
            .execute(&mut *tx)
            .await
            .unwrap();
        let colleagues = invite(&mut tx, flat, colleague).await;
        let by_global_admin = invite(&mut tx, flat, global_admin).await;
        // Isolation: the same user's invitation of another flat is not touched.
        let elsewhere = invite(&mut tx, other_flat, leaver).await;

        let mut revoked = revoke_active_created_by(&mut tx, flat, leaver)
            .await
            .unwrap();
        revoked.sort();
        let mut expected = vec![active_one, active_two];
        expected.sort();
        assert_eq!(revoked, expected);

        for id in [active_one, active_two] {
            assert_eq!(status(&mut tx, id).await, "revoked");
        }
        assert_eq!(status(&mut tx, used).await, "used");
        assert_eq!(status(&mut tx, expired).await, "expired");
        for id in [colleagues, by_global_admin, elsewhere] {
            assert_eq!(status(&mut tx, id).await, "active");
        }
        // A second run finds nothing left to revoke.
        assert!(
            revoke_active_created_by(&mut tx, flat, leaver)
                .await
                .unwrap()
                .is_empty()
        );
        tx.rollback().await.unwrap();
    }
}
