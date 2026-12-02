// SPDX-License-Identifier: MIT

//! Rounds are handed out when they are first read (rule CH9): the plan of a round is stored, so
//! later changes of the config or the flat do not rewrite the past.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use flur_module_api::{ApiError, InstanceCtx, ResidentId};

use crate::config::Config;
use crate::domain::{Planned, Rhythm, Roster, Round, Span, TaskRule, plan_round, turn_of};
use crate::store;

/// How many missed rounds are filled in after a long pause. Older ones stay empty.
pub const MAX_BACKFILL: usize = 12;

/// Per task, the round it was handed out in last (its first day) up to `up_to`, and to whom.
async fn handed_out(
    ctx: &InstanceCtx<Config>,
    up_to: NaiveDate,
) -> Result<HashMap<String, (NaiveDate, ResidentId)>, ApiError> {
    Ok(
        store::latest_per_task(&mut *ctx.tx().await?, ctx.instance_id(), up_to)
            .await?
            .into_iter()
            .map(|(key, start, resident)| (key, (start, resident)))
            .collect(),
    )
}

/// Makes sure the current round (and the rounds since the last one that was read) are handed out.
/// A running round keeps its stored dates, whatever the rhythm is now (rule CH9).
///
/// Idempotent and safe under concurrency: the unique key `(instance, task, round)` decides.
/// Never holds the transaction while it asks the residents service, which uses the same transaction.
///
/// # Errors
/// Database errors and errors of the residents service.
pub async fn ensure_rounds(ctx: &InstanceCtx<Config>) -> Result<(), ApiError> {
    let config = ctx.config();
    let rhythm = Rhythm::new(config.start_weekday, config.length_days);
    let today = ctx.today();
    let rules = TaskRule::from_tasks(&config.tasks);
    let instance = ctx.instance_id();

    let mut stored = store::periods(&mut *ctx.tx().await?, instance, today).await?;
    // A plan that never had tasks keeps no rounds, so its rhythm applies at once.
    if config.tasks.is_empty() && stored.is_empty() {
        return Ok(());
    }
    let (mut rounds, current) = rhythm.rounds_until(stored.first().copied(), today, MAX_BACKFILL);
    rounds.push(current);
    let per_person = usize::from(config.tasks_per_person.max(1));

    let all: Vec<ResidentId> = ctx
        .residents()
        .list()
        .await?
        .into_iter()
        .map(|resident| resident.id)
        .collect();

    for round in rounds {
        let active: HashSet<ResidentId> = ctx
            .residents()
            .active_on(round.start)
            .await?
            .into_iter()
            .map(|resident| resident.id)
            .collect();
        let latest = round.latest_for(&handed_out(ctx, round.start).await?);

        let planned = plan_round(
            &rules,
            round.index,
            turn_of(&stored, round.start),
            &Roster {
                all: &all,
                active: &active,
                latest: &latest,
            },
            per_person,
        );
        if !stored.iter().any(|span| span.start == round.start) {
            stored.push(Span {
                start: round.start,
                end: round.end,
            });
        }
        let mut conn = ctx.tx().await?;
        store::insert_round(&mut conn, ctx.tenant_id(), instance, &round).await?;
        for item in &planned {
            store::insert(&mut conn, ctx.tenant_id(), instance, &round, item).await?;
        }
    }
    Ok(())
}

/// The hand-out of the last of the rounds `ahead` of `current`, computed from the stored rounds
/// and never stored (rule CH12). The current round must already be materialized
/// ([`ensure_rounds`]).
///
/// # Errors
/// Database errors and errors of the residents service.
pub async fn preview_round(
    ctx: &InstanceCtx<Config>,
    current: Round,
    ahead: &[Round],
) -> Result<Vec<Planned>, ApiError> {
    let config = ctx.config();
    if config.tasks.is_empty() {
        return Ok(Vec::new());
    }
    let rules = TaskRule::from_tasks(&config.tasks);
    let per_person = usize::from(config.tasks_per_person.max(1));

    let mut handed = handed_out(ctx, current.start).await?;
    let stored = store::periods(&mut *ctx.tx().await?, ctx.instance_id(), current.start).await?;
    let turn = turn_of(&stored, current.start);
    let all: Vec<ResidentId> = ctx
        .residents()
        .list()
        .await?
        .into_iter()
        .map(|resident| resident.id)
        .collect();

    let mut planned = Vec::new();
    for (turn, round) in (turn + 1..).zip(ahead) {
        let active: HashSet<ResidentId> = ctx
            .residents()
            .active_on(round.start)
            .await?
            .into_iter()
            .map(|resident| resident.id)
            .collect();
        planned = plan_round(
            &rules,
            round.index,
            turn,
            &Roster {
                all: &all,
                active: &active,
                latest: &round.latest_for(&handed),
            },
            per_person,
        );
        for item in &planned {
            handed.insert(item.task_key.clone(), (round.start, item.resident));
        }
    }
    Ok(planned)
}
