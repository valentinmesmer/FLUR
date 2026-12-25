// SPDX-License-Identifier: MIT

//! Pure rules of a repeating entry (concept doc `module-calendar`, rules CA11–CA12): which days a
//! series falls on. A series is stored as its rule plus one row per occurrence, materialized when
//! it is created. No IO.

use chrono::{Days, Months, NaiveDate};
use flur_module_api::ValidationErrors;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How far ahead occurrences are created, in months from the first day.
pub const HORIZON_MONTHS: u32 = 12;
/// Most occurrences of one series.
pub const MAX_OCCURRENCES: usize = 366;
/// Largest interval (every n-th day, week or month).
pub const MAX_INTERVAL: u8 = 30;

/// The unit of a repeat.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    /// Every n-th day.
    Daily,
    /// Every n-th week, on the weekday of the first day.
    Weekly,
    /// Every n-th month, on the day of the month of the first day (the last day of shorter months).
    Monthly,
}

impl Frequency {
    /// The stable key stored in the database, the same as in the API.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
        }
    }

    /// The frequency of a stored key.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Daily, Self::Weekly, Self::Monthly]
            .into_iter()
            .find(|frequency| frequency.key() == key)
    }
}

/// The rule of a series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recurrence {
    /// The unit.
    pub frequency: Frequency,
    /// Every n-th unit, `1..=`[`MAX_INTERVAL`].
    pub interval: u8,
    /// Last day an occurrence may fall on; `None` = up to the horizon.
    pub until: Option<NaiveDate>,
}

impl Recurrence {
    /// Checks the rule against the first day (rule CA11).
    ///
    /// # Errors
    /// `out_of_range` at `recurrence.interval` or `recurrence.until`.
    pub fn check(self, first: NaiveDate) -> Result<Self, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        if !(1..=MAX_INTERVAL).contains(&self.interval) {
            errors.push("recurrence.interval", "out_of_range");
        }
        if self.until.is_some_and(|until| until < first) {
            errors.push("recurrence.until", "out_of_range");
        }
        errors.into_result().map(|()| self)
    }

    /// The days of the series, the first day included (rule CA12): up to `until` or the horizon,
    /// whichever comes first, at most [`MAX_OCCURRENCES`].
    #[must_use]
    pub fn days(self, first: NaiveDate) -> Vec<NaiveDate> {
        let horizon = first
            .checked_add_months(Months::new(HORIZON_MONTHS))
            .unwrap_or(first);
        let end = self.until.map_or(horizon, |until| until.min(horizon));
        let step = u32::from(self.interval.max(1));
        let mut days = Vec::new();
        for n in 0..MAX_OCCURRENCES as u32 {
            // Always counted from the first day, so a 31st never drifts to the 28th.
            let day = match self.frequency {
                Frequency::Daily => first.checked_add_days(Days::new(u64::from(n * step))),
                Frequency::Weekly => first.checked_add_days(Days::new(u64::from(n * step * 7))),
                Frequency::Monthly => first.checked_add_months(Months::new(n * step)),
            };
            match day {
                Some(day) if day <= end => days.push(day),
                _ => break,
            }
        }
        days
    }
}

/// How a change of an occurrence's tick moves the later occurrences (rule CA15): by how many days,
/// and the day of the tick that is set or taken back. A tick after the occurrence's day is late by
/// the days in between; the rhythm follows that delay. `None` when nothing moves.
#[must_use]
pub fn rhythm_shift(
    day: NaiveDate,
    before: Option<NaiveDate>,
    after: Option<NaiveDate>,
) -> Option<(i32, NaiveDate)> {
    let delay = |done: Option<NaiveDate>| done.map_or(0, |done| (done - day).num_days().max(0));
    let shift = i32::try_from(delay(after) - delay(before)).ok()?;
    let ticked = after.or(before)?;
    (shift != 0).then_some((shift, ticked))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn rule(frequency: Frequency, interval: u8, until: Option<NaiveDate>) -> Recurrence {
        Recurrence {
            frequency,
            interval,
            until,
        }
    }

    #[test]
    fn weekly_stays_on_the_weekday() {
        let days = rule(Frequency::Weekly, 1, Some(day(2026, 12, 3))).days(day(2026, 11, 5));
        assert_eq!(
            days,
            [
                day(2026, 11, 5),
                day(2026, 11, 12),
                day(2026, 11, 19),
                day(2026, 11, 26),
                day(2026, 12, 3)
            ]
        );
    }

    #[test]
    fn the_interval_skips_units() {
        let days = rule(Frequency::Daily, 3, Some(day(2026, 11, 10))).days(day(2026, 11, 1));
        assert_eq!(
            days,
            [
                day(2026, 11, 1),
                day(2026, 11, 4),
                day(2026, 11, 7),
                day(2026, 11, 10)
            ]
        );
        let days = rule(Frequency::Weekly, 2, Some(day(2026, 12, 1))).days(day(2026, 11, 5));
        assert_eq!(days, [day(2026, 11, 5), day(2026, 11, 19)]);
    }

    #[test]
    fn monthly_clamps_to_the_last_day_without_drifting() {
        let days = rule(Frequency::Monthly, 1, Some(day(2027, 3, 31))).days(day(2026, 11, 30));
        assert_eq!(
            days,
            [
                day(2026, 11, 30),
                day(2026, 12, 30),
                day(2027, 1, 30),
                day(2027, 2, 28),
                day(2027, 3, 30)
            ]
        );
        let days = rule(Frequency::Monthly, 1, Some(day(2027, 3, 31))).days(day(2026, 12, 31));
        assert_eq!(
            days,
            [
                day(2026, 12, 31),
                day(2027, 1, 31),
                day(2027, 2, 28),
                day(2027, 3, 31)
            ]
        );
    }

    #[test]
    fn without_an_end_the_series_stops_at_the_horizon() {
        let days = rule(Frequency::Monthly, 1, None).days(day(2026, 11, 5));
        assert_eq!(days.len(), 13);
        assert_eq!(days.last(), Some(&day(2027, 11, 5)));
        let days = rule(Frequency::Weekly, 1, None).days(day(2026, 11, 5));
        assert_eq!(days.last(), Some(&day(2027, 11, 4)));
    }

    #[test]
    fn an_end_beyond_the_horizon_is_cut_and_the_count_is_capped() {
        let far = Some(day(2030, 1, 1));
        let days = rule(Frequency::Daily, 1, far).days(day(2026, 1, 1));
        assert_eq!(days.len(), 366);
        assert_eq!(days.last(), Some(&day(2027, 1, 1)));
        let days = rule(Frequency::Monthly, 1, far).days(day(2026, 11, 5));
        assert_eq!(days.last(), Some(&day(2027, 11, 5)));
    }

    #[test]
    fn an_end_on_the_first_day_is_one_occurrence() {
        let first = day(2026, 11, 5);
        assert_eq!(rule(Frequency::Daily, 1, Some(first)).days(first), [first]);
    }

    #[rstest]
    #[case(0, None, false)]
    #[case(1, None, true)]
    #[case(30, None, true)]
    #[case(31, None, false)]
    #[case(1, Some(day(2026, 11, 4)), false)]
    #[case(1, Some(day(2026, 11, 5)), true)]
    fn the_rule_is_checked(
        #[case] interval: u8,
        #[case] until: Option<NaiveDate>,
        #[case] valid: bool,
    ) {
        let result = rule(Frequency::Weekly, interval, until).check(day(2026, 11, 5));
        assert_eq!(result.is_ok(), valid);
    }

    #[rstest]
    #[case::late(None, Some(7), Some((2, 7)))]
    #[case::taken_back(Some(7), None, Some((-2, 7)))]
    #[case::on_the_day(None, Some(5), None)]
    #[case::early(None, Some(3), None)]
    #[case::unchanged(Some(7), Some(7), None)]
    #[case::never_ticked(None, None, None)]
    fn a_late_tick_shifts_the_rhythm(
        #[case] before: Option<u32>,
        #[case] after: Option<u32>,
        #[case] expected: Option<(i32, u32)>,
    ) {
        let on = |d: u32| day(2026, 11, d);
        assert_eq!(
            rhythm_shift(on(5), before.map(on), after.map(on)),
            expected.map(|(shift, ticked)| (shift, on(ticked)))
        );
    }

    #[test]
    fn keys_round_trip_and_match_serde() {
        for frequency in [Frequency::Daily, Frequency::Weekly, Frequency::Monthly] {
            assert_eq!(Frequency::from_key(frequency.key()), Some(frequency));
            assert_eq!(
                serde_json::to_value(frequency).unwrap(),
                serde_json::json!(frequency.key())
            );
        }
        assert_eq!(Frequency::from_key("yearly"), None);
    }
}
