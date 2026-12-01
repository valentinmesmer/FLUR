// SPDX-License-Identifier: MIT

//! Pure evaluation rules (concept doc `module-analytics`): no IO, no clock, everything is
//! computed from the facts of one request and nothing is stored (AN1).

use std::collections::BTreeMap;

use chrono::{Days, Months, NaiveDate};
use flur_module_api::ResidentId;

use crate::config::Period;

/// One task handed to one person in one round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Key of the task.
    pub task_key: String,
    /// Name of the task.
    pub task_name: String,
    /// Who had to do it.
    pub resident: ResidentId,
    /// First day of the round.
    pub start: NaiveDate,
    /// Last day of the round.
    pub last_day: NaiveDate,
    /// Tenant-local day it was done.
    pub done_on: Option<NaiveDate>,
    /// Tenant-local hour (0–23) it was done.
    pub done_hour: Option<u8>,
}

/// Days a resident was away, first and last day included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Absence {
    /// Who was away.
    pub resident: ResidentId,
    /// First day.
    pub from: NaiveDate,
    /// Last day.
    pub to: NaiveDate,
}

/// Inputs shared by the evaluations.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    /// Today (tenant time zone).
    pub today: NaiveDate,
    /// Days after a round in which a task can still be done.
    pub catch_up_days: u32,
    /// The rounds' tasks.
    pub items: &'a [Item],
    /// Absences of the residents.
    pub absences: &'a [Absence],
}

/// The first and last day a period covers (AN2). `latest_move_in` is the newest entry date of
/// any resident, `earliest` the first recorded round.
#[must_use]
pub fn range(
    period: Period,
    today: NaiveDate,
    latest_move_in: Option<NaiveDate>,
    earliest: Option<NaiveDate>,
) -> (NaiveDate, NaiveDate) {
    let months = |n: u32| today.checked_sub_months(Months::new(n)).unwrap_or(today);
    let from = match period {
        Period::Month => months(1),
        Period::Quarter => months(3),
        Period::HalfYear => months(6),
        Period::Year => months(12),
        Period::SinceMoveIn => latest_move_in.unwrap_or_else(|| earliest.unwrap_or(today)),
        Period::All => earliest.unwrap_or(today),
    };
    (from.min(today), today)
}

/// A task counts once its round and catch-up window are over, or as soon as it is done (AN3).
/// Rounds in progress never count against anybody.
#[must_use]
pub fn settled(item: &Item, today: NaiveDate, catch_up_days: u32) -> bool {
    item.done_on.is_some()
        || item
            .last_day
            .checked_add_days(Days::new(u64::from(catch_up_days)))
            .is_some_and(|deadline| deadline < today)
}

/// The share of the round (0–1) the resident was away (AN4); overlapping absences count once.
#[must_use]
pub fn absent_share(item: &Item, absences: &[Absence]) -> f64 {
    let mut total = 0_u32;
    let mut away = 0_u32;
    let mut day = item.start;
    while day <= item.last_day {
        total += 1;
        if absences
            .iter()
            .any(|a| a.resident == item.resident && a.from <= day && day <= a.to)
        {
            away += 1;
        }
        let Some(next) = day.succ_opt() else { break };
        day = next;
    }
    if total == 0 {
        0.0
    } else {
        f64::from(away) / f64::from(total)
    }
}

/// Counts of a group of tasks.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tally {
    /// Tasks that count (AN3).
    pub assigned: u32,
    /// Of those, the done ones.
    pub done: u32,
    /// Tasks' worth of days away (AN4); `0` when absences are not considered.
    pub absent: f64,
}

impl Tally {
    fn add(&mut self, item: &Item, absent: f64) {
        self.assigned += 1;
        self.done += u32::from(item.done_on.is_some());
        self.absent += absent;
    }

    /// Done divided by what could have been done: assigned minus the days away (AN5). Can exceed
    /// 100 % when somebody did more than their share; `None` when nothing could be done.
    #[must_use]
    pub fn quota(&self) -> Option<f64> {
        let possible = f64::from(self.assigned) - self.absent;
        (possible > 0.0).then(|| f64::from(self.done) / possible)
    }
}

fn tally<K: Ord>(
    facts: &Facts<'_>,
    consider_absences: bool,
    key: impl Fn(&Item) -> K,
) -> BTreeMap<K, Tally> {
    let mut map: BTreeMap<K, Tally> = BTreeMap::new();
    for item in facts
        .items
        .iter()
        .filter(|item| settled(item, facts.today, facts.catch_up_days))
    {
        let absent = if consider_absences {
            absent_share(item, facts.absences)
        } else {
            0.0
        };
        map.entry(key(item)).or_default().add(item, absent);
    }
    map
}

/// All tasks that count together, absences not considered (AN5).
#[must_use]
pub fn overall(facts: &Facts<'_>) -> Tally {
    tally(facts, false, |_| ()).remove(&()).unwrap_or_default()
}

/// Evaluation per resident, absences always considered (AN5); best quota first.
#[must_use]
pub fn participation(facts: &Facts<'_>) -> Vec<(ResidentId, Tally)> {
    let mut rows: Vec<_> = tally(facts, true, |item| item.resident)
        .into_iter()
        .collect();
    rows.sort_by(|a, b| by_quota(&a.1, &b.1));
    rows
}

/// Evaluation per task; absences only when `consider_absences` (AN5); best quota first.
#[must_use]
pub fn tasks(facts: &Facts<'_>, consider_absences: bool) -> Vec<(String, String, Tally)> {
    let names: BTreeMap<&str, &str> = facts
        .items
        .iter()
        .map(|item| (item.task_key.as_str(), item.task_name.as_str()))
        .collect();
    let mut rows: Vec<_> = tally(facts, consider_absences, |item| item.task_key.clone())
        .into_iter()
        .map(|(key, tally)| {
            let name = names.get(key.as_str()).copied().unwrap_or(&key).to_owned();
            (key, name, tally)
        })
        .collect();
    rows.sort_by(|a, b| by_quota(&a.2, &b.2).then_with(|| a.1.cmp(&b.1)));
    rows
}

fn by_quota(a: &Tally, b: &Tally) -> std::cmp::Ordering {
    b.quota()
        .unwrap_or(-1.0)
        .total_cmp(&a.quota().unwrap_or(-1.0))
}

/// Completions per hour of the day, 24 buckets (AN6).
#[must_use]
pub fn hours(items: &[Item]) -> [u32; 24] {
    let mut counts = [0; 24];
    for hour in items.iter().filter_map(|item| item.done_hour) {
        counts[usize::from(hour.min(23))] += 1;
    }
    counts
}

/// The most common length in days of the rounds among the items, the latest of equally common
/// ones (AN7); `7` without items. One transition round after a rhythm change does not decide.
fn round_days(items: &[Item]) -> u32 {
    let mut lengths: BTreeMap<u32, (usize, NaiveDate)> = BTreeMap::new();
    for item in items {
        let days = u32::try_from((item.last_day - item.start).num_days() + 1).unwrap_or(7);
        let entry = lengths.entry(days).or_insert((0, item.start));
        entry.0 += 1;
        entry.1 = entry.1.max(item.start);
    }
    lengths
        .into_iter()
        .max_by_key(|(_, rank)| *rank)
        .map_or(7, |(days, _)| days)
}

/// Completions per day since the round began (AN7). At least `round_days + catch_up_days`
/// buckets, more when somebody did a task later than that (rounds and the catch-up window can
/// change over time, and tasks can be ticked off long afterwards): nothing is cut off.
#[must_use]
pub fn delay(items: &[Item], catch_up_days: u32) -> (u32, Vec<u32>) {
    let round_days = round_days(items);
    let offset = |item: &Item| {
        item.done_on
            .map(|done| usize::try_from((done - item.start).num_days().max(0)).unwrap_or(0))
    };
    let longest = items
        .iter()
        .filter_map(offset)
        .max()
        .map_or(0, |max| max + 1);
    let mut counts = vec![0; ((round_days + catch_up_days) as usize).max(longest)];
    for day in items.iter().filter_map(offset) {
        counts[day] += 1;
    }
    (round_days, counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    fn who(n: u128) -> ResidentId {
        ResidentId::from(uuid::Uuid::from_u128(n))
    }

    fn item(resident: u128, key: &str, start: (u32, u32), done: Option<(u32, u32)>) -> Item {
        let start = day(start.0, start.1);
        Item {
            task_key: key.into(),
            task_name: key.to_uppercase(),
            resident: who(resident),
            start,
            last_day: start + Days::new(6),
            done_on: done.map(|(m, d)| day(m, d)),
            done_hour: done.map(|_| 9),
        }
    }

    #[test]
    fn periods_are_computed_from_today() {
        let today = day(11, 21);
        let cases = [
            (Period::Month, None, None, day(10, 21)),
            (Period::Quarter, None, None, day(8, 21)),
            (Period::HalfYear, None, None, day(5, 21)),
            (
                Period::Year,
                None,
                None,
                NaiveDate::from_ymd_opt(2025, 11, 21).unwrap(),
            ),
            (
                Period::SinceMoveIn,
                Some(day(9, 1)),
                Some(day(1, 5)),
                day(9, 1),
            ),
            (Period::SinceMoveIn, None, Some(day(1, 5)), day(1, 5)),
            (Period::All, Some(day(9, 1)), Some(day(1, 5)), day(1, 5)),
            (Period::All, None, None, today),
        ];
        for (period, move_in, earliest, from) in cases {
            assert_eq!(
                range(period, today, move_in, earliest),
                (from, today),
                "{period:?}"
            );
        }
    }

    #[test]
    fn open_rounds_do_not_count_but_done_tasks_always_do() {
        let open = item(1, "a", (11, 16), None); // round to 22.11., window until 24.11.
        assert!(!settled(&open, day(11, 24), 2));
        assert!(settled(&open, day(11, 25), 2));
        let early = item(1, "a", (11, 16), Some((11, 17)));
        assert!(settled(&early, day(11, 18), 2));
    }

    #[test]
    fn absence_share_counts_each_day_once() {
        let it = item(1, "a", (11, 16), None); // 16.–22.
        let away = [
            Absence {
                resident: who(1),
                from: day(11, 16),
                to: day(11, 18),
            },
            Absence {
                resident: who(1),
                from: day(11, 18),
                to: day(11, 19),
            },
            Absence {
                resident: who(2),
                from: day(11, 16),
                to: day(11, 22),
            },
        ];
        assert!((absent_share(&it, &away) - 4.0 / 7.0).abs() < 1e-9);
    }

    #[test]
    fn participation_adjusts_for_absence_and_can_exceed_a_hundred_percent() {
        let items = [
            item(1, "a", (11, 2), Some((11, 3))),
            item(1, "b", (11, 9), Some((11, 10))),
            item(2, "a", (11, 9), None),
            item(2, "b", (11, 2), None),
        ];
        let absences = [Absence {
            resident: who(1),
            from: day(11, 2),
            to: day(11, 8),
        }];
        let facts = Facts {
            today: day(11, 21),
            catch_up_days: 2,
            items: &items,
            absences: &absences,
        };
        let rows = participation(&facts);
        assert_eq!(rows[0].0, who(1));
        // 2 done, 2 assigned, one whole round away: 2 / (2 - 1)
        assert_eq!(rows[0].1.quota(), Some(2.0));
        assert_eq!(rows[1].1.quota(), Some(0.0));
    }

    #[test]
    fn task_quota_ignores_absences_unless_asked() {
        let items = [
            item(1, "a", (11, 2), None),
            item(2, "a", (11, 9), Some((11, 10))),
        ];
        let absences = [Absence {
            resident: who(1),
            from: day(11, 2),
            to: day(11, 8),
        }];
        let facts = Facts {
            today: day(11, 21),
            catch_up_days: 2,
            items: &items,
            absences: &absences,
        };
        assert_eq!(tasks(&facts, false)[0].2.quota(), Some(0.5));
        assert_eq!(tasks(&facts, true)[0].2.quota(), Some(1.0));
    }

    #[test]
    fn overall_counts_every_settled_task_once() {
        let items = [
            item(1, "a", (11, 2), Some((11, 3))),
            item(2, "a", (11, 2), None),
            item(2, "b", (11, 16), None), // still running
        ];
        let facts = Facts {
            today: day(11, 21),
            catch_up_days: 2,
            items: &items,
            absences: &[],
        };
        let total = overall(&facts);
        assert_eq!(
            (total.assigned, total.done, total.quota()),
            (2, 1, Some(0.5))
        );
    }

    #[test]
    fn nothing_possible_means_no_quota() {
        let items = [item(1, "a", (11, 2), None)];
        let absences = [Absence {
            resident: who(1),
            from: day(11, 1),
            to: day(11, 30),
        }];
        let facts = Facts {
            today: day(11, 21),
            catch_up_days: 2,
            items: &items,
            absences: &absences,
        };
        assert_eq!(participation(&facts)[0].1.quota(), None);
    }

    #[test]
    fn hours_fill_24_buckets() {
        let mut a = item(1, "a", (11, 2), Some((11, 3)));
        a.done_hour = Some(14);
        let mut b = a.clone();
        b.done_hour = Some(0);
        let counts = hours(&[a.clone(), a, b, item(1, "b", (11, 2), None)]);
        assert_eq!(
            (counts[14], counts[0], counts.iter().sum::<u32>()),
            (2, 1, 3)
        );
    }

    #[test]
    fn delay_counts_days_since_the_round_began() {
        let items = [
            item(1, "a", (11, 2), Some((11, 2))),
            item(1, "b", (11, 2), Some((11, 9))),
            item(1, "c", (11, 2), Some((11, 20))), // 18 days later: the chart grows, nothing is cut
        ];
        let (round_days, counts) = delay(&items, 2);
        assert_eq!((round_days, counts.len()), (7, 19));
        assert_eq!((counts[0], counts[7], counts[18]), (1, 1, 1));
        assert_eq!(counts.iter().sum::<u32>(), 3);
    }

    /// ANG8: the usual round length, not the one of the transition round after a rhythm change.
    #[test]
    fn delay_uses_the_most_common_round_length() {
        let lasting = |start: (u32, u32), days: u64| {
            let mut it = item(1, "a", start, None);
            it.last_day = it.start + Days::new(days - 1);
            it
        };
        let weekly = [
            lasting((11, 2), 7),
            lasting((11, 9), 7),
            lasting((11, 16), 5),
        ];
        assert_eq!(delay(&weekly, 2).0, 7);
        // A tie: the latest round decides, whatever the order.
        assert_eq!(delay(&[lasting((11, 2), 7), lasting((11, 9), 9)], 2).0, 9);
        assert_eq!(delay(&[lasting((11, 9), 7), lasting((11, 2), 9)], 2).0, 7);
        assert_eq!(delay(&[], 2), (7, vec![0; 9]));
    }
}
