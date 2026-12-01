// SPDX-License-Identifier: MIT

//! Audit trail (concept doc `audit-log`).
//!
//! Every write that passed `authorize()` records one `audit_event` in the
//! **same transaction** as the write: actor, actor role, subject (resident),
//! action key, instance and entity. No values, secrets or free text (rule A3).
//!
//! * [`CtxAuditRecorder`] implements the module contract
//!   ([`flur_module_api::AuditRecorder`]) on top of a [`TenantCtx`]; actor, role
//!   and tenant come from the request (rule A1).
//! * [`write_event`] is the low-level insert, also used for platform events
//!   (`tenant_id` null, written without tenant context on the admin path).

use async_trait::async_trait;
use flur_module_api::{
    ApiError, AuditRecord, AuditRecorder, KioskId, Principal, TenantId, TenantRole, UserId,
    is_valid_audit_action,
};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::tenancy::TenantCtx;

/// The role an actor had when the event was recorded (`audit_event.actor_role`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorRole {
    /// Platform operator (also for support access to a tenant).
    GlobalAdmin,
    /// Tenant administrator.
    TenantAdmin,
    /// Regular member.
    Member,
}

impl ActorRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::GlobalAdmin => "global_admin",
            Self::TenantAdmin => "tenant_admin",
            Self::Member => "member",
        }
    }
}

/// Who performed an audited action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditActor {
    /// A human.
    User {
        /// The user.
        id: UserId,
        /// Their role for this request.
        role: ActorRole,
    },
    /// A kiosk device (`actor_type = kiosk`).
    Kiosk(KioskId),
    /// The system itself (jobs).
    System,
}

impl AuditActor {
    /// The actor of a request principal. A global admin is recorded as
    /// `global_admin` even when they also hold a membership.
    #[must_use]
    pub fn from_principal(principal: &Principal) -> Self {
        match principal {
            Principal::User {
                user_id,
                global_admin,
                role,
                ..
            } => Self::User {
                id: *user_id,
                role: if *global_admin {
                    ActorRole::GlobalAdmin
                } else if *role == Some(TenantRole::TenantAdmin) {
                    ActorRole::TenantAdmin
                } else {
                    ActorRole::Member
                },
            },
            Principal::Kiosk { kiosk_id, .. } => Self::Kiosk(*kiosk_id),
        }
    }

    fn parts(self) -> (&'static str, Option<Uuid>, &'static str) {
        match self {
            Self::User { id, role } => ("user", Some(id.as_uuid()), role.as_str()),
            Self::Kiosk(id) => ("kiosk", Some(id.as_uuid()), "kiosk"),
            Self::System => ("system", None, "system"),
        }
    }

    /// The actor id (user or device), for the `app.actor_id` setting.
    #[must_use]
    pub fn id(self) -> Option<Uuid> {
        self.parts().1
    }
}

/// Inserts one audit event on `conn`.
///
/// Inside a tenant transaction `tenant_id` must be the tenant of
/// `app.tenant_id` (RLS enforces it). A platform event passes `None` and runs
/// on a connection *without* tenant context.
///
/// # Errors
/// Internal error for a malformed action key or a database failure.
pub async fn write_event(
    conn: &mut PgConnection,
    tenant_id: Option<TenantId>,
    actor: AuditActor,
    record: &AuditRecord,
) -> Result<(), ApiError> {
    if !is_valid_audit_action(&record.action) {
        return Err(ApiError::internal(&format!(
            "audit action `{}` must be <area>.<entity>.<verb>",
            record.action
        )));
    }
    let (actor_type, actor_id, actor_role) = actor.parts();
    sqlx::query(
        "insert into audit_event \
           (tenant_id, actor_type, actor_id, actor_role, subject_id, action, instance_id, entity_id) \
         values ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(tenant_id)
    .bind(actor_type)
    .bind(actor_id)
    .bind(actor_role)
    .bind(record.subject)
    .bind(&record.action)
    .bind(record.instance_id)
    .bind(record.entity_id)
    .execute(conn)
    .await
    .map_err(|e| ApiError::internal(&e))?;
    Ok(())
}

/// [`AuditRecorder`] bound to a tenant request: writes into the request's
/// transaction, so the event commits or rolls back together with the change.
#[derive(Clone)]
pub struct CtxAuditRecorder {
    ctx: TenantCtx,
}

impl CtxAuditRecorder {
    /// A recorder for `ctx`.
    #[must_use]
    pub fn new(ctx: TenantCtx) -> Self {
        Self { ctx }
    }
}

#[async_trait]
impl AuditRecorder for CtxAuditRecorder {
    async fn record(&self, record: AuditRecord) -> Result<(), ApiError> {
        let mut conn = self.ctx.tx().await?;
        write_event(
            &mut conn,
            Some(self.ctx.tenant_id()),
            self.ctx.actor(),
            &record,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use flur_module_api::ResidentId;

    use super::*;

    fn user(global_admin: bool, role: Option<TenantRole>) -> Principal {
        Principal::User {
            user_id: UserId::new(),
            global_admin,
            role,
            resident: Some(ResidentId::new()),
        }
    }

    #[test]
    fn actor_roles_follow_the_principal() {
        let role = |p| match AuditActor::from_principal(&p) {
            AuditActor::User { role, .. } => role,
            other => panic!("{other:?}"),
        };
        assert_eq!(role(user(true, None)), ActorRole::GlobalAdmin);
        assert_eq!(
            role(user(true, Some(TenantRole::TenantAdmin))),
            ActorRole::GlobalAdmin
        );
        assert_eq!(
            role(user(false, Some(TenantRole::TenantAdmin))),
            ActorRole::TenantAdmin
        );
        assert_eq!(
            role(user(false, Some(TenantRole::Member))),
            ActorRole::Member
        );
    }

    #[test]
    fn kiosks_are_recorded_as_kiosk_actors() {
        let kiosk_id = KioskId::new();
        let actor = AuditActor::from_principal(&Principal::Kiosk {
            kiosk_id,
            tenant_id: TenantId::new(),
        });
        assert_eq!(actor, AuditActor::Kiosk(kiosk_id));
        assert_eq!(actor.parts(), ("kiosk", Some(kiosk_id.as_uuid()), "kiosk"));
    }
}
