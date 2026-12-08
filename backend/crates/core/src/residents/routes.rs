// SPDX-License-Identifier: MIT

//! HTTP endpoints of residents.
//!
//! Every write handler builds the module-facing
//! [`TenantContext`](flur_module_api::TenantContext) on the request's
//! transaction, runs its flow from [`super::service`] (the `residency_guard`
//! hooks run inside it), commits through the context factory (queued events
//! leave after the commit, RT1) and only then dispatches the `on_*` hooks
//! (E9). An error response rolls the request transaction back.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, FromRef, Path, State};
use axum::http::StatusCode;
use chrono::NaiveDate;
use flur_module_api::{
    Action, ApiError, ApiJson, ApiQuery, AuditRecord, ResidentChange, ResidentId, TenantContext,
    ValidationErrors,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::domain::{Stay, validate_name};
use super::repo::{self, ResidentRow, StayRow};
use super::service::{self, MoveIn, domain_error};
use crate::auth::Authenticator;
use crate::authz::router::{CoreRouter, CoreRoutes};
use crate::events::EventKind;
use crate::instances::{Instances, RequestContext};
use crate::tenancy::scope::RouteScope;
use crate::tenancy::{Tenancy, TenantCtx};

/// One stay of a resident in the flat.
#[derive(Debug, Serialize, ToSchema)]
pub struct StayView {
    /// First day of the stay.
    pub entry_date: NaiveDate,
    /// Move-out day (exclusive); `null` while living there.
    pub exit_date: Option<NaiveDate>,
}

impl From<&StayRow> for StayView {
    fn from(row: &StayRow) -> Self {
        Self {
            entry_date: row.entry_date,
            exit_date: row.exit_date,
        }
    }
}

/// A resident as the API shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ResidentView {
    /// Resident id.
    pub id: ResidentId,
    /// `nickname ?? first_name`.
    pub display_name: String,
    /// First name.
    pub first_name: String,
    /// Last name.
    pub last_name: String,
    /// Nickname.
    pub nickname: Option<String>,
    /// Birthday.
    pub birth_date: Option<NaiveDate>,
    /// First day in the flat (first entry).
    pub entry_date: NaiveDate,
    /// Move-out day (exclusive) of the latest stay; `null` while living there.
    pub exit_date: Option<NaiveDate>,
    /// All stays in the flat, oldest first.
    pub stays: Vec<StayView>,
}

impl ResidentView {
    fn new(row: ResidentRow, stays: &[StayRow]) -> Self {
        let stays = stays
            .iter()
            .filter(|stay| stay.resident_id == row.id)
            .map(StayView::from)
            .collect();
        Self {
            id: row.id,
            display_name: row.display_name(),
            first_name: row.first_name,
            last_name: row.last_name,
            nickname: row.nickname,
            birth_date: row.birth_date,
            entry_date: row.entry_date,
            exit_date: row.exit_date,
            stays,
        }
    }
}

/// Query of `GET /tenants/{tenant_id}/residents`.
#[derive(Debug, Deserialize)]
pub struct ResidentsQuery {
    /// `YYYY-MM-DD`: only residents living there on that day.
    pub active_on: Option<String>,
}

/// Body of `PATCH /tenants/{tenant_id}/residents/{id}`. Names need `Manage`;
/// nickname and birthday are allowed for the resident themself. An empty
/// nickname clears it.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ResidentPatch {
    /// New first name.
    pub first_name: Option<String>,
    /// New last name.
    pub last_name: Option<String>,
    /// New nickname (`""` clears it).
    pub nickname: Option<String>,
    /// New birthday.
    pub birth_date: Option<NaiveDate>,
}

/// Body of `POST /tenants/{tenant_id}/residents/move-in` (E1, E4).
#[derive(Debug, Deserialize, ToSchema)]
pub struct MoveInInput {
    /// First name, not blank.
    pub first_name: String,
    /// Last name, not blank.
    pub last_name: String,
    /// Optional nickname.
    pub nickname: Option<String>,
    /// Optional birthday.
    pub birth_date: Option<NaiveDate>,
    /// First day in the flat.
    pub entry_date: NaiveDate,
}

/// Body of `POST /tenants/{tenant_id}/residents/{id}/move-in` (E10): the resident moves in again.
#[derive(Debug, Deserialize, ToSchema)]
pub struct MoveInAgainInput {
    /// First day of the new stay.
    pub entry_date: NaiveDate,
}

/// Body of `POST /tenants/{tenant_id}/residents/{id}/move-out` (E5); send `{}` for today.
#[derive(Debug, Deserialize, ToSchema)]
pub struct MoveOutInput {
    /// Move-out day (exclusive); defaults to today.
    pub exit_date: Option<NaiveDate>,
}

/// One stay in the body of `PUT /tenants/{tenant_id}/residents/{id}/stays`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct StayInput {
    /// First day of the stay.
    pub entry_date: NaiveDate,
    /// Move-out day (exclusive); `null` while living there.
    pub exit_date: Option<NaiveDate>,
}

/// Body of `PUT /tenants/{tenant_id}/residents/{id}/stays` (E6): all stays of the resident.
#[derive(Debug, Deserialize, ToSchema)]
pub struct StaysInput {
    /// The complete list of stays; replaces the current one. At least one.
    pub stays: Vec<StayInput>,
}

fn path_id<T: std::str::FromStr>(params: &HashMap<String, String>) -> Result<T, ApiError> {
    params
        .get("id")
        .and_then(|raw| raw.parse().ok())
        .ok_or_else(ApiError::not_found)
}

fn invalid_date(path: &'static str) -> ApiError {
    ApiError::validation_failed(&ValidationErrors::single(path, "invalid_date"))
}

fn parse_date(path: &'static str, raw: &str) -> Result<NaiveDate, ApiError> {
    NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| invalid_date(path))
}

/// The module-facing context of a write request plus the service that commits it.
pub(crate) struct Write {
    instances: Instances,
    request: RequestContext,
}

impl Write {
    pub(crate) async fn begin(
        instances: Instances,
        ctx: &TenantCtx,
        scope: &RouteScope,
    ) -> Result<Self, ApiError> {
        let request = instances.tenant_context(ctx, scope).await?;
        Ok(Self { instances, request })
    }

    pub(crate) fn tenant(&self) -> &TenantContext {
        &self.request.tenant
    }

    /// Commits the request transaction and delivers `residents.changed` (E9, RT1).
    async fn commit(&self) -> Result<(), ApiError> {
        self.request.push(EventKind::ResidentsChanged {});
        self.instances.factory().finish(&self.request, true).await
    }

    /// Commits, then runs `on_resident_changed` of every enabled instance (after commit).
    pub(crate) async fn commit_resident(
        &self,
        change: Option<&ResidentChange>,
    ) -> Result<(), ApiError> {
        self.commit().await?;
        if let Some(change) = change {
            self.instances
                .hooks_dispatcher()
                .on_resident_changed(self.tenant(), change)
                .await;
        }
        Ok(())
    }
}

/// `GET /tenants/{tenant_id}/residents?active_on=`
#[utoipa::path(get, path = "/api/v1/tenants/{tenant_id}/residents", operation_id = "listResidents",
    params(("tenant_id" = String, Path, description = "The flat"), ("active_on" = Option<String>, Query, description = "YYYY-MM-DD: only residents living there on that day")),
    responses((status = 200, description = "Residents ordered by entry date", body = Vec<ResidentView>), (status = 422, description = "Invalid date", body = flur_module_api::Problem)), tag = "residents")]
pub async fn list_residents(
    ctx: TenantCtx,
    ApiQuery(query): ApiQuery<ResidentsQuery>,
) -> Result<Json<Vec<ResidentView>>, ApiError> {
    let active_on = query
        .active_on
        .as_deref()
        .map(|raw| parse_date("active_on", raw))
        .transpose()?;
    let mut conn = ctx.tx().await?;
    let rows = repo::list_residents(&mut conn, active_on).await?;
    let stays = repo::list_stays(&mut conn, None).await?;
    Ok(Json(
        rows.into_iter()
            .map(|row| ResidentView::new(row, &stays))
            .collect(),
    ))
}

async fn load_resident(ctx: &TenantCtx, id: ResidentId) -> Result<ResidentView, ApiError> {
    let mut conn = ctx.tx().await?;
    let row = repo::get_resident(&mut conn, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let stays = repo::list_stays(&mut conn, Some(id)).await?;
    Ok(ResidentView::new(row, &stays))
}

/// `POST /tenants/{tenant_id}/residents/move-in` (E1, E4, E9)
#[utoipa::path(post, path = "/api/v1/tenants/{tenant_id}/residents/move-in", operation_id = "moveIn", params(("tenant_id" = String, Path, description = "The flat")), request_body = MoveInInput,
    responses((status = 201, description = "Moved in", body = ResidentView), (status = 409, description = "A module guard rejected", body = flur_module_api::Problem), (status = 422, description = "Invalid input", body = flur_module_api::Problem)), tag = "residents")]
pub async fn move_in(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    ApiJson(input): ApiJson<MoveInInput>,
) -> Result<(StatusCode, Json<ResidentView>), ApiError> {
    let write = Write::begin(instances.clone(), &ctx, &scope).await?;
    let change = service::move_in(
        write.tenant(),
        &*instances.hooks_dispatcher(),
        MoveIn {
            first_name: input.first_name,
            last_name: input.last_name,
            nickname: input.nickname,
            birth_date: input.birth_date,
            entry_date: input.entry_date,
        },
    )
    .await?;
    let view = load_resident(&ctx, change.resident_id).await?;
    write.commit_resident(Some(&change)).await?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// `POST /tenants/{tenant_id}/residents/{id}/move-in` (E10, E4, E9)
#[utoipa::path(post, path = "/api/v1/tenants/{tenant_id}/residents/{id}/move-in", operation_id = "moveInAgain", params(("tenant_id" = String, Path, description = "The flat"), ("id" = String, Path, description = "Resident id")), request_body = MoveInAgainInput,
    responses((status = 200, description = "Moved in again", body = ResidentView), (status = 404, description = "Unknown resident", body = flur_module_api::Problem), (status = 409, description = "A module guard rejected", body = flur_module_api::Problem), (status = 422, description = "Still living there or overlapping stay", body = flur_module_api::Problem)), tag = "residents")]
pub async fn move_in_again(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    Path(params): Path<HashMap<String, String>>,
    ApiJson(input): ApiJson<MoveInAgainInput>,
) -> Result<Json<ResidentView>, ApiError> {
    let id: ResidentId = path_id(&params)?;
    let write = Write::begin(instances.clone(), &ctx, &scope).await?;
    let change = service::move_in_again(
        write.tenant(),
        &*instances.hooks_dispatcher(),
        id,
        input.entry_date,
    )
    .await?;
    let view = load_resident(&ctx, id).await?;
    write.commit_resident(Some(&change)).await?;
    Ok(Json(view))
}

/// `POST /tenants/{tenant_id}/residents/{id}/move-out` (E5, E9)
#[utoipa::path(post, path = "/api/v1/tenants/{tenant_id}/residents/{id}/move-out", operation_id = "moveOut", params(("tenant_id" = String, Path, description = "The flat"), ("id" = String, Path, description = "Resident id")), request_body = MoveOutInput,
    responses((status = 200, description = "Moved out", body = ResidentView), (status = 404, description = "Unknown resident", body = flur_module_api::Problem), (status = 422, description = "Exit before entry", body = flur_module_api::Problem)), tag = "residents")]
pub async fn move_out(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    Path(params): Path<HashMap<String, String>>,
    ApiJson(input): ApiJson<MoveOutInput>,
) -> Result<Json<ResidentView>, ApiError> {
    let id: ResidentId = path_id(&params)?;
    let write = Write::begin(instances, &ctx, &scope).await?;
    let change = service::move_out(write.tenant(), id, input.exit_date).await?;
    let view = load_resident(&ctx, id).await?;
    write.commit_resident(Some(&change)).await?;
    Ok(Json(view))
}

/// `PUT /tenants/{tenant_id}/residents/{id}/stays` (E6, E9)
#[utoipa::path(put, path = "/api/v1/tenants/{tenant_id}/residents/{id}/stays", operation_id = "updateStays", params(("tenant_id" = String, Path, description = "The flat"), ("id" = String, Path, description = "Resident id")), request_body = StaysInput,
    responses((status = 200, description = "Stays replaced", body = ResidentView), (status = 404, description = "Unknown resident", body = flur_module_api::Problem), (status = 422, description = "No stay, exit before entry or overlapping stays", body = flur_module_api::Problem)), tag = "residents")]
pub async fn update_stays(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    Path(params): Path<HashMap<String, String>>,
    ApiJson(input): ApiJson<StaysInput>,
) -> Result<Json<ResidentView>, ApiError> {
    let id: ResidentId = path_id(&params)?;
    let write = Write::begin(instances, &ctx, &scope).await?;
    let stays = input
        .stays
        .into_iter()
        .map(|stay| Stay {
            entry: stay.entry_date,
            exit: stay.exit_date,
        })
        .collect();
    service::replace_stays(write.tenant(), id, stays).await?;
    let view = load_resident(&ctx, id).await?;
    write.commit().await?;
    Ok(Json(view))
}

/// `PATCH /tenants/{tenant_id}/residents/{id}`
///
/// The route declares `Act` (actor principle, P3): every actor may change nickname and
/// birthday of any resident. Names are administration and are decided here, after the
/// body is read: they need `Manage`.
#[utoipa::path(patch, path = "/api/v1/tenants/{tenant_id}/residents/{id}", operation_id = "updateResident", params(("tenant_id" = String, Path, description = "The flat"), ("id" = String, Path, description = "Resident id")), request_body = ResidentPatch,
    responses((status = 200, description = "Updated", body = ResidentView), (status = 403, description = "Names need the tenant admin; nickname and birthday any actor", body = flur_module_api::Problem), (status = 404, description = "Unknown resident", body = flur_module_api::Problem), (status = 409, description = "Target room occupied (room_occupied)", body = flur_module_api::Problem), (status = 422, description = "Invalid input or room_not_habitable", body = flur_module_api::Problem)), tag = "residents")]
pub async fn patch_resident(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    Path(params): Path<HashMap<String, String>>,
    ApiJson(patch): ApiJson<ResidentPatch>,
) -> Result<Json<ResidentView>, ApiError> {
    let id: ResidentId = path_id(&params)?;
    let current = {
        let mut conn = ctx.tx().await?;
        repo::get_resident(&mut conn, id)
            .await?
            .ok_or_else(ApiError::not_found)?
    };
    if patch.first_name.is_some() || patch.last_name.is_some() {
        ctx.authorize(&Action::Manage)?;
    } else {
        ctx.authorize(&Action::Act)?;
    }
    let first_name = patch.first_name.unwrap_or(current.first_name);
    let last_name = patch.last_name.unwrap_or(current.last_name);
    validate_name("first_name", &first_name).map_err(domain_error)?;
    validate_name("last_name", &last_name).map_err(domain_error)?;
    let nickname = match patch.nickname {
        Some(nick) => Some(nick.trim().to_owned()).filter(|n| !n.is_empty()),
        None => current.nickname,
    };
    let birth_date = patch.birth_date.or(current.birth_date);
    {
        let mut conn = ctx.tx().await?;
        repo::set_profile(
            &mut conn,
            id,
            first_name.trim(),
            last_name.trim(),
            nickname.as_deref(),
            birth_date,
        )
        .await?;
    }
    ctx.record_audit(AuditRecord {
        action: "residents.resident.updated".to_owned(),
        instance_id: None,
        entity_id: Some(id.as_uuid()),
        subject: Some(id),
    })
    .await?;
    let write = Write::begin(instances, &ctx, &scope).await?;
    let view = load_resident(&ctx, id).await?;
    write.commit().await?;
    Ok(Json(view))
}

/// The routes of residents (relative to `/api/v1`).
pub fn routes<S>() -> CoreRoutes<S>
where
    S: Clone + Send + Sync + 'static,
    Authenticator: FromRef<S>,
    Tenancy: FromRef<S>,
    Instances: FromRef<S>,
{
    CoreRouter::new()
        .get(
            "/tenants/{tenant_id}/residents",
            Action::Read,
            list_residents,
        )
        .post(
            "/tenants/{tenant_id}/residents/move-in",
            Action::Manage,
            move_in,
        )
        .post(
            "/tenants/{tenant_id}/residents/{id}/move-in",
            Action::Manage,
            move_in_again,
        )
        .post(
            "/tenants/{tenant_id}/residents/{id}/move-out",
            Action::Manage,
            move_out,
        )
        .put(
            "/tenants/{tenant_id}/residents/{id}/stays",
            Action::Manage,
            update_stays,
        )
        .patch(
            "/tenants/{tenant_id}/residents/{id}",
            Action::Act,
            patch_resident,
        )
        .build()
}
