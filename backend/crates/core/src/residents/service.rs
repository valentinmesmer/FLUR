// SPDX-License-Identifier: MIT

//! Residency flows (concept doc `residents`, rules E1, E4, E5, E9).
//!
//! Each flow runs on the request's transaction and writes its audit event in
//! the same transaction. The `on_*` hooks run **after commit** (module-api
//! `hooks`), so the flows return the change and the caller dispatches it once
//! the transaction committed. Only `residency_guard` runs inside the flow.

use chrono::NaiveDate;
use flur_module_api::{
    ApiError, AuditRecord, ModuleHooksDispatcher, MoveInRequest, ResidentChange,
    ResidentChangeKind, ResidentId, TenantContext, UserId, ValidationErrors,
};
use sqlx::PgConnection;

use crate::audit::{AuditActor, write_event};
use crate::tenants::members::ensure_other_admin;

use super::domain::{DomainError, Stay, resolve_exit, validate_name, validate_new_stay};
use super::repo;

/// Input of a move-in (E1, E4).
#[derive(Clone, Debug)]
pub struct MoveIn {
    /// First name (E1: not blank).
    pub first_name: String,
    /// Last name (E1: not blank).
    pub last_name: String,
    /// Optional nickname.
    pub nickname: Option<String>,
    /// Optional birthday.
    pub birth_date: Option<NaiveDate>,
    /// First day in the flat.
    pub entry_date: NaiveDate,
}

/// Maps a domain rule violation to its HTTP error (422, stable codes).
#[must_use]
pub fn domain_error(error: DomainError) -> ApiError {
    match error {
        DomainError::EmptyName(field) => {
            ApiError::validation_failed(&ValidationErrors::single(field, "blank"))
        }
        DomainError::ExitBeforeEntry => {
            ApiError::validation_failed(&ValidationErrors::single("exit_date", "before_entry"))
        }
        DomainError::AlreadyLiving => {
            ApiError::validation_failed(&ValidationErrors::single("entry_date", "already_living"))
        }
        DomainError::OverlapsStay => {
            ApiError::validation_failed(&ValidationErrors::single("entry_date", "overlaps_stay"))
        }
    }
}

async fn audit_event(
    ctx: &TenantContext,
    conn: &mut PgConnection,
    action: &str,
    resident_id: ResidentId,
) -> Result<(), ApiError> {
    write_event(
        conn,
        Some(ctx.tenant_id()),
        AuditActor::from_principal(ctx.principal()),
        &AuditRecord {
            action: action.to_owned(),
            instance_id: None,
            entity_id: Some(resident_id.as_uuid()),
            subject: Some(resident_id),
        },
    )
    .await
}

/// Move-in (E1, E4, E9 by the caller after commit): checks, `residency_guard`
/// of every enabled module instance, insert, audit.
///
/// The guard runs inside the transaction; the first rejection is returned with
/// the module's own code.
///
/// # Errors
/// 422 for E1, the guard's error.
pub async fn move_in(
    ctx: &TenantContext,
    hooks: &dyn ModuleHooksDispatcher,
    input: MoveIn,
) -> Result<ResidentChange, ApiError> {
    validate_name("first_name", &input.first_name)
        .and(validate_name("last_name", &input.last_name))
        .map_err(domain_error)?;
    let stay = Stay {
        entry: input.entry_date,
        exit: None,
    };
    let resident_id = ResidentId::new();

    hooks
        .residency_guard(
            ctx,
            &MoveInRequest {
                resident_id,
                entry_date: input.entry_date,
            },
        )
        .await?;

    let mut conn = ctx.tx().await?;
    let nickname = input
        .nickname
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    let new = repo::NewResident {
        id: resident_id,
        first_name: input.first_name.trim(),
        last_name: input.last_name.trim(),
        nickname,
        birth_date: input.birth_date,
        stay: &stay,
    };
    repo::insert_resident(&mut conn, ctx.tenant_id(), new)
        .await
        .map_err(|e| ApiError::internal(&e))?;
    audit_event(ctx, &mut conn, "residents.resident.moved_in", resident_id).await?;
    Ok(ResidentChange {
        kind: ResidentChangeKind::MovedIn,
        resident_id,
        effective_date: input.entry_date,
    })
}

/// Move-in of a known resident again (E10, E4, E9 by the caller after commit): a new stay that
/// starts after every earlier one ended; the same guards as a first move-in.
///
/// # Errors
/// 404 for an unknown resident, 422 for E10, the guard's error.
pub async fn move_in_again(
    ctx: &TenantContext,
    hooks: &dyn ModuleHooksDispatcher,
    resident_id: ResidentId,
    entry_date: NaiveDate,
) -> Result<ResidentChange, ApiError> {
    {
        let mut conn = ctx.tx().await?;
        if !repo::lock_resident(&mut conn, resident_id).await? {
            return Err(ApiError::not_found());
        }
        let stays: Vec<Stay> = repo::list_stays(&mut conn, Some(resident_id))
            .await?
            .iter()
            .map(repo::StayRow::stay)
            .collect();
        validate_new_stay(&stays, entry_date).map_err(domain_error)?;
    }
    hooks
        .residency_guard(
            ctx,
            &MoveInRequest {
                resident_id,
                entry_date,
            },
        )
        .await?;
    let mut conn = ctx.tx().await?;
    repo::insert_stay(
        &mut conn,
        ctx.tenant_id(),
        resident_id,
        &Stay {
            entry: entry_date,
            exit: None,
        },
    )
    .await
    .map_err(|e| ApiError::internal(&e))?;
    audit_event(ctx, &mut conn, "residents.resident.moved_in", resident_id).await?;
    Ok(ResidentChange {
        kind: ResidentChangeKind::MovedIn,
        resident_id,
        effective_date: entry_date,
    })
}

/// Move-out (E5, E9 by the caller after commit). Always allowed; the exit day
/// defaults to today and must not lie before the entry day of the latest stay.
///
/// # Errors
/// 404 for an unknown resident, 422 for an exit before the entry (B5).
pub async fn move_out(
    ctx: &TenantContext,
    resident_id: ResidentId,
    requested_exit: Option<NaiveDate>,
) -> Result<ResidentChange, ApiError> {
    let mut conn = ctx.tx().await?;
    if !repo::lock_resident(&mut conn, resident_id).await? {
        return Err(ApiError::not_found());
    }
    let stays = repo::list_stays(&mut conn, Some(resident_id)).await?;
    let latest = stays.last().ok_or_else(ApiError::not_found)?;
    let exit =
        resolve_exit(ctx.today(), latest.entry_date, requested_exit).map_err(domain_error)?;
    // P7: a move-out ends the linked account's access (P9), also for an admin.
    let admin: Option<UserId> = sqlx::query_scalar(
        "select user_id from membership \
         where tenant_id = $1 and resident_id = $2 and role = 'tenant_admin'",
    )
    .bind(ctx.tenant_id())
    .bind(resident_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|e| ApiError::internal(&e))?;
    if let Some(admin) = admin {
        ensure_other_admin(&mut conn, ctx.tenant_id(), admin, ctx.today()).await?;
    }
    repo::set_exit(&mut conn, resident_id, exit)
        .await
        .map_err(|e| ApiError::internal(&e))?;
    audit_event(ctx, &mut conn, "residents.resident.moved_out", resident_id).await?;
    Ok(ResidentChange {
        kind: ResidentChangeKind::MovedOut,
        resident_id,
        effective_date: exit,
    })
}
