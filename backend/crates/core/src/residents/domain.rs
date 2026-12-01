// SPDX-License-Identifier: MIT

//! Pure residency rules (concept doc `residents`): occupancy and validation
//! E1, E5. No IO; the day "today" is always passed in (rule T1).

use chrono::NaiveDate;

/// A residency as half-open range `[entry, exit)`. `exit = None` means open-ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stay {
    /// First day in the flat.
    pub entry: NaiveDate,
    /// Move-out day, exclusive (the day itself is free); `None` while living there.
    pub exit: Option<NaiveDate>,
}

impl Stay {
    /// `occupies(r, d) = entry <= d && (exit is null || exit > d)` (B1, B2).
    #[must_use]
    pub fn occupies(&self, day: NaiveDate) -> bool {
        self.entry <= day && self.exit.is_none_or(|exit| exit > day)
    }
}

/// Rule violations of the residency domain. Mapped to HTTP errors by the service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainError {
    /// E1: a name is empty after trimming. Carries the JSON path.
    EmptyName(&'static str),
    /// E5 / B5: the exit day lies before the entry day.
    ExitBeforeEntry,
}

/// E1: names must contain a non-blank character.
///
/// # Errors
/// [`DomainError::EmptyName`] with the field name.
pub fn validate_name(field: &'static str, value: &str) -> Result<(), DomainError> {
    if value.trim().is_empty() {
        Err(DomainError::EmptyName(field))
    } else {
        Ok(())
    }
}

/// E5: the exit day defaults to `today` and must not lie before the entry day.
///
/// # Errors
/// [`DomainError::ExitBeforeEntry`].
pub fn resolve_exit(
    today: NaiveDate,
    entry: NaiveDate,
    requested: Option<NaiveDate>,
) -> Result<NaiveDate, DomainError> {
    let exit = requested.unwrap_or(today);
    if exit < entry {
        Err(DomainError::ExitBeforeEntry)
    } else {
        Ok(exit)
    }
}

/// B5 for explicit stays: `exit_date >= entry_date` when an exit is set.
///
/// # Errors
/// [`DomainError::ExitBeforeEntry`].
pub fn validate_stay(stay: &Stay) -> Result<(), DomainError> {
    match stay.exit {
        Some(exit) if exit < stay.entry => Err(DomainError::ExitBeforeEntry),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    /// Golden cases of the concept doc, pure part (B1, B2, B5).
    #[test]
    fn occupancy_golden_cases() {
        // B1: entry 2026-01-01, no exit -> occupies 2026-11-12.
        let open = Stay {
            entry: d(2026, 1, 1),
            exit: None,
        };
        assert!(open.occupies(d(2026, 11, 12)));

        // B2: exit 2026-11-16 -> occupies 15 Nov, not 16 Nov.
        let leaving = Stay {
            entry: d(2026, 1, 1),
            exit: Some(d(2026, 11, 16)),
        };
        assert!(leaving.occupies(d(2026, 11, 15)));
        assert!(!leaving.occupies(d(2026, 11, 16)));
    }

    /// B5: an exit before the entry is rejected (also for a move-out).
    #[test]
    fn exit_before_entry_golden_case() {
        let bad = Stay {
            entry: d(2026, 11, 16),
            exit: Some(d(2026, 11, 15)),
        };
        assert_eq!(validate_stay(&bad), Err(DomainError::ExitBeforeEntry));
        assert_eq!(
            resolve_exit(d(2026, 11, 20), d(2026, 11, 16), Some(d(2026, 11, 15))),
            Err(DomainError::ExitBeforeEntry)
        );
        // E5: the default exit is today.
        assert_eq!(
            resolve_exit(d(2026, 11, 20), d(2026, 11, 16), None),
            Ok(d(2026, 11, 20))
        );
    }

    /// E1: blank names are rejected.
    #[test]
    fn blank_names_are_rejected() {
        assert_eq!(
            validate_name("first_name", "   "),
            Err(DomainError::EmptyName("first_name"))
        );
        assert_eq!(validate_name("last_name", "Mustermann"), Ok(()));
    }
}
