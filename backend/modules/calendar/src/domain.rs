// SPDX-License-Identifier: MIT

//! Pure rules of the calendar: what an entry is and when a stored one is valid (concept doc
//! `module-calendar`, rules CA1–CA4). No IO.

use chrono::NaiveDate;
use flur_module_api::{ResidentId, ResidentSummary, ValidationErrors};
use uuid::Uuid;

use crate::kind::{Kind, Slot};
use crate::recurrence::Recurrence;

/// Longest title in characters.
pub const MAX_TITLE_CHARS: usize = 100;
/// Longest entry and longest queried range in days (both ends included).
pub const MAX_DAYS: i64 = 366;

/// One calendar entry, stored or derived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The stored row; `None` for a derived entry.
    pub id: Option<Uuid>,
    /// What it is.
    pub kind: Kind,
    /// The text, if the kind has one.
    pub title: Option<String>,
    /// First day.
    pub starts_on: NaiveDate,
    /// Last day (the same as `starts_on` for a single day).
    pub ends_on: NaiveDate,
    /// The resident it belongs to.
    pub resident: Option<ResidentId>,
    /// Age turned (birthdays).
    pub age: Option<u16>,
    /// The day a todo was ticked off.
    pub done_on: Option<NaiveDate>,
    /// The series this entry is an occurrence of, with its rule.
    pub recurrence: Option<Series>,
}

/// The series an occurrence belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Series {
    /// Series id.
    pub id: Uuid,
    /// Its rule.
    pub rule: Recurrence,
}

/// What a person entered: the fields of a stored entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// What it is.
    pub kind: Kind,
    /// The text.
    pub title: Option<String>,
    /// The resident it belongs to.
    pub resident: Option<ResidentId>,
    /// First day.
    pub starts_on: NaiveDate,
    /// Last day.
    pub ends_on: NaiveDate,
}

impl Draft {
    /// Checks the draft against the shape of its kind (rule CA1) and returns it cleaned: the
    /// title trimmed, an empty title gone.
    ///
    /// # Errors
    /// All violations. Codes: `required`, `not_allowed`, `out_of_range`.
    pub fn check(mut self) -> Result<Self, ValidationErrors> {
        let Some(shape) = self.kind.shape() else {
            return Err(ValidationErrors::single("kind", "not_allowed"));
        };
        let mut errors = ValidationErrors::new();

        self.title = self
            .title
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        match (shape.title, &self.title) {
            (Slot::Required, None) => errors.push("title", "required"),
            (Slot::Forbidden, Some(_)) => errors.push("title", "not_allowed"),
            (_, Some(text)) if text.chars().count() > MAX_TITLE_CHARS => {
                errors.push("title", "out_of_range");
            }
            _ => {}
        }
        match (shape.resident, self.resident) {
            (Slot::Required, None) => errors.push("resident_id", "required"),
            (Slot::Forbidden, Some(_)) => errors.push("resident_id", "not_allowed"),
            _ => {}
        }
        if !shape.spans_days && self.ends_on != self.starts_on {
            errors.push("ends_on", "not_allowed");
        } else if self.ends_on < self.starts_on
            || (self.ends_on - self.starts_on).num_days() >= MAX_DAYS
        {
            errors.push("ends_on", "out_of_range");
        }
        errors.into_result().map(|()| self)
    }
}

/// `true` if `resident` lives in the flat on `day`: `entry_date ≤ day < exit_date`, the exit day
/// is free (rule CA7).
#[must_use]
pub fn lives_in_flat(resident: &ResidentSummary, day: NaiveDate) -> bool {
    resident.entry_date <= day && resident.exit_date.is_none_or(|exit| day < exit)
}

/// Checks the range of a query: `from` ≤ `to`, at most [`MAX_DAYS`] days (rule CA5).
///
/// # Errors
/// `out_of_range` at `to`.
pub fn check_range(from: NaiveDate, to: NaiveDate) -> Result<(), ValidationErrors> {
    if to < from || (to - from).num_days() >= MAX_DAYS {
        return Err(ValidationErrors::single("to", "out_of_range"));
    }
    Ok(())
}

/// Orders entries for display: by first day, then kind, then text and resident (rule CA6).
pub fn sort(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        (a.starts_on, a.kind, &a.title, a.resident, a.id).cmp(&(
            b.starts_on,
            b.kind,
            &b.title,
            b.resident,
            b.id,
        ))
    });
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    fn resident() -> Option<ResidentId> {
        Some(ResidentId::from_uuid(Uuid::from_u128(1)))
    }

    fn todo(title: Option<&str>, to: NaiveDate) -> Draft {
        Draft {
            kind: Kind::Todo,
            title: title.map(str::to_owned),
            resident: None,
            starts_on: day(11, 20),
            ends_on: to,
        }
    }

    fn absence(title: Option<&str>, who: Option<ResidentId>, to: NaiveDate) -> Draft {
        Draft {
            kind: Kind::Absence,
            title: title.map(str::to_owned),
            resident: who,
            starts_on: day(11, 20),
            ends_on: to,
        }
    }

    fn first_error(result: Result<Draft, ValidationErrors>) -> (String, String) {
        let errors = result.unwrap_err();
        let first = &errors.errors()[0];
        (first.path.clone(), first.code.clone())
    }

    #[test]
    fn a_todo_needs_a_title_and_one_day() {
        let ok = todo(Some("  Altglas wegbringen "), day(11, 20))
            .check()
            .unwrap();
        assert_eq!(ok.title.as_deref(), Some("Altglas wegbringen"));
        assert_eq!(
            first_error(todo(None, day(11, 20)).check()),
            ("title".into(), "required".into())
        );
        assert_eq!(
            first_error(todo(Some("   "), day(11, 20)).check()),
            ("title".into(), "required".into())
        );
        assert_eq!(
            first_error(todo(Some("x"), day(11, 21)).check()),
            ("ends_on".into(), "not_allowed".into())
        );
    }

    #[test]
    fn a_todo_belongs_to_the_flat() {
        let mut draft = todo(Some("x"), day(11, 20));
        draft.resident = resident();
        assert_eq!(
            first_error(draft.check()),
            ("resident_id".into(), "not_allowed".into())
        );
    }

    #[test]
    fn an_absence_needs_a_resident_and_may_have_a_note() {
        let ok = absence(Some(" "), resident(), day(11, 27)).check().unwrap();
        assert_eq!(ok.title, None);
        assert_eq!(
            first_error(absence(None, None, day(11, 27)).check()),
            ("resident_id".into(), "required".into())
        );
    }

    #[rstest]
    #[case(day(11, 20), true)]
    #[case(day(11, 19), false)]
    fn an_absence_does_not_end_before_it_starts(#[case] end: NaiveDate, #[case] valid: bool) {
        assert_eq!(absence(None, resident(), end).check().is_ok(), valid);
    }

    #[rstest]
    #[case(365, true)]
    #[case(366, false)]
    fn an_absence_lasts_at_most_a_year(#[case] extra_days: i64, #[case] valid: bool) {
        let end = day(11, 20) + chrono::Days::new(extra_days as u64);
        assert_eq!(absence(None, resident(), end).check().is_ok(), valid);
    }

    #[test]
    fn titles_are_bounded_in_characters() {
        let long = "ä".repeat(MAX_TITLE_CHARS + 1);
        assert_eq!(
            first_error(todo(Some(&long), day(11, 20)).check()),
            ("title".into(), "out_of_range".into())
        );
        assert!(
            todo(Some(&"ä".repeat(MAX_TITLE_CHARS)), day(11, 20))
                .check()
                .is_ok()
        );
    }

    #[test]
    fn a_derived_kind_cannot_be_entered() {
        let draft = Draft {
            kind: Kind::Birthday,
            title: None,
            resident: resident(),
            starts_on: day(11, 20),
            ends_on: day(11, 20),
        };
        assert_eq!(
            first_error(draft.check()),
            ("kind".into(), "not_allowed".into())
        );
    }

    #[test]
    fn all_violations_come_back_together() {
        let errors = absence(Some(&"x".repeat(101)), None, day(11, 19))
            .check()
            .unwrap_err();
        let paths: Vec<_> = errors.errors().iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["title", "resident_id", "ends_on"]);
    }

    #[rstest]
    #[case(day(11, 1), day(11, 30), true)]
    #[case(day(11, 1), day(11, 1), true)]
    #[case(day(11, 2), day(11, 1), false)]
    fn the_range_is_ordered(#[case] from: NaiveDate, #[case] to: NaiveDate, #[case] valid: bool) {
        assert_eq!(check_range(from, to).is_ok(), valid);
    }

    #[test]
    fn the_range_is_at_most_a_year() {
        let from = day(1, 1);
        assert!(check_range(from, from + chrono::Days::new(365)).is_ok());
        assert!(check_range(from, from + chrono::Days::new(366)).is_err());
    }

    #[test]
    fn entries_sort_by_day_then_kind() {
        let entry = |kind, month, d, title: &str| Entry {
            id: None,
            kind,
            title: Some(title.to_owned()),
            starts_on: day(month, d),
            ends_on: day(month, d),
            resident: None,
            age: None,
            done_on: None,
            recurrence: None,
        };
        let mut entries = vec![
            entry(Kind::Absence, 11, 20, "a"),
            entry(Kind::Todo, 11, 21, "b"),
            entry(Kind::Todo, 11, 20, "z"),
            entry(Kind::Todo, 11, 20, "c"),
        ];
        sort(&mut entries);
        let order: Vec<_> = entries
            .iter()
            .map(|e| (e.starts_on.to_string(), e.title.clone().unwrap()))
            .collect();
        assert_eq!(
            order,
            [
                ("2026-11-20".into(), "c".into()),
                ("2026-11-20".into(), "z".into()),
                ("2026-11-20".into(), "a".into()),
                ("2026-11-21".into(), "b".into()),
            ]
        );
    }
}
