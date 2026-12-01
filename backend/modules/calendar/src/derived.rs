// SPDX-License-Identifier: MIT

//! Derived kinds: entries computed from core data, never stored and never entered by people
//! (concept doc `module-calendar`, rules CA7–CA8). No IO.

use chrono::{Datelike, NaiveDate};
use flur_module_api::ResidentSummary;

use crate::domain::{Entry, lives_in_flat};
use crate::kind::Kind;

/// The entries of a derived `kind` on the days `from..=to`. Stored kinds have none.
#[must_use]
pub fn collect(
    kind: Kind,
    residents: &[ResidentSummary],
    from: NaiveDate,
    to: NaiveDate,
) -> Vec<Entry> {
    match kind {
        Kind::Birthday => birthdays(residents, from, to),
        Kind::Todo | Kind::Absence => Vec::new(),
    }
}

/// The birthdays on the days `from..=to` (rules CA7, CA8).
///
/// A resident has a birthday on a day when they have a birth date, live in the flat on that day
/// (`entry_date ≤ day < exit_date`) and have turned at least one year. Someone born on 29
/// February celebrates on 28 February in years that are not leap years.
fn birthdays(residents: &[ResidentSummary], from: NaiveDate, to: NaiveDate) -> Vec<Entry> {
    let mut found = Vec::new();
    for resident in residents {
        let Some(born) = resident.birth_date else {
            continue;
        };
        for year in from.year()..=to.year() {
            let day = birthday_in(born, year);
            let lives_there = lives_in_flat(resident, day);
            let age = u16::try_from(year - born.year())
                .ok()
                .filter(|age| *age >= 1);
            if let (true, true, Some(age)) = ((from..=to).contains(&day), lives_there, age) {
                found.push(Entry {
                    id: None,
                    kind: Kind::Birthday,
                    title: None,
                    starts_on: day,
                    ends_on: day,
                    resident: Some(resident.id),
                    age: Some(age),
                    done_on: None,
                    recurrence: None,
                });
            }
        }
    }
    found
}

/// The day of `born`'s birthday in `year`; 29 February becomes 28 February in common years.
fn birthday_in(born: NaiveDate, year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, born.month(), born.day())
        .or_else(|| NaiveDate::from_ymd_opt(year, born.month(), born.day() - 1))
        .expect("the day before an invalid day of a month is valid")
}

#[cfg(test)]
mod tests {
    use flur_module_api::ResidentId;
    use uuid::Uuid;

    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn resident(
        n: u128,
        born: Option<NaiveDate>,
        entry: NaiveDate,
        exit: Option<NaiveDate>,
    ) -> ResidentSummary {
        ResidentSummary {
            id: ResidentId::from_uuid(Uuid::from_u128(n)),
            display_name: format!("R{n}"),
            entry_date: entry,
            exit_date: exit,
            birth_date: born,
        }
    }

    fn ages(found: &[Entry]) -> Vec<(NaiveDate, u16)> {
        found
            .iter()
            .map(|e| (e.starts_on, e.age.unwrap()))
            .collect()
    }

    /// CG1: a birthday inside the range, with the age turned.
    #[test]
    fn a_birthday_in_the_range_carries_the_age() {
        let flat = [resident(1, Some(day(1998, 11, 25)), day(2024, 1, 1), None)];
        let found = collect(Kind::Birthday, &flat, day(2026, 11, 1), day(2026, 11, 30));
        assert_eq!(ages(&found), [(day(2026, 11, 25), 28)]);
        assert_eq!(found[0].resident, Some(flat[0].id));
        assert_eq!(found[0].id, None);
    }

    /// CG2: both ends of the range are included.
    #[test]
    fn the_range_includes_both_ends() {
        let flat = [resident(1, Some(day(1998, 11, 25)), day(2024, 1, 1), None)];
        for (from, to) in [
            (day(2026, 11, 25), day(2026, 11, 30)),
            (day(2026, 11, 1), day(2026, 11, 25)),
        ] {
            assert_eq!(collect(Kind::Birthday, &flat, from, to).len(), 1);
        }
        assert!(collect(Kind::Birthday, &flat, day(2026, 11, 26), day(2026, 12, 31)).is_empty());
    }

    /// CG3: a range over New Year finds birthdays of both years.
    #[test]
    fn a_range_over_new_year_covers_both_years() {
        let flat = [
            resident(1, Some(day(2000, 12, 30)), day(2020, 1, 1), None),
            resident(2, Some(day(2000, 1, 2)), day(2020, 1, 1), None),
        ];
        let found = collect(Kind::Birthday, &flat, day(2026, 12, 28), day(2027, 1, 5));
        assert_eq!(
            ages(&found),
            [(day(2026, 12, 30), 26), (day(2027, 1, 2), 27)]
        );
    }

    /// CG4: no birth date, no birthday.
    #[test]
    fn nobody_without_a_birth_date() {
        let flat = [resident(1, None, day(2024, 1, 1), None)];
        assert!(collect(Kind::Birthday, &flat, day(2026, 1, 1), day(2026, 12, 31)).is_empty());
    }

    /// CG5: only residents living in the flat on the day.
    #[test]
    fn only_residents_living_in_the_flat_on_that_day() {
        let born = Some(day(1998, 6, 15));
        let flat = [
            // Moves in after the birthday.
            resident(1, born, day(2026, 6, 16), None),
            // The exit day is free.
            resident(2, born, day(2024, 1, 1), Some(day(2026, 6, 15))),
            // Lives there on the day.
            resident(3, born, day(2024, 1, 1), Some(day(2026, 6, 16))),
            // Moves in on the day itself.
            resident(4, born, day(2026, 6, 15), None),
        ];
        let found = collect(Kind::Birthday, &flat, day(2026, 6, 1), day(2026, 6, 30));
        let who: Vec<_> = found.iter().map(|e| e.resident.unwrap()).collect();
        assert_eq!(who, [flat[2].id, flat[3].id]);
    }

    /// CG6: 29 February is celebrated on 28 February in common years.
    #[test]
    fn leap_day_births_celebrate_on_the_28th_in_common_years() {
        let flat = [resident(1, Some(day(2000, 2, 29)), day(2020, 1, 1), None)];
        assert_eq!(
            ages(&collect(
                Kind::Birthday,
                &flat,
                day(2026, 2, 1),
                day(2026, 3, 31)
            )),
            [(day(2026, 2, 28), 26)]
        );
        assert_eq!(
            ages(&collect(
                Kind::Birthday,
                &flat,
                day(2028, 2, 1),
                day(2028, 3, 31)
            )),
            [(day(2028, 2, 29), 28)]
        );
    }

    /// CG7: the year of birth is not a birthday.
    #[test]
    fn no_birthday_before_the_first_one() {
        let flat = [resident(1, Some(day(2026, 3, 1)), day(2026, 3, 1), None)];
        assert!(collect(Kind::Birthday, &flat, day(2026, 1, 1), day(2026, 12, 31)).is_empty());
        assert_eq!(
            collect(Kind::Birthday, &flat, day(2027, 1, 1), day(2027, 12, 31)).len(),
            1
        );
    }

    #[test]
    fn stored_kinds_have_no_derived_entries() {
        let flat = [resident(1, Some(day(1998, 11, 25)), day(2024, 1, 1), None)];
        for kind in [Kind::Todo, Kind::Absence] {
            assert!(collect(kind, &flat, day(2026, 1, 1), day(2026, 12, 31)).is_empty());
        }
    }
}
