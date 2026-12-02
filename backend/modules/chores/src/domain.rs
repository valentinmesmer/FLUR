// SPDX-License-Identifier: MIT

//! Pure domain logic of the cleaning plan: rounds, catch-up and the hand-out of tasks
//! (concept doc `module-chores`). No IO; "today" and the roster come in as arguments.

use std::collections::{HashMap, HashSet, VecDeque};

use chrono::{Days, NaiveDate};
use flur_module_api::ResidentId;
use serde::Serialize;

use crate::config::{Task, Weekday};

/// Rounds are counted from this Monday (2026-01-05).
const EPOCH_MONDAY: NaiveDate = match NaiveDate::from_ymd_opt(2026, 1, 5) {
    Some(date) => date,
    None => panic!("valid date"),
};

/// One round: `[start, end)`. `end` is the first day of the next round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Round {
    /// Number of the round counted from the anchor; negative before it.
    pub index: i64,
    /// First day.
    pub start: NaiveDate,
    /// First day of the next round (exclusive end).
    pub end: NaiveDate,
}

impl Round {
    /// The last day of the round.
    #[must_use]
    pub fn last_day(&self) -> NaiveDate {
        self.end - Days::new(1)
    }

    /// The last day on which the round's tasks can still be done, `None` without catch-up.
    #[must_use]
    pub fn catch_up_until(&self, catch_up_days: u32) -> Option<NaiveDate> {
        (catch_up_days > 0).then(|| self.end + Days::new(u64::from(catch_up_days) - 1))
    }

    /// How many rounds lie between a task handed out in the round that started on `handed` and
    /// this one (rule CH5): `0` for this round itself, otherwise the days between the two starts
    /// in rounds of this round's length, rounded, and at least `1`. Measured with the round's own
    /// dates, a running round is not touched by a change of the rhythm, and the day `handed` need
    /// not lie on the current grid.
    #[must_use]
    pub fn rounds_since(&self, handed: NaiveDate) -> i64 {
        let days = self.start.signed_duration_since(handed).num_days();
        let length = self.end.signed_duration_since(self.start).num_days().max(1);
        if days <= 0 {
            0
        } else {
            ((days + length / 2) / length).max(1)
        }
    }

    /// The last hand-out of every task as [`plan_round`] needs it for this round: from the day
    /// it was handed out to a round number relative to this one.
    #[must_use]
    pub fn latest_for(
        &self,
        handed: &HashMap<String, (NaiveDate, ResidentId)>,
    ) -> HashMap<String, (i64, ResidentId)> {
        handed
            .iter()
            .map(|(key, (day, resident))| {
                let index = self.index - self.rounds_since(*day);
                (key.clone(), (index, *resident))
            })
            .collect()
    }
}

/// The dates of a stored round: `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// First day.
    pub start: NaiveDate,
    /// First day after the round (exclusive end).
    pub end: NaiveDate,
}

/// The rhythm of the plan: where rounds start and how long they are (rule CH1). It describes the
/// rounds still to come; rounds that are stored keep their own dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rhythm {
    anchor: NaiveDate,
    length: i64,
}

impl Rhythm {
    /// The rhythm of rounds. The anchor is the first `start_weekday` on or after
    /// 2026-01-05, so rounds of whole weeks always start on the chosen weekday.
    #[must_use]
    pub fn new(start_weekday: Weekday, length_days: u8) -> Self {
        let anchor =
            EPOCH_MONDAY + Days::new(u64::from(start_weekday.to_chrono().num_days_from_monday()));
        Self {
            anchor,
            length: i64::from(length_days.max(1)),
        }
    }

    /// The round with number `index`.
    #[must_use]
    pub fn round(&self, index: i64) -> Round {
        let start = self.anchor + chrono::Duration::days(index * self.length);
        Round {
            index,
            start,
            end: start + chrono::Duration::days(self.length),
        }
    }

    /// The round that contains `date` (rule T3: day arithmetic on dates only).
    #[must_use]
    pub fn round_of(&self, date: NaiveDate) -> Round {
        let days = date.signed_duration_since(self.anchor).num_days();
        self.round(days.div_euclid(self.length))
    }

    /// The stored round `span`, with the number of the grid round its first day lies in.
    #[must_use]
    pub fn stored(&self, span: Span) -> Round {
        Round {
            index: self.round_of(span.start).index,
            start: span.start,
            end: span.end,
        }
    }

    /// The round that follows a round ending before `from` (rule CH1): it ends at the next grid
    /// boundary, one round length later if less than half a round (rounded up) would be left.
    /// With `from` on a boundary this is the grid round itself.
    #[must_use]
    pub fn next_round(&self, from: NaiveDate) -> Round {
        let grid = self.round_of(from);
        let mut end = grid.end;
        if end.signed_duration_since(from).num_days() < (self.length + 1) / 2 {
            end += chrono::Duration::days(self.length);
        }
        Round {
            index: grid.index,
            start: from,
            end,
        }
    }

    /// The round that contains `today` and the rounds missed before it, oldest first and at most
    /// `max_missed`. `latest` is the stored round with the latest start up to today: it is the
    /// current one while it runs, otherwise the rounds follow its end without gaps. Without any
    /// stored round the current one is the grid round.
    #[must_use]
    pub fn rounds_until(
        &self,
        latest: Option<Span>,
        today: NaiveDate,
        max_missed: usize,
    ) -> (Vec<Round>, Round) {
        let Some(latest) = latest else {
            return (Vec::new(), self.round_of(today));
        };
        if today < latest.end {
            return (Vec::new(), self.stored(latest));
        }
        let mut missed = VecDeque::new();
        let mut round = self.next_round(latest.end);
        while round.end <= today {
            missed.push_back(round);
            if missed.len() > max_missed {
                missed.pop_front();
            }
            round = self.next_round(round.end);
        }
        (missed.into(), round)
    }

    /// The `count` rounds after `current`, nearest first.
    #[must_use]
    pub fn rounds_after(&self, current: Round, count: usize) -> Vec<Round> {
        std::iter::successors(Some(current), |round| Some(self.next_round(round.end)))
            .skip(1)
            .take(count)
            .collect()
    }

    /// The round `back` stored rounds before `current` and whether an older stored one exists
    /// (rule CH12). `stored` holds all stored rounds, latest first; `back = 0` is `current`.
    /// Beyond the oldest one the answer is a grid-length round right before it.
    #[must_use]
    pub fn past_round(&self, stored: &[Span], current: Round, back: usize) -> (Round, bool) {
        let mut earlier = stored.iter().filter(|span| span.start < current.start);
        let Some(skip) = back.checked_sub(1) else {
            return (current, earlier.next().is_some());
        };
        if let Some(span) = earlier.clone().nth(skip) {
            return (self.stored(*span), earlier.nth(back).is_some());
        }
        let oldest = earlier.next_back().map_or(current.start, |span| span.start);
        let start = oldest - chrono::Duration::days(self.length);
        let empty = Span { start, end: oldest };
        (self.stored(empty), false)
    }
}

/// Where a task stands (rule CH3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Not done, the round runs.
    Open,
    /// Not done, the round is over, but the task can still be done.
    CatchUp,
    /// Not done and too late.
    Missed,
    /// Done within the round.
    Done,
    /// Done after the round, within the catch-up window.
    DoneLate,
}

/// The status of a task from the end of its round, the catch-up window, the completion day and today.
#[must_use]
pub fn status(
    end: NaiveDate,
    catch_up_days: u32,
    done_on: Option<NaiveDate>,
    today: NaiveDate,
) -> Status {
    match done_on {
        Some(day) if day < end => Status::Done,
        Some(_) => Status::DoneLate,
        None if today < end => Status::Open,
        None if today < end + Days::new(u64::from(catch_up_days)) => Status::CatchUp,
        None => Status::Missed,
    }
}

/// Why a task cannot be ticked off or reopened right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowError {
    /// The round has not started.
    NotStarted,
    /// The round and its catch-up window are over.
    Closed,
}

/// Whether a task of the round `[start, end)` can be done (or reopened) on `today` (rules CH3, CH4).
///
/// # Errors
/// [`WindowError::NotStarted`] before the round, [`WindowError::Closed`] after the catch-up window.
pub fn check_window(
    start: NaiveDate,
    end: NaiveDate,
    catch_up_days: u32,
    today: NaiveDate,
) -> Result<(), WindowError> {
    if today < start {
        Err(WindowError::NotStarted)
    } else if today >= end + Days::new(u64::from(catch_up_days)) {
        Err(WindowError::Closed)
    } else {
        Ok(())
    }
}

/// A task as the hand-out sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRule {
    /// Task key.
    pub key: String,
    /// Due every n-th round.
    pub every_periods: i64,
    /// Position in the plan; where a rare task starts (rule CH7).
    pub ordinal: usize,
}

impl TaskRule {
    /// The rules of all tasks of the plan, in plan order.
    #[must_use]
    pub fn from_tasks(tasks: &[Task]) -> Vec<Self> {
        tasks
            .iter()
            .enumerate()
            .map(|(ordinal, task)| Self {
                key: task.key.clone(),
                every_periods: i64::from(task.every_periods.max(1)),
                ordinal,
            })
            .collect()
    }

    /// Whether the task is part of the wheel (rule CH6): it is due in every round.
    fn every_round(&self) -> bool {
        self.every_periods <= 1
    }
}

/// One task handed to one person in a round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// Task key.
    pub task_key: String,
    /// The resident who has to do it.
    pub resident: ResidentId,
}

/// Everything the hand-out needs to know about the flat and the past.
pub struct Roster<'a> {
    /// All residents ever, in rotation order (`entry_date`, `id`), also those who moved out.
    pub all: &'a [ResidentId],
    /// The residents living in the flat when the round starts.
    pub active: &'a HashSet<ResidentId>,
    /// Per task: the latest round (index) it was handed out in, and to whom.
    pub latest: &'a HashMap<String, (i64, ResidentId)>,
}

fn position(order: &[ResidentId], resident: ResidentId) -> Option<usize> {
    order.iter().position(|candidate| *candidate == resident)
}

/// How far the wheel has turned in the round starting on `start`: the number of stored rounds
/// before it (rule CH6). Unlike the grid index it grows by one per round whatever the rhythm does.
#[must_use]
pub fn turn_of(stored: &[Span], start: NaiveDate) -> usize {
    stored.iter().filter(|span| span.start < start).count()
}

/// Hands out the tasks of the round with number `index`, the `turn`-th of the plan
/// (rules CH5–CH8). The result depends only on the arguments.
///
/// * `tasks` – the plan in plan order; tasks that are not due, or already handed out in this
///   round, are skipped;
/// * `per_person` – how many tasks of the wheel one person gets per round at most.
#[must_use]
pub fn plan_round(
    tasks: &[TaskRule],
    index: i64,
    turn: usize,
    roster: &Roster<'_>,
    per_person: usize,
) -> Vec<Planned> {
    let home: Vec<ResidentId> = roster
        .all
        .iter()
        .copied()
        .filter(|resident| roster.active.contains(resident))
        .collect();
    if home.is_empty() {
        return Vec::new();
    }
    let handed_now = |task: &TaskRule| {
        roster
            .latest
            .get(&task.key)
            .filter(|(last, _)| *last == index)
            .map(|(_, holder)| *holder)
    };

    // The wheel: one seat per task or per place, whichever there are more of. Seats beyond the
    // places mean the task sits out, seats without a task mean somebody has a round off.
    let wheel: Vec<&TaskRule> = tasks.iter().filter(|task| task.every_round()).collect();
    let places = home.len() * per_person;
    let seats = wheel.len().max(places);
    let mut load: HashMap<ResidentId, usize> = HashMap::new();
    for holder in wheel.iter().filter_map(|task| handed_now(task)) {
        *load.entry(holder).or_default() += 1;
    }

    let mut planned = Vec::new();
    for task in tasks.iter().filter(|task| handed_now(task).is_none()) {
        let resident = if let Some(spoke) = wheel.iter().position(|t| t.key == task.key) {
            let seat = (spoke + turn) % seats;
            let resident = home[seat % home.len()];
            let taken = load.entry(resident).or_default();
            if seat >= places || *taken >= per_person {
                continue;
            }
            *taken += 1;
            resident
        } else {
            match next_holder(task, index, roster) {
                Some(resident) => resident,
                None => continue,
            }
        };
        planned.push(Planned {
            task_key: task.key.clone(),
            resident,
        });
    }
    planned
}

/// Who gets a rare task, if it is due (rules CH5, CH7): the first person living in the flat after
/// its last holder in rotation order; a new task starts at its position in the plan.
fn next_holder(task: &TaskRule, index: i64, roster: &Roster<'_>) -> Option<ResidentId> {
    let latest = roster.latest.get(&task.key);
    if latest.is_some_and(|(last, _)| last + task.every_periods > index) {
        return None;
    }
    let order = roster.all;
    let cursor = latest
        .and_then(|(_, holder)| position(order, *holder))
        .map_or(task.ordinal, |last| last + 1);
    (0..order.len())
        .map(|step| order[(cursor + step) % order.len()])
        .find(|resident| roster.active.contains(resident))
}

/// Who and what rests in a round (rule CH12): the people living in the flat without a task, in
/// rotation order, and the keys of the tasks of the wheel nobody has, in plan order. `handed`
/// holds the task key and holder of every assignment of the round.
#[must_use]
pub fn resting(
    tasks: &[TaskRule],
    order: &[ResidentId],
    active: &HashSet<ResidentId>,
    handed: &[(&str, ResidentId)],
) -> (Vec<ResidentId>, Vec<String>) {
    let free = order
        .iter()
        .copied()
        .filter(|who| active.contains(who) && !handed.iter().any(|(_, holder)| holder == who))
        .collect();
    let skipped = tasks
        .iter()
        .filter(|task| task.every_round() && !handed.iter().any(|(key, _)| *key == task.key))
        .map(|task| task.key.clone())
        .collect();
    (free, skipped)
}

/// Orders the entries of a round as they are listed (rule CH12): by their holder's place in the
/// rotation order `order`, so everybody keeps their place from round to round. The sort is stable:
/// entries of one person stay as they came in (plan order). Unknown holders go last.
pub fn sort_by_rotation<T>(
    entries: &mut [T],
    order: &[ResidentId],
    holder: impl Fn(&T) -> ResidentId,
) {
    entries.sort_by_key(|entry| position(order, holder(entry)).unwrap_or(order.len()));
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::config::Weekday;
    use rstest::rstest;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn resident(n: u128) -> ResidentId {
        ResidentId::from_uuid(Uuid::from_u128(n))
    }

    // ---- rounds (CH1) -------------------------------------------------------------------

    /// CG1: Wednesday to Wednesday.
    #[test]
    fn cg1_rounds_start_on_the_chosen_weekday() {
        let rhythm = Rhythm::new(Weekday::Wednesday, 7);
        // Friday 2026-11-20 lies in the round that started on Wednesday 2026-11-18.
        let round = rhythm.round_of(date(2026, 11, 20));
        assert_eq!(round.start, date(2026, 11, 18));
        assert_eq!(round.end, date(2026, 11, 25));
        assert_eq!(round.last_day(), date(2026, 11, 24));
    }

    #[rstest]
    #[case(Weekday::Monday, date(2026, 11, 16))]
    #[case(Weekday::Tuesday, date(2026, 11, 17))]
    #[case(Weekday::Wednesday, date(2026, 11, 18))]
    #[case(Weekday::Thursday, date(2026, 11, 19))]
    #[case(Weekday::Friday, date(2026, 11, 20))]
    #[case(Weekday::Saturday, date(2026, 11, 14))]
    #[case(Weekday::Sunday, date(2026, 11, 15))]
    fn weekly_rounds_start_on_every_weekday(#[case] weekday: Weekday, #[case] start: NaiveDate) {
        let rhythm = Rhythm::new(weekday, 7);
        assert_eq!(rhythm.round_of(date(2026, 11, 20)).start, start);
    }

    /// The first day of a round belongs to it, the day before to the previous one.
    #[test]
    fn round_boundaries() {
        let rhythm = Rhythm::new(Weekday::Monday, 7);
        assert_eq!(
            rhythm.round_of(date(2026, 11, 23)).start,
            date(2026, 11, 23)
        );
        assert_eq!(
            rhythm.round_of(date(2026, 11, 22)).start,
            date(2026, 11, 16)
        );
    }

    /// CG2: a round of 14 days and one of 10 days.
    #[rstest]
    #[case(14, date(2026, 11, 20), date(2026, 11, 9), date(2026, 11, 23))]
    #[case(1, date(2026, 11, 20), date(2026, 11, 20), date(2026, 11, 21))]
    fn cg2_rounds_of_other_lengths(
        #[case] length: u8,
        #[case] today: NaiveDate,
        #[case] start: NaiveDate,
        #[case] end: NaiveDate,
    ) {
        let rhythm = Rhythm::new(Weekday::Monday, length);
        let round = rhythm.round_of(today);
        assert_eq!((round.start, round.end), (start, end));
    }

    #[test]
    fn rounds_follow_each_other_without_gaps_also_before_the_anchor() {
        let rhythm = Rhythm::new(Weekday::Thursday, 10);
        for index in -5..5 {
            assert_eq!(rhythm.round(index).end, rhythm.round(index + 1).start);
        }
        let before = rhythm.round_of(date(2025, 6, 1));
        assert!(before.index < 0);
        assert!(before.start <= date(2025, 6, 1) && date(2025, 6, 1) < before.end);
    }

    // ---- catch-up (CH3, CH4) ------------------------------------------------------------

    fn week() -> Round {
        Rhythm::new(Weekday::Wednesday, 7).round_of(date(2026, 11, 20))
    }

    /// CG3: status over time with two days of catch-up (round Wed 18.11. – Tue 24.11.).
    #[rstest]
    #[case(date(2026, 11, 18), None, Status::Open)]
    #[case(date(2026, 11, 24), None, Status::Open)]
    #[case(date(2026, 11, 25), None, Status::CatchUp)]
    #[case(date(2026, 11, 26), None, Status::CatchUp)]
    #[case(date(2026, 11, 27), None, Status::Missed)]
    #[case(date(2026, 11, 22), Some(date(2026, 11, 21)), Status::Done)]
    #[case(date(2026, 11, 26), Some(date(2026, 11, 25)), Status::DoneLate)]
    fn cg3_status_with_catch_up(
        #[case] today: NaiveDate,
        #[case] done_on: Option<NaiveDate>,
        #[case] expected: Status,
    ) {
        assert_eq!(status(week().end, 2, done_on, today), expected);
    }

    /// CG4: without catch-up the first day after the round is already too late.
    #[test]
    fn cg4_no_catch_up_means_missed_right_after_the_round() {
        assert_eq!(
            status(week().end, 0, None, date(2026, 11, 24)),
            Status::Open
        );
        assert_eq!(
            status(week().end, 0, None, date(2026, 11, 25)),
            Status::Missed
        );
        assert_eq!(week().catch_up_until(0), None);
        assert_eq!(week().catch_up_until(2), Some(date(2026, 11, 26)));
    }

    #[rstest]
    #[case(date(2026, 11, 17), Err(WindowError::NotStarted))]
    #[case(date(2026, 11, 18), Ok(()))]
    #[case(date(2026, 11, 26), Ok(()))]
    #[case(date(2026, 11, 27), Err(WindowError::Closed))]
    fn the_window_is_the_round_plus_catch_up(
        #[case] today: NaiveDate,
        #[case] expected: Result<(), WindowError>,
    ) {
        let round = week();
        assert_eq!(check_window(round.start, round.end, 2, today), expected);
    }

    // ---- hand-out (CH5–CH8) -------------------------------------------------------------

    fn rule(key: &str, ordinal: usize) -> TaskRule {
        TaskRule {
            key: key.to_owned(),
            every_periods: 1,
            ordinal,
        }
    }

    fn every(key: &str, ordinal: usize, n: i64) -> TaskRule {
        TaskRule {
            every_periods: n,
            ..rule(key, ordinal)
        }
    }

    /// `(task, resident)` pairs of a plan, with residents as plain numbers.
    fn pairs(planned: &[Planned]) -> Vec<(String, u128)> {
        planned
            .iter()
            .map(|p| (p.task_key.clone(), p.resident.as_uuid().as_u128()))
            .collect()
    }

    fn pair(task: &str, who: u128) -> (String, u128) {
        (task.to_owned(), who)
    }

    struct Flat {
        all: Vec<ResidentId>,
        active: HashSet<ResidentId>,
        latest: HashMap<String, (i64, ResidentId)>,
        per_person: usize,
    }

    impl Flat {
        fn new(all: &[u128], active: &[u128]) -> Self {
            Self {
                all: all.iter().copied().map(resident).collect(),
                active: active.iter().copied().map(resident).collect(),
                latest: HashMap::new(),
                per_person: 1,
            }
        }

        /// Plans round `index` of a plan whose rounds are numbered from 0.
        fn plan(&self, tasks: &[TaskRule], index: i64) -> Vec<Planned> {
            plan_round(
                tasks,
                index,
                usize::try_from(index).unwrap(),
                &Roster {
                    all: &self.all,
                    active: &self.active,
                    latest: &self.latest,
                },
                self.per_person,
            )
        }

        /// Plans a round and remembers it as the latest one of each task.
        fn advance(&mut self, tasks: &[TaskRule], index: i64) -> Vec<Planned> {
            let planned = self.plan(tasks, index);
            for p in &planned {
                self.latest.insert(p.task_key.clone(), (index, p.resident));
            }
            planned
        }
    }

    /// CG5: three tasks, three residents: everybody has one task, and every round all tasks move on.
    #[test]
    fn cg5_tasks_rotate_through_the_flat() {
        let tasks = [rule("kitchen", 0), rule("bath", 1), rule("trash", 2)];
        let mut flat = Flat::new(&[1, 2, 3], &[1, 2, 3]);
        assert_eq!(
            pairs(&flat.advance(&tasks, 0)),
            [pair("kitchen", 1), pair("bath", 2), pair("trash", 3)]
        );
        assert_eq!(
            pairs(&flat.advance(&tasks, 1)),
            [pair("kitchen", 2), pair("bath", 3), pair("trash", 1)]
        );
        assert_eq!(
            pairs(&flat.advance(&tasks, 2)),
            [pair("kitchen", 3), pair("bath", 1), pair("trash", 2)]
        );
    }

    /// CG6: with two tasks per person everybody gets two, spread evenly.
    #[test]
    fn cg6_several_tasks_per_person() {
        let tasks = [rule("a", 0), rule("b", 1), rule("c", 2), rule("d", 3)];
        let mut flat = Flat::new(&[1, 2], &[1, 2]);
        flat.per_person = 2;
        assert_eq!(
            pairs(&flat.advance(&tasks, 0)),
            [pair("a", 1), pair("b", 2), pair("c", 1), pair("d", 2)]
        );
        // Round 1: everything moves on to the other person.
        assert_eq!(
            pairs(&flat.advance(&tasks, 1)),
            [pair("a", 2), pair("b", 1), pair("c", 2), pair("d", 1)]
        );
    }

    /// CG7: a resident moves out: the wheel has one seat less, nobody gets two tasks.
    #[test]
    fn cg7_move_out_keeps_the_hand_out_fair() {
        let tasks = [rule("kitchen", 0), rule("bath", 1), rule("trash", 2)];
        let mut flat = Flat::new(&[1, 2, 3, 4], &[1, 2, 3, 4]);
        flat.advance(&tasks, 0); // kitchen 1, bath 2, trash 3
        flat.active.remove(&resident(2));
        assert_eq!(
            pairs(&flat.advance(&tasks, 1)),
            [pair("kitchen", 3), pair("bath", 4), pair("trash", 1)]
        );
    }

    /// CG8: more tasks than places: tasks take turns sitting out.
    #[test]
    fn cg8_surplus_tasks_take_turns_sitting_out() {
        let tasks = [rule("a", 0), rule("b", 1), rule("c", 2)];
        let mut flat = Flat::new(&[1, 2], &[1, 2]);
        assert_eq!(
            pairs(&flat.advance(&tasks, 0)),
            [pair("a", 1), pair("b", 2)]
        );
        assert_eq!(
            pairs(&flat.advance(&tasks, 1)),
            [pair("a", 2), pair("c", 1)]
        );
        assert_eq!(
            pairs(&flat.advance(&tasks, 2)),
            [pair("b", 1), pair("c", 2)]
        );
    }

    /// CG9: a newcomer joins a rare task's turn at their place of the order.
    #[test]
    fn cg9_newcomers_join_the_turn() {
        let tasks = [every("windows", 0, 2)];
        let mut flat = Flat::new(&[1, 2, 4], &[1, 2, 4]);
        flat.latest.insert("windows".into(), (3, resident(2)));
        assert_eq!(pairs(&flat.plan(&tasks, 5)), [pair("windows", 4)]);
        flat.all.insert(2, resident(3)); // 3 entered between 2 and 4
        flat.active.insert(resident(3));
        assert_eq!(pairs(&flat.plan(&tasks, 5)), [pair("windows", 3)]);
    }

    /// CG10: nobody at home, nobody to hand a task to.
    #[test]
    fn cg10_nobody_at_home_means_no_assignment() {
        let flat = Flat::new(&[1, 2], &[]);
        assert!(flat.plan(&[rule("a", 0)], 0).is_empty());
        assert!(Flat::new(&[], &[]).plan(&[rule("a", 0)], 0).is_empty());
    }

    /// CG11: a task that was handed out in a round is not planned again in it.
    #[test]
    fn cg11_a_planned_task_is_not_planned_twice() {
        let mut flat = Flat::new(&[1, 2], &[1, 2]);
        flat.latest.insert("a".into(), (3, resident(1)));
        assert!(flat.plan(&[rule("a", 0)], 3).is_empty());
    }

    /// CG12: a task due every second round (last handed out in round 1) and one never handed out.
    #[rstest]
    #[case(1, false)]
    #[case(2, false)]
    #[case(3, true)]
    #[case(4, true)]
    fn cg12_tasks_due_every_n_rounds(#[case] index: i64, #[case] due: bool) {
        let mut flat = Flat::new(&[1, 2], &[1, 2]);
        flat.latest.insert("windows".into(), (1, resident(1)));
        assert_eq!(!flat.plan(&[every("windows", 0, 2)], index).is_empty(), due);
        // A new task is due at once, in any round.
        assert!(!flat.plan(&[every("new", 1, 4)], index).is_empty());
    }

    /// CG13: a task added mid-round goes to the person of its seat.
    #[test]
    fn cg13_added_task_goes_to_its_seat() {
        let mut flat = Flat::new(&[1, 2, 3], &[1, 2, 3]);
        flat.latest.insert("a".into(), (0, resident(1)));
        let tasks = [rule("a", 0), rule("new", 1)];
        assert_eq!(pairs(&flat.plan(&tasks, 0)), [pair("new", 2)]);
    }

    /// CG14: a full round takes no more tasks, until the limit is raised.
    #[test]
    fn cg14_full_rounds_take_no_more_tasks() {
        let tasks = [rule("a", 0), rule("b", 1), rule("new", 2)];
        let mut flat = Flat::new(&[1, 2], &[1, 2]);
        flat.latest.insert("a".into(), (0, resident(1)));
        flat.latest.insert("b".into(), (0, resident(2)));
        assert!(flat.plan(&tasks, 0).is_empty());
        flat.per_person = 2;
        assert_eq!(pairs(&flat.plan(&tasks, 0)), [pair("new", 1)]);
    }

    /// CG23: the wheel. Per round the tasks of every person (`-`: a round off); tasks missing in a
    /// round sit it out.
    #[rstest]
    // More tasks than people: two sit out.
    #[case("ABCDEFG", 5, 1, &["A B C D E", "G A B C D", "F G A B C", "E F G A B"])]
    // Fewer tasks than people: two have a round off.
    #[case("ABC", 5, 1, &["A B C - -", "- A B C -", "- - A B C", "C - - A B"])]
    // Two tasks per person, not all places taken.
    #[case("ABCDEFGH", 5, 2, &["AF BG CH D E", "E AF BG CH D"])]
    // Two tasks per person and still one too many.
    #[case("ABCDEFG", 3, 2, &["AD BE CF", "CG AD BE", "BF CG AD"])]
    fn cg23_the_wheel_turns_one_seat_per_round(
        #[case] names: &str,
        #[case] people: u128,
        #[case] per_person: usize,
        #[case] rounds: &[&str],
    ) {
        let ids: Vec<u128> = (1..=people).collect();
        let tasks: Vec<TaskRule> = names
            .chars()
            .enumerate()
            .map(|(ordinal, name)| rule(&name.to_string(), ordinal))
            .collect();
        let mut flat = Flat::new(&ids, &ids);
        flat.per_person = per_person;
        for (index, expected) in (0..).zip(rounds) {
            let planned = pairs(&flat.advance(&tasks, index));
            let listed: Vec<String> = ids
                .iter()
                .map(|who| {
                    let own: String = planned
                        .iter()
                        .filter(|(_, holder)| holder == who)
                        .map(|(task, _)| task.as_str())
                        .collect();
                    if own.is_empty() { "-".into() } else { own }
                })
                .collect();
            assert_eq!(listed.join(" "), *expected, "round {index}");
        }
    }

    /// CG24: a rare task comes on top of the wheel and goes to the next person every time.
    #[test]
    fn cg24_rare_tasks_have_their_own_turn() {
        let tasks = [
            rule("a", 0),
            rule("b", 1),
            rule("c", 2),
            every("windows", 3, 4),
        ];
        let mut flat = Flat::new(&[1, 2, 3, 4], &[1, 2, 3, 4]);
        let mut holders = Vec::new();
        for index in 0..16 {
            let planned = pairs(&flat.advance(&tasks, index));
            assert_eq!(planned.len(), if index % 4 == 0 { 4 } else { 3 });
            holders.extend(
                planned
                    .into_iter()
                    .filter(|(task, _)| task == "windows")
                    .map(|(_, who)| who),
            );
        }
        assert_eq!(holders, [4, 1, 2, 3]);
    }

    /// CG25: the wheel counts stored rounds, so a transition round of any length is one step.
    #[test]
    fn cg25_the_turn_counts_stored_rounds() {
        let stored = [
            span((12, 4), (12, 11)),
            span((11, 25), (12, 4)),
            span((11, 18), (11, 25)),
        ];
        assert_eq!(turn_of(&stored, date(2026, 11, 18)), 0);
        assert_eq!(turn_of(&stored, date(2026, 11, 25)), 1);
        assert_eq!(turn_of(&stored, date(2026, 12, 4)), 2);
        assert_eq!(turn_of(&stored, date(2026, 12, 11)), 3);
    }

    /// CG26: people without a task and tasks of the wheel nobody has; a rare task that is not
    /// due does not sit out.
    #[rstest]
    #[case(&[("a", 2)], &[1, 3], &["b"])]
    #[case(&[("a", 1), ("b", 2), ("windows", 3)], &[], &[])]
    #[case(&[], &[1, 2, 3], &["a", "b"])]
    fn cg26_who_and_what_rests(
        #[case] handed: &[(&str, u128)],
        #[case] free: &[u128],
        #[case] skipped: &[&str],
    ) {
        let tasks = [rule("a", 0), rule("b", 1), every("windows", 2, 4)];
        let flat = Flat::new(&[1, 2, 3, 4], &[1, 2, 3]);
        let handed: Vec<(&str, ResidentId)> = handed
            .iter()
            .map(|(task, who)| (*task, resident(*who)))
            .collect();
        let (people, keys) = resting(&tasks, &flat.all, &flat.active, &handed);
        let expected: Vec<ResidentId> = free.iter().copied().map(resident).collect();
        assert_eq!(people, expected);
        assert_eq!(keys, skipped);
    }

    // ---- rhythm changes (CH1, CH5, CH12) ------------------------------------------------

    fn span(start: (u32, u32), end: (u32, u32)) -> Span {
        Span {
            start: date(2026, start.0, start.1),
            end: date(2026, end.0, end.1),
        }
    }

    fn dates(round: Round) -> Span {
        Span {
            start: round.start,
            end: round.end,
        }
    }

    /// CG15: the start weekday or length changes while a round runs: it stays, one transition
    /// round follows, then the rounds are back on the grid.
    #[rstest]
    // Wednesday to Monday: 5 days are left to the next boundary, enough for a round.
    #[case(Weekday::Monday, 7, span((11, 18), (11, 25)), span((11, 25), (11, 30)))]
    // Wednesday to Friday: 2 days are too short, one more week.
    #[case(Weekday::Friday, 7, span((11, 18), (11, 25)), span((11, 25), (12, 4)))]
    // Weekly to two weeks: exactly half a round is left.
    #[case(Weekday::Monday, 14, span((11, 9), (11, 16)), span((11, 16), (11, 23)))]
    // Weekly to two weeks, ending on a boundary: a normal round.
    #[case(Weekday::Monday, 14, span((11, 16), (11, 23)), span((11, 23), (12, 7)))]
    // Two weeks to weekly.
    #[case(Weekday::Monday, 7, span((11, 9), (11, 23)), span((11, 23), (11, 30)))]
    // Two weeks from Monday to weekly from Wednesday.
    #[case(Weekday::Wednesday, 7, span((11, 9), (11, 23)), span((11, 23), (12, 2)))]
    fn cg15_a_running_round_stays_and_a_transition_follows(
        #[case] weekday: Weekday,
        #[case] length: u8,
        #[case] stored: Span,
        #[case] next: Span,
    ) {
        let rhythm = Rhythm::new(weekday, length);
        let today = stored.end - Days::new(1);
        let (missed, current) = rhythm.rounds_until(Some(stored), today, 12);
        assert!(missed.is_empty());
        assert_eq!(dates(current), stored);
        let ahead = rhythm.rounds_after(current, 2);
        assert_eq!(dates(ahead[0]), next);
        assert_eq!(ahead[1].start, next.end);
        assert_eq!(dates(ahead[1]), dates(rhythm.round_of(next.end)));
        // Once the running round is over, the transition round is the current one.
        assert_eq!(
            rhythm.rounds_until(Some(stored), stored.end, 12).1,
            ahead[0]
        );
    }

    /// CG16: without a change the chain is the grid, also before the anchor.
    #[rstest]
    #[case(1)]
    #[case(7)]
    #[case(10)]
    #[case(28)]
    fn cg16_unchanged_rhythm_stays_on_the_grid(#[case] length: u8) {
        let rhythm = Rhythm::new(Weekday::Thursday, length);
        for index in -5..5 {
            let round = rhythm.round(index);
            assert_eq!(rhythm.next_round(round.end), rhythm.round(index + 1));
            for later in 0..5 {
                let target = rhythm.round(index + later);
                assert_eq!(target.rounds_since(round.start), later);
            }
        }
    }

    /// CG17: missed rounds are filled in without gaps, the latest ones only.
    #[test]
    fn cg17_missed_rounds_are_limited() {
        let rhythm = Rhythm::new(Weekday::Wednesday, 7);
        let stored = span((7, 1), (7, 8));
        let (missed, current) = rhythm.rounds_until(Some(stored), date(2026, 11, 20), 12);
        assert_eq!(dates(current), span((11, 18), (11, 25)));
        assert_eq!(missed.len(), 12);
        assert_eq!(missed[0].start, date(2026, 8, 26));
        assert!(missed.windows(2).all(|pair| pair[0].end == pair[1].start));
        assert_eq!(missed[11].end, current.start);

        let (missed, current) = rhythm.rounds_until(None, date(2026, 11, 20), 12);
        assert!(missed.is_empty());
        assert_eq!(dates(current), span((11, 18), (11, 25)));
    }

    /// CG18: after 7 -> 28 days two weekly hand-outs fall into one new slot; both tasks are due
    /// again, a task due every second round is not.
    #[test]
    fn cg18_due_ness_does_not_depend_on_old_grid_slots() {
        let rhythm = Rhythm::new(Weekday::Wednesday, 28);
        let round = rhythm.next_round(date(2026, 11, 25));
        let handed = HashMap::from([
            ("a".to_owned(), (date(2026, 11, 11), resident(1))),
            ("b".to_owned(), (date(2026, 11, 18), resident(2))),
            ("c".to_owned(), (date(2026, 11, 18), resident(1))),
        ]);
        let mut flat = Flat::new(&[1, 2, 3], &[1, 2, 3]);
        flat.per_person = 2;
        flat.latest = round.latest_for(&handed);
        let tasks = [rule("a", 0), rule("b", 1), every("c", 2, 2)];
        let keys: Vec<String> = flat
            .plan(&tasks, round.index)
            .into_iter()
            .map(|planned| planned.task_key)
            .collect();
        assert_eq!(keys, ["a", "b"]);
    }

    /// CG19: a task handed out in the round itself stays handed out, whatever the rhythm.
    #[rstest]
    #[case(1)]
    #[case(7)]
    #[case(28)]
    fn cg19_the_running_round_does_not_hand_out_twice(#[case] length: u8) {
        let rhythm = Rhythm::new(Weekday::Monday, length);
        let round = rhythm.stored(span((11, 18), (11, 25)));
        let handed = HashMap::from([("a".to_owned(), (round.start, resident(1)))]);
        let mut flat = Flat::new(&[1, 2], &[1, 2]);
        flat.latest = round.latest_for(&handed);
        assert!(flat.plan(&[rule("a", 0)], round.index).is_empty());
    }

    /// CG20: earlier rounds are the stored ones, whatever the rhythm is now; overlapping rows
    /// of a former rhythm change stay reachable.
    #[test]
    fn cg20_the_past_is_what_is_stored() {
        let rhythm = Rhythm::new(Weekday::Monday, 7);
        let stored = [
            span((11, 23), (11, 30)),
            span((11, 18), (11, 25)),
            span((11, 4), (11, 11)),
        ];
        let (missed, current) = rhythm.rounds_until(Some(stored[0]), date(2026, 11, 24), 12);
        assert!(missed.is_empty());
        let at = |back| {
            let (round, has_previous) = rhythm.past_round(&stored, current, back);
            (dates(round), has_previous)
        };
        assert_eq!(at(0), (stored[0], true));
        assert_eq!(at(1), (stored[1], true));
        assert_eq!(at(2), (stored[2], false));
        assert_eq!(at(3), (span((10, 28), (11, 4)), false));
        assert_eq!(at(9), (span((10, 28), (11, 4)), false));
        assert_eq!(
            rhythm.past_round(&[], current, 1),
            (rhythm.stored(span((11, 16), (11, 23))), false)
        );
        assert_eq!(
            rhythm.past_round(&stored[..1], current, 0),
            (current, false)
        );
    }

    /// CG21: weekly rounds change to daily ones while an empty round runs: due-ness in it is
    /// still counted in its own week, the daily rounds after it count in days.
    #[test]
    fn cg21_a_running_round_counts_in_its_own_length() {
        let rhythm = Rhythm::new(Weekday::Wednesday, 1);
        let running = rhythm.stored(span((11, 18), (11, 25)));
        let handed = HashMap::from([("a".to_owned(), (date(2026, 11, 11), resident(1)))]);
        let due = |round: Round| {
            let mut flat = Flat::new(&[1, 2], &[1, 2]);
            flat.latest = round.latest_for(&handed);
            !flat.plan(&[every("a", 0, 2)], round.index).is_empty()
        };
        assert!(!due(running));
        let next = rhythm.rounds_after(running, 1)[0];
        assert_eq!(dates(next), span((11, 25), (11, 26)));
        assert!(due(next));
    }

    #[test]
    fn rules_are_numbered_in_plan_order() {
        let task = |key: &str, every_periods| Task {
            key: key.into(),
            name: key.into(),
            description: None,
            every_periods,
        };
        let rules = TaskRule::from_tasks(&[task("a", 1), task("b", 4)]);
        assert_eq!(rules, [rule("a", 0), every("b", 1, 4)]);
    }
}
