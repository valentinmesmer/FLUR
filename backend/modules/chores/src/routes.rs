// SPDX-License-Identifier: MIT

//! HTTP routes of the chores module (concept doc `module-chores`).
//!
//! Every route declares its [`Action`] (rule P1). The plan is the instance config, so it is changed
//! with the instance (by the administration); these routes only read the rounds and tick tasks off
//! or back, which is person-related: the router loads the assignment first and authorizes `Act`
//! for the resident it belongs to (rule P3), so a member can only tick their own tasks, a kiosk
//! and admins any task.

use std::collections::HashMap;

use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use flur_module_api::{
    Action, ApiError, ApiJson, ApiQuery, InstanceCtx, ModuleError, ModuleRouter, ModuleRoutes,
    Problem, ResidentId,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ChoresModule;
use crate::config::{Config, Task};
use crate::domain::{
    Rhythm, Status, TaskRule, WindowError, check_window, resting, sort_by_rotation, status,
};
use crate::materialize::{ensure_rounds, preview_round};
use crate::store::{self, Row};

/// Furthest round an overview looks into the past or the future, counted from the current one.
pub const MAX_OFFSET: i64 = 26;

/// Errors of the module (all `409`; codes are prefixed `chores_`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChoresError {
    /// The task is already done.
    #[error("task is already done")]
    AlreadyDone,
    /// The task is not done, so there is nothing to take back.
    #[error("task is not done")]
    NotDone,
    /// The round of the task has not started.
    #[error("the round has not started")]
    NotStarted,
    /// The round and its catch-up window are over.
    #[error("the round and its catch-up window are over")]
    WindowClosed,
}

impl ModuleError for ChoresError {
    const MODULE_TYPE: &'static str = "chores";

    fn code(&self) -> &'static str {
        match self {
            Self::AlreadyDone => "chores_already_done",
            Self::NotDone => "chores_not_done",
            Self::NotStarted => "chores_not_started",
            Self::WindowClosed => "chores_window_closed",
        }
    }

    fn status(&self) -> StatusCode {
        StatusCode::CONFLICT
    }
}

impl From<WindowError> for ChoresError {
    fn from(error: WindowError) -> Self {
        match error {
            WindowError::NotStarted => Self::NotStarted,
            WindowError::Closed => Self::WindowClosed,
        }
    }
}

/// One task of one person in one round.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AssignmentView {
    /// Assignment id.
    pub id: Uuid,
    /// Key of the task in the config.
    pub task_key: String,
    /// Name of the task.
    pub task_name: String,
    /// What belongs to the task.
    pub description: Option<String>,
    /// Who has to do it.
    pub resident_id: ResidentId,
    /// Display name of that resident, also after they moved out (rule V4).
    pub resident_name: String,
    /// Where the task stands.
    pub status: Status,
    /// The day it was done.
    pub done_on: Option<NaiveDate>,
    /// The caller may tick it off now.
    pub can_complete: bool,
    /// The caller may take the tick back now.
    pub can_reopen: bool,
}

/// One round with its tasks.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PeriodView {
    /// First day of the round.
    pub start: NaiveDate,
    /// Last day of the round.
    pub last_day: NaiveDate,
    /// Last day on which the tasks can still be done after the round; `null` without catch-up.
    pub catch_up_until: Option<NaiveDate>,
    /// `true` for the round that contains today.
    pub current: bool,
    /// `true` for a round that lies ahead: computed on the fly, not stored, so it can still change.
    pub planned: bool,
    /// An earlier round than this one can be read (`offset - 1`).
    pub has_previous: bool,
    /// The tasks, by their person in rotation order, then in plan order.
    pub assignments: Vec<AssignmentView>,
    /// Names of the people living in the flat without a task, in rotation order; empty for past
    /// rounds.
    pub free: Vec<String>,
    /// Names of the tasks due every round that sit this one out, in plan order; empty for past
    /// rounds.
    pub skipped: Vec<String>,
}

/// Response of `GET /overview`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct Overview {
    /// Today in the flat's time zone.
    pub today: NaiveDate,
    /// Days after a round in which its tasks can still be done; `0` when catching up is off.
    pub catch_up_days: u32,
    /// `true` while the plan has no tasks.
    pub no_tasks: bool,
    /// The requested round: `offset` rounds after (or before) the current one.
    pub period: PeriodView,
}

/// Query of `GET /overview`.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OverviewQuery {
    /// Rounds from the current one: `0` (default) the current round, negative the stored rounds
    /// before it, positive the future (−26 to 26).
    pub offset: Option<i64>,
}

/// Routes mounted under an instance.
#[must_use]
pub fn instance_routes() -> ModuleRoutes<ChoresModule> {
    ModuleRouter::<ChoresModule>::new()
        .get("/overview", Action::Read, overview)
        .get("/history", Action::Read, history)
        .post("/assignments/{id}/complete", Action::Act, complete)
        .post("/assignments/{id}/reopen", Action::Act, reopen)
        .build()
}

/// Most rows one history answers with (50 tasks × weekly rounds × several years).
pub const HISTORY_LIMIT: i64 = 20_000;

/// One task of one person in one stored round.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct HistoryItem {
    /// Key of the task in the config.
    pub task_key: String,
    /// Name of the task (the key once the task left the config).
    pub task_name: String,
    /// Who had to do it.
    pub resident_id: ResidentId,
    /// First day of the round.
    pub period_start: NaiveDate,
    /// Last day of the round.
    pub last_day: NaiveDate,
    /// The tenant-local day it was done.
    pub done_on: Option<NaiveDate>,
    /// The instant it was done.
    pub done_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Response of `GET /history`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct History {
    /// Today in the flat's time zone.
    pub today: NaiveDate,
    /// Days after a round in which its tasks can still be done; `0` when catching up is off.
    pub catch_up_days: u32,
    /// The stored rounds that touch the range, oldest first.
    pub items: Vec<HistoryItem>,
}

/// Query of `GET /history`.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HistoryQuery {
    /// First day of the range.
    pub from: NaiveDate,
    /// Last day of the range (included); not before `from`.
    pub to: NaiveDate,
}

/// The stored rounds that touch `from..=to` with who did what and when. Nothing is planned or
/// stored by reading it; future rounds do not appear. Read by modules that evaluate the plan.
#[utoipa::path(
    get,
    path = "/history",
    operation_id = "choresGetHistory",
    params(HistoryQuery),
    responses(
        (status = 200, description = "Stored rounds of the range", body = History),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 422, description = "Invalid range", body = Problem),
    ),
    tag = "chores"
)]
async fn history(
    ctx: InstanceCtx<Config>,
    ApiQuery(query): ApiQuery<HistoryQuery>,
) -> Result<ApiJson<History>, ApiError> {
    if query.to < query.from {
        return Err(flur_module_api::ValidationErrors::single("to", "out_of_range").into());
    }
    let rows = {
        let mut conn = ctx.tx().await?;
        store::history(
            &mut conn,
            ctx.instance_id(),
            query.from,
            query.to,
            HISTORY_LIMIT,
        )
        .await?
    };
    let items = rows
        .into_iter()
        .map(|row| HistoryItem {
            task_name: task_of(ctx.config(), &row.task_key)
                .map_or_else(|| row.task_key.clone(), |task| task.name.trim().to_owned()),
            task_key: row.task_key,
            resident_id: row.resident_id,
            period_start: row.period_start,
            last_day: row.period_end - chrono::Days::new(1),
            done_on: row.done_on,
            done_at: row.done_at,
        })
        .collect();
    Ok(ApiJson(History {
        today: ctx.today(),
        catch_up_days: u32::from(ctx.config().catch_up_days),
        items,
    }))
}

fn task_of<'a>(config: &'a Config, key: &str) -> Option<&'a Task> {
    config.tasks.iter().find(|task| task.key == key)
}

/// Display names of every resident of the tenant, also those who moved out (rule V4).
type Names = HashMap<ResidentId, String>;

/// Every resident of the tenant with their name, in rotation order (rule CH6).
async fn residents(ctx: &InstanceCtx<Config>) -> Result<(Vec<ResidentId>, Names), ApiError> {
    let list = ctx.residents().list().await?;
    let order = list.iter().map(|resident| resident.id).collect();
    let names = list
        .into_iter()
        .map(|resident| (resident.id, resident.display_name))
        .collect();
    Ok((order, names))
}

fn name_of(names: &Names, id: ResidentId) -> String {
    names.get(&id).cloned().unwrap_or_default()
}

fn view(ctx: &InstanceCtx<Config>, row: &Row, task: &Task, names: &Names) -> AssignmentView {
    let days = u32::from(ctx.config().catch_up_days);
    let today = ctx.today();
    let in_window = check_window(row.period_start, row.period_end, days, today).is_ok();
    AssignmentView {
        id: row.id,
        task_key: row.task_key.clone(),
        task_name: task.name.trim().to_owned(),
        description: task
            .description
            .clone()
            .filter(|text| !text.trim().is_empty()),
        resident_id: row.resident_id,
        resident_name: name_of(names, row.resident_id),
        status: status(row.period_end, days, row.done_on, today),
        done_on: row.done_on,
        can_complete: in_window && row.done_on.is_none(),
        can_reopen: in_window && row.done_on.is_some(),
    }
}

/// Golden cases of the domain, as seen through the API.
#[utoipa::path(
    get,
    path = "/overview",
    operation_id = "choresGetOverview",
    params(OverviewQuery),
    responses(
        (status = 200, description = "The current round and the earlier ones", body = Overview),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 422, description = "Invalid query", body = Problem),
    ),
    tag = "chores"
)]
async fn overview(
    ctx: InstanceCtx<Config>,
    ApiQuery(query): ApiQuery<OverviewQuery>,
) -> Result<ApiJson<Overview>, ApiError> {
    let config = ctx.config();
    let rhythm = Rhythm::new(config.start_weekday, config.length_days);
    let today = ctx.today();
    let offset = query.offset.unwrap_or(0).clamp(-MAX_OFFSET, MAX_OFFSET);
    let days = u32::from(config.catch_up_days);

    ensure_rounds(&ctx).await?;
    let stored = store::periods(&mut *ctx.tx().await?, ctx.instance_id(), today).await?;
    let (_, current) = rhythm.rounds_until(stored.first().copied(), today, 0);
    // Past rounds are the stored ones; future rounds follow the current one.
    let back = usize::try_from(-offset).unwrap_or(0);
    let ahead = rhythm.rounds_after(current, usize::try_from(offset).unwrap_or(0));
    let (round, has_previous) = match ahead.last() {
        Some(round) => (*round, true),
        None => rhythm.past_round(&stored, current, back),
    };
    let (order, names) = residents(&ctx).await?;
    let mut assignments: Vec<AssignmentView> = if offset > 0 {
        let planned = preview_round(&ctx, current, &ahead).await?;
        let mut views: Vec<(usize, AssignmentView)> = planned
            .iter()
            .filter_map(|item| {
                let position = config.tasks.iter().position(|t| t.key == item.task_key)?;
                let task = &config.tasks[position];
                Some((
                    position,
                    AssignmentView {
                        id: Uuid::nil(),
                        task_key: task.key.clone(),
                        task_name: task.name.trim().to_owned(),
                        description: task
                            .description
                            .clone()
                            .filter(|text| !text.trim().is_empty()),
                        resident_id: item.resident,
                        resident_name: name_of(&names, item.resident),
                        status: Status::Open,
                        done_on: None,
                        can_complete: false,
                        can_reopen: false,
                    },
                ))
            })
            .collect();
        views.sort_by_key(|(position, _)| *position);
        views.into_iter().map(|(_, view)| view).collect()
    } else {
        let mut rows: Vec<Row> = {
            let mut conn = ctx.tx().await?;
            store::list_round(&mut conn, ctx.instance_id(), round.start).await?
        };
        let order: HashMap<&str, usize> = config
            .tasks
            .iter()
            .enumerate()
            .map(|(position, task)| (task.key.as_str(), position))
            .collect();
        rows.retain(|row| order.contains_key(row.task_key.as_str()));
        rows.sort_by_key(|row| order[row.task_key.as_str()]);
        rows.iter()
            .filter_map(|row| {
                task_of(config, &row.task_key).map(|task| view(&ctx, row, task, &names))
            })
            .collect()
    };
    // Both branches are in plan order here.
    sort_by_rotation(&mut assignments, &order, |view| view.resident_id);
    // Past rounds do not say who rested: the flat and the plan may have changed since.
    let (free, skipped) = if offset < 0 || config.tasks.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        let active = ctx
            .residents()
            .active_on(round.start)
            .await?
            .into_iter()
            .map(|resident| resident.id)
            .collect();
        let handed: Vec<(&str, ResidentId)> = assignments
            .iter()
            .map(|view| (view.task_key.as_str(), view.resident_id))
            .collect();
        let rules = TaskRule::from_tasks(&config.tasks);
        let (free, skipped) = resting(&rules, &order, &active, &handed);
        (
            free.into_iter().map(|id| name_of(&names, id)).collect(),
            skipped
                .iter()
                .filter_map(|key| task_of(config, key))
                .map(|task| task.name.trim().to_owned())
                .collect(),
        )
    };

    Ok(ApiJson(Overview {
        today,
        catch_up_days: days,
        no_tasks: config.tasks.is_empty(),
        period: PeriodView {
            start: round.start,
            last_day: round.last_day(),
            catch_up_until: round.catch_up_until(days),
            current: offset == 0,
            planned: offset > 0,
            has_previous,
            assignments,
            free,
            skipped,
        },
    }))
}

async fn load(ctx: &InstanceCtx<Config>, id: Uuid) -> Result<(Row, Task), ApiError> {
    let row = {
        let mut conn = ctx.tx().await?;
        store::get(&mut conn, ctx.instance_id(), id).await?
    };
    let row = row.ok_or_else(ApiError::not_found)?;
    // A task that left the config is history only.
    let task = task_of(ctx.config(), &row.task_key)
        .cloned()
        .ok_or_else(ApiError::not_found)?;
    Ok((row, task))
}

/// Rules CH3 and CH4.
#[utoipa::path(
    post,
    path = "/assignments/{id}/complete",
    operation_id = "choresCompleteAssignment",
    params(("id" = Uuid, Path, description = "Assignment id")),
    responses(
        (status = 200, description = "The task, ticked off", body = AssignmentView),
        (status = 403, description = "The task belongs to another resident", body = Problem),
        (status = 404, description = "No such task", body = Problem),
        (status = 409, description = "chores_already_done, chores_not_started or chores_window_closed", body = Problem),
    ),
    tag = "chores"
)]
async fn complete(
    ctx: InstanceCtx<Config>,
    Path(id): Path<Uuid>,
) -> Result<ApiJson<AssignmentView>, ApiError> {
    let (row, task) = load(&ctx, id).await?;
    if row.done_on.is_some() {
        return Err(ChoresError::AlreadyDone.into());
    }
    check_window(
        row.period_start,
        row.period_end,
        u32::from(ctx.config().catch_up_days),
        ctx.today(),
    )
    .map_err(ChoresError::from)?;

    let changed = {
        let mut conn = ctx.tx().await?;
        store::complete(
            &mut conn,
            ctx.instance_id(),
            id,
            ctx.today(),
            ctx.clock().now(),
        )
        .await?
    };
    if !changed {
        return Err(ChoresError::AlreadyDone.into());
    }
    ctx.audit(
        "chores.assignment.completed",
        Some(id),
        Some(row.resident_id),
    )
    .await?;
    ctx.publish_data_changed();
    respond(&ctx, id, &task).await
}

/// Rule CH4.
#[utoipa::path(
    post,
    path = "/assignments/{id}/reopen",
    operation_id = "choresReopenAssignment",
    params(("id" = Uuid, Path, description = "Assignment id")),
    responses(
        (status = 200, description = "The task, open again", body = AssignmentView),
        (status = 403, description = "The task belongs to another resident", body = Problem),
        (status = 404, description = "No such task", body = Problem),
        (status = 409, description = "chores_not_done or chores_window_closed", body = Problem),
    ),
    tag = "chores"
)]
async fn reopen(
    ctx: InstanceCtx<Config>,
    Path(id): Path<Uuid>,
) -> Result<ApiJson<AssignmentView>, ApiError> {
    let (row, task) = load(&ctx, id).await?;
    if row.done_on.is_none() {
        return Err(ChoresError::NotDone.into());
    }
    check_window(
        row.period_start,
        row.period_end,
        u32::from(ctx.config().catch_up_days),
        ctx.today(),
    )
    .map_err(ChoresError::from)?;
    let changed = {
        let mut conn = ctx.tx().await?;
        store::reopen(&mut conn, ctx.instance_id(), id).await?
    };
    if !changed {
        return Err(ChoresError::NotDone.into());
    }
    ctx.audit(
        "chores.assignment.reopened",
        Some(id),
        Some(row.resident_id),
    )
    .await?;
    ctx.publish_data_changed();
    respond(&ctx, id, &task).await
}

async fn respond(
    ctx: &InstanceCtx<Config>,
    id: Uuid,
    task: &Task,
) -> Result<ApiJson<AssignmentView>, ApiError> {
    let row = {
        let mut conn = ctx.tx().await?;
        store::get(&mut conn, ctx.instance_id(), id).await?
    };
    let row = row.ok_or_else(ApiError::not_found)?;
    let (_, names) = residents(ctx).await?;
    Ok(ApiJson(view(ctx, &row, task, &names)))
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(overview, history, complete, reopen),
    components(schemas(Overview, PeriodView, AssignmentView, Status, History, HistoryItem))
)]
struct Doc;

/// OpenAPI description of the module's routes.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    <Doc as utoipa::OpenApi>::openapi()
}

#[cfg(test)]
mod tests {
    use flur_module_api::ModuleError;

    use super::*;

    #[test]
    fn error_codes_carry_the_module_prefix() {
        for error in [
            ChoresError::AlreadyDone,
            ChoresError::NotDone,
            ChoresError::NotStarted,
            ChoresError::WindowClosed,
        ] {
            error.assert_code_prefix();
            assert_eq!(error.status(), StatusCode::CONFLICT);
        }
    }

    #[test]
    fn window_errors_map_to_their_codes() {
        assert_eq!(
            ChoresError::from(WindowError::NotStarted).code(),
            "chores_not_started"
        );
        assert_eq!(
            ChoresError::from(WindowError::Closed).code(),
            "chores_window_closed"
        );
    }
}
