// SPDX-License-Identifier: MIT

//! HTTP routes of the calendar module (concept doc `module-calendar`).
//!
//! Every route declares its [`Action`] (rule P1). Reading is `Read`. Creating is shared, and the
//! handler additionally authorizes the resident an entry is created for; changing and deleting are
//! person-related: the router loads the entry first and authorizes `Act` for its resident (`None`
//! for the flat's todos, so everybody may change them; rule P3).

use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use flur_module_api::{
    Action, ApiError, ApiJson, ApiQuery, InstanceCtx, ModuleError, ModuleRouter, ModuleRoutes,
    Problem, ResidentId, ResidentSummary, ValidationErrors,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::CalendarModule;
use crate::config::Config;
use crate::derived;
use crate::domain::{self, Draft, Entry, check_range, lives_in_flat};
use crate::kind::{Kind, Shape, Slot};
use crate::recurrence::{self, Frequency, Recurrence};
use crate::store::{self, Row};

/// Errors of the module (codes are prefixed `calendar_`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CalendarError {
    /// The calendar does not offer the kind, or nobody can enter it (birthdays).
    #[error("this kind of entry is not available in this calendar")]
    KindUnavailable,
}

impl ModuleError for CalendarError {
    const MODULE_TYPE: &'static str = "calendar";

    fn code(&self) -> &'static str {
        match self {
            Self::KindUnavailable => "calendar_kind_unavailable",
        }
    }

    fn status(&self) -> StatusCode {
        StatusCode::UNPROCESSABLE_ENTITY
    }
}

/// A resident as the calendar names them.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ResidentRef {
    /// Resident id.
    pub id: ResidentId,
    /// Display name.
    pub name: String,
}

/// A kind the calendar offers and what the caller can do with it.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct KindView {
    /// The kind.
    pub kind: Kind,
    /// The caller may enter an entry of this kind.
    pub can_create: bool,
    /// For a kind that belongs to a resident: those living in the flat today the caller may enter
    /// it for. Empty for a kind that belongs to the flat.
    pub residents: Vec<ResidentRef>,
    /// The fields of an entry of this kind; `null` for a derived kind nobody can enter.
    pub shape: Option<Shape>,
}

/// The rule of a series, as it is entered and shown.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecurrenceRule {
    /// The unit: days, weeks or months.
    pub frequency: Frequency,
    /// Every n-th unit, 1 to 30.
    pub interval: u8,
    /// Last day an occurrence may fall on; left out, the series runs 12 months from the first day.
    #[serde(default)]
    pub until: Option<NaiveDate>,
}

/// Which occurrences of a series a change or a deletion reaches.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Only the entry itself.
    #[default]
    This,
    /// The entry and every later occurrence of its series.
    ThisAndFuture,
    /// Every occurrence of its series.
    Series,
}

/// Query of `DELETE /entries/{id}`.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ScopeQuery {
    /// Which occurrences to delete when the entry belongs to a series; default `this`.
    #[serde(default)]
    pub scope: Scope,
}

/// One entry of the calendar.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct EntryView {
    /// Entry id; `null` for a derived entry (birthdays), which cannot be changed.
    pub id: Option<Uuid>,
    /// What it is.
    pub kind: Kind,
    /// The text of a todo or the note of an absence.
    pub title: Option<String>,
    /// First day.
    pub starts_on: NaiveDate,
    /// Last day; the same as `starts_on` for a single day.
    pub ends_on: NaiveDate,
    /// The resident it belongs to.
    pub resident_id: Option<ResidentId>,
    /// Display name of that resident.
    pub resident_name: Option<String>,
    /// Age turned (birthdays).
    pub age: Option<u16>,
    /// The day a todo was ticked off; `null` while it is open.
    pub done_on: Option<NaiveDate>,
    /// The series this entry is an occurrence of; `null` for a single entry.
    pub series_id: Option<Uuid>,
    /// The rule of that series.
    pub recurrence: Option<RecurrenceRule>,
    /// The caller may change and delete it.
    pub can_edit: bool,
    /// The caller may tick it off or back (todos).
    pub can_complete: bool,
}

/// Response of `GET /entries`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct Calendar {
    /// Today in the flat's time zone.
    pub today: NaiveDate,
    /// The kinds this calendar offers, in list order.
    pub kinds: Vec<KindView>,
    /// The entries touching the requested days, ordered by first day.
    pub entries: Vec<EntryView>,
}

/// Query of `GET /entries`.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EntriesQuery {
    /// First day, `YYYY-MM-DD`.
    pub from: NaiveDate,
    /// Last day, included; at most 366 days after `from`.
    pub to: NaiveDate,
}

/// Body of `POST /entries`.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewEntry {
    /// What it is.
    pub kind: Kind,
    /// The text of a todo, the note of an absence.
    #[serde(default)]
    pub title: Option<String>,
    /// The resident an absence is for. Left out, it is the actor's own resident (a user
    /// linked to one); a kiosk or an unlinked user must name it.
    #[serde(default)]
    pub resident_id: Option<ResidentId>,
    /// First day, `YYYY-MM-DD`.
    pub starts_on: NaiveDate,
    /// Last day; defaults to `starts_on`.
    #[serde(default)]
    pub ends_on: Option<NaiveDate>,
    /// Repeat the entry (todos): one occurrence per day of the rule, created up front.
    #[serde(default)]
    pub recurrence: Option<RecurrenceRule>,
}

/// Body of `PATCH /entries/{id}`; fields that are left out stay as they are.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EntryChange {
    /// New text; an empty text removes an optional one.
    #[serde(default)]
    pub title: Option<String>,
    /// New first day. A single-day entry moves as a whole.
    #[serde(default)]
    pub starts_on: Option<NaiveDate>,
    /// New last day.
    #[serde(default)]
    pub ends_on: Option<NaiveDate>,
    /// Tick a todo off (`true`) or back (`false`). Always only this entry.
    #[serde(default)]
    pub done: Option<bool>,
    /// Which occurrences of a series the text and day changes reach; default `this`.
    #[serde(default)]
    pub scope: Scope,
    /// Make a single entry repeat: it becomes the first occurrence of a new series. Not allowed
    /// on an entry that already belongs to a series.
    #[serde(default)]
    pub recurrence: Option<RecurrenceRule>,
}

/// Routes mounted under an instance.
#[must_use]
pub fn instance_routes() -> ModuleRoutes<CalendarModule> {
    ModuleRouter::<CalendarModule>::new()
        .get("/entries", Action::Read, list)
        .post("/entries", Action::Act, create)
        .patch("/entries/{id}", Action::Act, update)
        .delete("/entries/{id}", Action::Act, remove)
        .build()
}

/// The shape of `kind` if this calendar offers it and people can enter it.
fn available(config: &Config, kind: Kind) -> Result<Shape, CalendarError> {
    kind.shape()
        .filter(|_| config.has(kind))
        .ok_or(CalendarError::KindUnavailable)
}

fn name_of(residents: &[ResidentSummary], id: ResidentId) -> Option<String> {
    residents
        .iter()
        .find(|resident| resident.id == id)
        .map(|resident| resident.display_name.clone())
}

fn entry_view(entry: &Entry, residents: &[ResidentSummary]) -> EntryView {
    let can_edit = entry.id.is_some();
    EntryView {
        id: entry.id,
        kind: entry.kind,
        title: entry.title.clone(),
        starts_on: entry.starts_on,
        ends_on: entry.ends_on,
        resident_id: entry.resident,
        resident_name: entry.resident.and_then(|id| name_of(residents, id)),
        age: entry.age,
        done_on: entry.done_on,
        series_id: entry.recurrence.map(|series| series.id),
        recurrence: entry.recurrence.map(|series| RecurrenceRule {
            frequency: series.rule.frequency,
            interval: series.rule.interval,
            until: series.rule.until,
        }),
        can_edit,
        can_complete: can_edit && entry.kind.shape().is_some_and(|shape| shape.completable),
    }
}

fn kind_view(ctx: &InstanceCtx<Config>, kind: Kind, residents: &[ResidentSummary]) -> KindView {
    let shape = kind.shape();
    let today = ctx.today();
    let for_residents: Vec<ResidentRef> = match shape {
        Some(shape) if shape.resident != Slot::Forbidden => residents
            .iter()
            .filter(|resident| lives_in_flat(resident, today))
            .map(|resident| ResidentRef {
                id: resident.id,
                name: resident.display_name.clone(),
            })
            .collect(),
        _ => Vec::new(),
    };
    let can_create =
        shape.is_some_and(|shape| shape.resident == Slot::Forbidden) || !for_residents.is_empty();
    KindView {
        kind,
        can_create,
        residents: for_residents,
        shape,
    }
}

/// Rules CA5–CA8.
#[utoipa::path(
    get,
    path = "/entries",
    operation_id = "calendarListEntries",
    params(EntriesQuery),
    responses(
        (status = 200, description = "The offered kinds and the entries of the days", body = Calendar),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 422, description = "Invalid range", body = Problem),
    ),
    tag = "calendar"
)]
async fn list(
    ctx: InstanceCtx<Config>,
    ApiQuery(query): ApiQuery<EntriesQuery>,
) -> Result<ApiJson<Calendar>, ApiError> {
    check_range(query.from, query.to)?;
    let config = ctx.config();
    let residents = ctx.residents().list().await?;

    let stored: Vec<&str> = config
        .kinds
        .iter()
        .filter(|kind| kind.shape().is_some())
        .map(|kind| kind.key())
        .collect();
    let mut entries: Vec<Entry> = if stored.is_empty() {
        Vec::new()
    } else {
        let mut conn = ctx.tx().await?;
        store::list_between(&mut conn, ctx.instance_id(), &stored, query.from, query.to)
            .await?
            .iter()
            .filter_map(Row::entry)
            .collect()
    };
    for kind in &config.kinds {
        entries.extend(derived::collect(*kind, &residents, query.from, query.to));
    }
    domain::sort(&mut entries);

    Ok(ApiJson(Calendar {
        today: ctx.today(),
        kinds: config
            .kinds
            .iter()
            .map(|kind| kind_view(&ctx, *kind, &residents))
            .collect(),
        entries: entries
            .iter()
            .map(|entry| entry_view(entry, &residents))
            .collect(),
    }))
}

async fn respond(ctx: &InstanceCtx<Config>, row: &Row) -> Result<ApiJson<EntryView>, ApiError> {
    let entry = row
        .entry()
        .ok_or_else(|| ApiError::internal("stored entry has an unknown kind"))?;
    let residents = ctx.residents().list().await?;
    Ok(ApiJson(entry_view(&entry, &residents)))
}

/// Rules CA1–CA3 and CA11–CA12.
#[utoipa::path(
    post,
    path = "/entries",
    operation_id = "calendarCreateEntry",
    request_body = NewEntry,
    responses(
        (status = 201, description = "The new entry", body = EntryView),
        (status = 403, description = "The entry is for another resident", body = Problem),
        (status = 422, description = "Invalid entry or calendar_kind_unavailable", body = Problem),
    ),
    tag = "calendar"
)]
async fn create(
    ctx: InstanceCtx<Config>,
    ApiJson(body): ApiJson<NewEntry>,
) -> Result<(StatusCode, ApiJson<EntryView>), ApiError> {
    let shape = available(ctx.config(), body.kind)?;
    let resident = body.resident_id.or_else(|| {
        Some(shape)
            .filter(|shape| shape.resident != Slot::Forbidden)
            .and_then(|_| ctx.actor().resident())
    });
    let draft = Draft {
        kind: body.kind,
        title: body.title,
        resident,
        starts_on: body.starts_on,
        ends_on: body.ends_on.unwrap_or(body.starts_on),
    }
    .check()?;
    if let Some(resident) = draft.resident {
        if ctx.residents().get(resident).await?.is_none() {
            return Err(ValidationErrors::single("resident_id", "unknown_resident").into());
        }
    }

    let rule = checked_rule(shape, body.recurrence, draft.starts_on)?;

    let row = {
        let mut conn = ctx.tx().await?;
        let (tenant, instance) = (ctx.tenant_id(), ctx.instance_id());
        let id = match rule {
            None => store::insert(&mut conn, tenant, instance, &draft, None).await?,
            Some(rule) => {
                let series = store::insert_series(&mut conn, tenant, instance, rule).await?;
                let days = rule.days(draft.starts_on);
                let id = store::insert(&mut conn, tenant, instance, &draft, Some(series)).await?;
                let rest = days.get(1..).unwrap_or_default();
                store::insert_occurrences(&mut conn, tenant, instance, &draft, series, rest)
                    .await?;
                id
            }
        };
        store::get(&mut conn, instance, id)
            .await?
            .ok_or_else(|| ApiError::internal("stored entry is missing"))?
    };
    ctx.audit("calendar.entry.created", Some(row.id), draft.resident)
        .await?;
    ctx.publish_data_changed();
    Ok((StatusCode::CREATED, respond(&ctx, &row).await?))
}

/// The rule of a request, checked against the shape of the kind and the first day (rule CA11).
fn checked_rule(
    shape: Shape,
    input: Option<RecurrenceRule>,
    first: NaiveDate,
) -> Result<Option<Recurrence>, ValidationErrors> {
    let Some(rule) = input else {
        return Ok(None);
    };
    if !shape.repeatable {
        return Err(ValidationErrors::single("recurrence", "not_allowed"));
    }
    Recurrence {
        frequency: rule.frequency,
        interval: rule.interval,
        until: rule.until,
    }
    .check(first)
    .map(Some)
}

async fn load(ctx: &InstanceCtx<Config>, id: Uuid) -> Result<(Row, Kind, Shape), ApiError> {
    let row = {
        let mut conn = ctx.tx().await?;
        store::get(&mut conn, ctx.instance_id(), id).await?
    }
    .ok_or_else(ApiError::not_found)?;
    let kind = Kind::from_key(&row.kind).ok_or_else(ApiError::not_found)?;
    let shape = available(ctx.config(), kind)?;
    Ok((row, kind, shape))
}

/// Rules CA1, CA2, CA4, CA13 and CA15.
#[utoipa::path(
    patch,
    path = "/entries/{id}",
    operation_id = "calendarUpdateEntry",
    params(("id" = Uuid, Path, description = "Entry id")),
    request_body = EntryChange,
    responses(
        (status = 200, description = "The changed entry", body = EntryView),
        (status = 403, description = "The entry belongs to another resident", body = Problem),
        (status = 404, description = "No such entry", body = Problem),
        (status = 422, description = "Invalid change or calendar_kind_unavailable", body = Problem),
    ),
    tag = "calendar"
)]
async fn update(
    ctx: InstanceCtx<Config>,
    Path(id): Path<Uuid>,
    ApiJson(change): ApiJson<EntryChange>,
) -> Result<ApiJson<EntryView>, ApiError> {
    {
        let mut conn = ctx.tx().await?;
        store::lock(&mut conn, ctx.instance_id(), id).await?;
    }
    let (row, kind, shape) = load(&ctx, id).await?;
    if change.done.is_some() && !shape.completable {
        return Err(ValidationErrors::single("done", "not_allowed").into());
    }
    let starts_on = change.starts_on.unwrap_or(row.starts_on);
    let ends_on = change.ends_on.unwrap_or(if shape.spans_days {
        row.ends_on
    } else {
        starts_on
    });
    let draft = Draft {
        kind,
        title: change.title.or_else(|| row.title.clone()),
        resident: row.resident_id,
        starts_on,
        ends_on,
    }
    .check()?;
    let rule = if row.series_id.is_some() && change.recurrence.is_some() {
        return Err(ValidationErrors::single("recurrence", "not_allowed").into());
    } else {
        checked_rule(shape, change.recurrence, draft.starts_on)?
    };
    let done_on = match change.done {
        None => row.done_on,
        Some(false) => None,
        Some(true) => row.done_on.or_else(|| Some(ctx.today())),
    };

    let changed = {
        let mut conn = ctx.tx().await?;
        let instance = ctx.instance_id();
        let changed = match (change.scope, row.series_id) {
            (Scope::This, _) | (_, None) => {
                store::update(&mut conn, instance, id, &draft, done_on).await?
            }
            (scope, Some(series)) => {
                let from = (scope == Scope::ThisAndFuture).then_some(row.starts_on);
                let shift = i32::try_from((draft.starts_on - row.starts_on).num_days())
                    .map_err(|_| ValidationErrors::single("starts_on", "out_of_range"))?;
                store::update_series(
                    &mut conn,
                    instance,
                    series,
                    from,
                    draft.title.as_deref(),
                    shift,
                )
                .await?;
                // A tick is always this occurrence's own.
                store::set_done(&mut conn, instance, id, done_on).await?
            }
        };
        let moved = recurrence::rhythm_shift(draft.starts_on, row.done_on, done_on);
        if let (Some(series), Some((shift, ticked))) = (row.series_id, moved) {
            store::shift_later(&mut conn, instance, series, draft.starts_on, ticked, shift).await?;
        }
        changed
    };
    if !changed {
        return Err(ApiError::not_found());
    }
    if let Some(rule) = rule {
        // The entry becomes the first occurrence of a new series.
        let mut conn = ctx.tx().await?;
        let (tenant, instance) = (ctx.tenant_id(), ctx.instance_id());
        let series = store::insert_series(&mut conn, tenant, instance, rule).await?;
        store::attach_series(&mut conn, instance, id, series).await?;
        let rest = rule.days(draft.starts_on);
        let rest = rest.get(1..).unwrap_or_default();
        store::insert_occurrences(&mut conn, tenant, instance, &draft, series, rest).await?;
    }
    ctx.audit("calendar.entry.updated", Some(id), row.resident_id)
        .await?;
    ctx.publish_data_changed();
    let row = {
        let mut conn = ctx.tx().await?;
        store::get(&mut conn, ctx.instance_id(), id).await?
    }
    .ok_or_else(ApiError::not_found)?;
    respond(&ctx, &row).await
}

/// Rules CA4 and CA13.
#[utoipa::path(
    delete,
    path = "/entries/{id}",
    operation_id = "calendarDeleteEntry",
    params(("id" = Uuid, Path, description = "Entry id"), ScopeQuery),
    responses(
        (status = 204, description = "The entry is gone"),
        (status = 403, description = "The entry belongs to another resident", body = Problem),
        (status = 404, description = "No such entry", body = Problem),
        (status = 422, description = "calendar_kind_unavailable", body = Problem),
    ),
    tag = "calendar"
)]
async fn remove(
    ctx: InstanceCtx<Config>,
    Path(id): Path<Uuid>,
    ApiQuery(query): ApiQuery<ScopeQuery>,
) -> Result<StatusCode, ApiError> {
    let (row, _, _) = load(&ctx, id).await?;
    {
        let mut conn = ctx.tx().await?;
        let instance = ctx.instance_id();
        match (query.scope, row.series_id) {
            (Scope::This, _) | (_, None) => {
                if !store::delete(&mut conn, instance, id).await? {
                    return Err(ApiError::not_found());
                }
                store::prune_series(&mut conn, instance).await?;
            }
            (scope, Some(series)) => {
                let from = (scope == Scope::ThisAndFuture).then_some(row.starts_on);
                store::delete_series(&mut conn, instance, series, from).await?;
            }
        }
    }
    ctx.audit("calendar.entry.deleted", Some(id), row.resident_id)
        .await?;
    ctx.publish_data_changed();
    Ok(StatusCode::NO_CONTENT)
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(list, create, update, remove),
    components(schemas(
        Calendar,
        KindView,
        ResidentRef,
        EntryView,
        NewEntry,
        EntryChange,
        RecurrenceRule,
        Frequency,
        Scope,
        Kind
    ))
)]
struct Doc;

/// OpenAPI description of the module's routes.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    <Doc as utoipa::OpenApi>::openapi()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_carry_the_module_prefix() {
        CalendarError::KindUnavailable.assert_code_prefix();
        assert_eq!(
            CalendarError::KindUnavailable.status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    #[test]
    fn only_offered_stored_kinds_are_available() {
        let config = Config {
            kinds: [Kind::Todo, Kind::Birthday].into_iter().collect(),
        };
        assert!(available(&config, Kind::Todo).is_ok());
        assert_eq!(
            available(&config, Kind::Absence).unwrap_err(),
            CalendarError::KindUnavailable
        );
        assert_eq!(
            available(&config, Kind::Birthday).unwrap_err(),
            CalendarError::KindUnavailable
        );
    }
}
