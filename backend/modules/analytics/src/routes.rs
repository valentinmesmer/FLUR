// SPDX-License-Identifier: MIT

//! HTTP surface of the analytics module (concept doc `module-analytics`).
//!
//! One read-only route. The data comes from the required modules through the core
//! ([`InstanceCtx::peer_get`]): their documented `GET /history` (chores) and `GET /entries`
//! (calendar). Nothing is stored; every request computes the report (AN1).

use axum::http::StatusCode;
use chrono::{Days, NaiveDate, Timelike};
use flur_module_api::{
    Action, ApiError, ApiJson, ApiQuery, InstanceCtx, ModuleError, ModuleRouter, ModuleRoutes,
    Problem, ResidentId,
};
use serde::{Deserialize, Serialize};

use crate::AnalyticsModule;
use crate::config::{Config, Period, Section};
use crate::domain::{self, Absence, Facts, Item};

/// The module types this module needs (`Module::REQUIRES`).
pub const REQUIRES: &[&str] = &["chores", "calendar"];

/// Earliest day a report looks at ("all time").
const EPOCH: NaiveDate = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
/// The calendar answers at most this many days per request (CA5).
const CALENDAR_WINDOW_DAYS: u64 = 366;

/// Errors of the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AnalyticsError {
    /// The tenant has no instance of a required module.
    #[error("the required module `{0}` has no instance")]
    RequirementMissing(&'static str),
}

impl ModuleError for AnalyticsError {
    const MODULE_TYPE: &'static str = "analytics";

    fn code(&self) -> &'static str {
        "analytics_requirement_missing"
    }

    fn status(&self) -> StatusCode {
        StatusCode::CONFLICT
    }

    fn meta(&self) -> Option<serde_json::Value> {
        let Self::RequirementMissing(module_type) = self;
        Some(serde_json::json!({ "module_type": module_type }))
    }
}

/// Answer of the chores module's `GET /history` (only what is used).
#[derive(Debug, Deserialize)]
struct ChoresHistory {
    catch_up_days: u32,
    items: Vec<ChoresItem>,
}

#[derive(Debug, Deserialize)]
struct ChoresItem {
    task_key: String,
    task_name: String,
    resident_id: ResidentId,
    period_start: NaiveDate,
    last_day: NaiveDate,
    done_on: Option<NaiveDate>,
    done_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Answer of the calendar module's `GET /entries` (only what is used).
#[derive(Debug, Deserialize)]
struct CalendarEntries {
    entries: Vec<CalendarEntry>,
}

#[derive(Debug, Deserialize)]
struct CalendarEntry {
    kind: String,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    resident_id: Option<ResidentId>,
}

/// Query of `GET /report`.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReportQuery {
    /// The period; the instance's `default_period` when left out.
    pub period: Option<Period>,
    /// Take absences into account in the evaluation per task (default `false`).
    pub absences: Option<bool>,
    /// Include residents who moved out in the evaluation per resident (default `false`).
    pub moved_out: Option<bool>,
}

/// One resident in the participation evaluation.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ParticipationRow {
    /// The resident.
    pub resident_id: ResidentId,
    /// Display name; empty for a resident that is no longer known.
    pub name: String,
    /// The resident has moved out (listed only when asked for).
    pub moved_out: bool,
    /// Tasks that count (round and catch-up window over, or done).
    pub assigned: u32,
    /// Of those, done.
    pub done: u32,
    /// Tasks' worth of days away, two decimals.
    pub absent: f64,
    /// Done divided by assigned minus absent, in percent (one decimal; can exceed 100);
    /// `null` when nothing could be done.
    pub quota: Option<f64>,
}

/// One task in the evaluation per task.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct TaskRow {
    /// Key of the task.
    pub task_key: String,
    /// Name of the task.
    pub name: String,
    /// Tasks that count.
    pub assigned: u32,
    /// Of those, done.
    pub done: u32,
    /// Tasks' worth of days away; `0` unless absences are considered.
    pub absent: f64,
    /// Quota in percent, `null` when nothing could be done.
    pub quota: Option<f64>,
}

/// Completions by hour of the day.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct HoursReport {
    /// Completions in the period.
    pub total: u32,
    /// 24 counts, index = hour 0–23 in the flat's time zone.
    pub counts: Vec<u32>,
}

/// Completions by day of the round.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DelayReport {
    /// Completions in the period.
    pub total: u32,
    /// Days of a round; the following days are the catch-up window.
    pub round_days: u32,
    /// Counts per day since the round began (index 0 = first day).
    pub counts: Vec<u32>,
}

/// Everything together, for the home-screen tile.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct Summary {
    /// Tasks that count in the period.
    pub assigned: u32,
    /// Of those, done.
    pub done: u32,
    /// Quota in percent, `null` when no task counts yet.
    pub quota: Option<f64>,
}

/// Response of `GET /report`. Evaluations that the instance does not show are `null`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct Report {
    /// Today in the flat's time zone.
    pub today: NaiveDate,
    /// The period of this report.
    pub period: Period,
    /// First day it covers.
    pub from: NaiveDate,
    /// Last day it covers (today).
    pub to: NaiveDate,
    /// The evaluations the instance shows, in order.
    pub sections: Vec<Section>,
    /// Whether the evaluation per task took absences into account.
    pub absences: bool,
    /// Whether the evaluation per resident lists residents who moved out.
    pub moved_out: bool,
    /// All tasks together, whichever evaluations are shown.
    pub summary: Summary,
    /// Per resident.
    pub participation: Option<Vec<ParticipationRow>>,
    /// Per task.
    pub tasks: Option<Vec<TaskRow>>,
    /// By hour.
    pub hours: Option<HoursReport>,
    /// By day of the round.
    pub delay: Option<DelayReport>,
}

/// Routes mounted under an instance.
#[must_use]
pub fn instance_routes() -> ModuleRoutes<AnalyticsModule> {
    ModuleRouter::<AnalyticsModule>::new()
        .get("/report", Action::Read, report)
        .build()
}

fn percent(quota: Option<f64>) -> Option<f64> {
    quota.map(|q| (q * 1000.0).round() / 10.0)
}

fn two_decimals(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

async fn require(ctx: &InstanceCtx<Config>) -> Result<(), ApiError> {
    for module_type in REQUIRES {
        if !ctx.peer_exists(module_type).await? {
            return Err(AnalyticsError::RequirementMissing(module_type).into());
        }
    }
    Ok(())
}

async fn absences_between(
    ctx: &InstanceCtx<Config>,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<Absence>, ApiError> {
    let mut out = Vec::new();
    let mut start = from;
    while start <= to {
        let end = (start + Days::new(CALENDAR_WINDOW_DAYS - 1)).min(to);
        let path = format!("/entries?from={start}&to={end}");
        let entries: CalendarEntries = ctx
            .peer_get("calendar", &path)
            .await?
            .ok_or(AnalyticsError::RequirementMissing("calendar"))?;
        out.extend(entries.entries.into_iter().filter_map(|entry| {
            (entry.kind == "absence").then_some(())?;
            Some(Absence {
                resident: entry.resident_id?,
                from: entry.starts_on,
                to: entry.ends_on,
            })
        }));
        start = end + Days::new(1);
    }
    Ok(out)
}

/// Rules AN1–AN7.
#[utoipa::path(
    get,
    path = "/report",
    operation_id = "analyticsGetReport",
    params(ReportQuery),
    responses(
        (status = 200, description = "The evaluations, computed now", body = Report),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 409, description = "analytics_requirement_missing", body = Problem),
        (status = 422, description = "Invalid query", body = Problem),
    ),
    tag = "analytics"
)]
async fn report(
    ctx: InstanceCtx<Config>,
    ApiQuery(query): ApiQuery<ReportQuery>,
) -> Result<ApiJson<Report>, ApiError> {
    let config = ctx.config();
    let period = query.period.unwrap_or(config.default_period);
    let consider_absences = query.absences.unwrap_or(false);
    let with_moved_out = query.moved_out.unwrap_or(false);
    let today = ctx.today();
    require(&ctx).await?;

    let residents = ctx.residents().list().await?;
    let names: std::collections::HashMap<ResidentId, String> = residents
        .iter()
        .map(|r| (r.id, r.display_name.clone()))
        .collect();
    // Rule V5: present is what the core says about today; everybody else (moved out, not moved
    // in yet, unknown) is "moved out" here.
    let present: std::collections::HashSet<ResidentId> = ctx
        .residents()
        .active_on(today)
        .await?
        .into_iter()
        .map(|r| r.id)
        .collect();
    let moved_out = |id: &ResidentId| !present.contains(id);
    let latest_move_in = residents
        .iter()
        .map(|r| r.entry_date)
        .filter(|date| *date <= today)
        .max();

    // The first recorded round bounds "all time" and "since the last move-in" without move-ins.
    let requested_from = domain::range(period, today, latest_move_in, Some(EPOCH)).0;
    let path = format!("/history?from={requested_from}&to={today}");
    let history: ChoresHistory = ctx
        .peer_get("chores", &path)
        .await?
        .ok_or(AnalyticsError::RequirementMissing("chores"))?;

    let tz = ctx.time_zone().tz();
    let items: Vec<Item> = history
        .items
        .into_iter()
        .map(|item| Item {
            task_key: item.task_key,
            task_name: item.task_name,
            resident: item.resident_id,
            start: item.period_start,
            last_day: item.last_day,
            done_on: item.done_on,
            done_hour: item
                .done_at
                .and_then(|at| u8::try_from(at.with_timezone(&tz).hour()).ok()),
        })
        .collect();
    let earliest = items.first().map(|item| item.start);
    let (from, to) = domain::range(period, today, latest_move_in, earliest);

    let sections = config.sections.clone();
    let wants = |section| sections.contains(&section);
    let needs_absences =
        wants(Section::Participation) || (wants(Section::Tasks) && consider_absences);
    let absences = if needs_absences && !items.is_empty() {
        absences_between(&ctx, from, to).await?
    } else {
        Vec::new()
    };

    let facts = Facts {
        today,
        catch_up_days: history.catch_up_days,
        items: &items,
        absences: &absences,
    };
    let done_items = || items.iter().filter(|item| item.done_on.is_some()).count();
    let total = u32::try_from(done_items()).unwrap_or(u32::MAX);

    Ok(ApiJson(Report {
        today,
        period,
        from,
        to,
        absences: consider_absences,
        moved_out: with_moved_out,
        summary: {
            let all = domain::overall(&facts);
            Summary {
                assigned: all.assigned,
                done: all.done,
                quota: percent(all.quota()),
            }
        },
        participation: wants(Section::Participation).then(|| {
            domain::participation(&facts)
                .into_iter()
                .filter(|(resident, _)| with_moved_out || !moved_out(resident))
                .map(|(resident, tally)| ParticipationRow {
                    resident_id: resident,
                    name: names.get(&resident).cloned().unwrap_or_default(),
                    moved_out: moved_out(&resident),
                    assigned: tally.assigned,
                    done: tally.done,
                    absent: two_decimals(tally.absent),
                    quota: percent(tally.quota()),
                })
                .collect()
        }),
        tasks: wants(Section::Tasks).then(|| {
            domain::tasks(&facts, consider_absences)
                .into_iter()
                .map(|(task_key, name, tally)| TaskRow {
                    task_key,
                    name,
                    assigned: tally.assigned,
                    done: tally.done,
                    absent: two_decimals(tally.absent),
                    quota: percent(tally.quota()),
                })
                .collect()
        }),
        hours: wants(Section::Hours).then(|| HoursReport {
            total,
            counts: domain::hours(&items).to_vec(),
        }),
        delay: wants(Section::Delay).then(|| {
            let (round_days, counts) = domain::delay(&items, history.catch_up_days);
            DelayReport {
                total,
                round_days,
                counts,
            }
        }),
        sections,
    }))
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(report),
    components(schemas(
        Report,
        ParticipationRow,
        TaskRow,
        HoursReport,
        DelayReport,
        Period,
        Section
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
    fn error_code_carries_the_module_prefix() {
        let error = AnalyticsError::RequirementMissing("chores");
        error.assert_code_prefix();
        assert_eq!(error.status(), StatusCode::CONFLICT);
        assert_eq!(error.meta().unwrap()["module_type"], "chores");
    }
}
