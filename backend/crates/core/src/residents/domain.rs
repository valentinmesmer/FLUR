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
    /// E10: a new stay starts while the resident still lives in the flat (open stay).
    AlreadyLiving,
    /// E10: a new stay overlaps an earlier or later stay.
    OverlapsStay,
    /// E6: a resident always has at least one stay.
    NoStay,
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

/// E10: a new stay starting on `entry` must not overlap the existing stays, so every one of
/// them has to end on or before `entry` (the exit day itself is free).
///
/// # Errors
/// [`DomainError::AlreadyLiving`] while a stay is open, [`DomainError::OverlapsStay`] otherwise.
pub fn validate_new_stay(existing: &[Stay], entry: NaiveDate) -> Result<(), DomainError> {
    if existing.iter().any(|stay| stay.exit.is_none()) {
        return Err(DomainError::AlreadyLiving);
    }
    if existing
        .iter()
        .any(|stay| stay.exit.is_some_and(|exit| exit > entry))
    {
        return Err(DomainError::OverlapsStay);
    }
    Ok(())
}

/// E6: the stays of a resident after an edit. Sorted by entry day, every stay valid (B5), each
/// one ends on or before the next one starts (the exit day itself is free), so only the last
/// one may be open.
///
/// # Errors
/// [`DomainError::NoStay`], [`DomainError::ExitBeforeEntry`], [`DomainError::OverlapsStay`].
pub fn validate_stays(stays: &[Stay]) -> Result<(), DomainError> {
    if stays.is_empty() {
        return Err(DomainError::NoStay);
    }
    stays.iter().try_for_each(validate_stay)?;
    let overlapping = stays
        .windows(2)
        .any(|pair| pair[0].exit.is_none_or(|exit| exit > pair[1].entry));
    if overlapping {
        return Err(DomainError::OverlapsStay);
    }
    Ok(())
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

    /// E10: a resident can move in again once the previous stay is over, never during one.
    #[test]
    fn new_stay_golden_cases() {
        let past = Stay {
            entry: d(2026, 1, 1),
            exit: Some(d(2026, 6, 1)),
        };
        // Back after the move-out, also on the exit day itself.
        assert_eq!(validate_new_stay(&[past], d(2026, 6, 1)), Ok(()));
        assert_eq!(validate_new_stay(&[past], d(2026, 9, 1)), Ok(()));
        // Overlap with the earlier stay.
        assert_eq!(
            validate_new_stay(&[past], d(2026, 5, 31)),
            Err(DomainError::OverlapsStay)
        );
        // Still living there.
        let open = Stay {
            entry: d(2026, 7, 1),
            exit: None,
        };
        assert_eq!(
            validate_new_stay(&[past, open], d(2027, 1, 1)),
            Err(DomainError::AlreadyLiving)
        );
        // A new stay starting before a later stay is an overlap, too.
        let later = Stay {
            entry: d(2027, 1, 1),
            exit: Some(d(2027, 6, 1)),
        };
        assert_eq!(
            validate_new_stay(&[past, later], d(2026, 9, 1)),
            Err(DomainError::OverlapsStay)
        );
    }

    /// E6: edited stays stay ordered, valid and free of overlaps.
    #[test]
    fn edited_stays_golden_cases() {
        let past = Stay {
            entry: d(2026, 1, 1),
            exit: Some(d(2026, 6, 1)),
        };
        let open = Stay {
            entry: d(2026, 6, 1),
            exit: None,
        };
        assert_eq!(validate_stays(&[past, open]), Ok(()));
        assert_eq!(validate_stays(&[open]), Ok(()));
        assert_eq!(validate_stays(&[]), Err(DomainError::NoStay));
        // The exit day of one stay may be the entry day of the next, not later.
        let early = Stay {
            entry: d(2026, 5, 31),
            exit: None,
        };
        assert_eq!(
            validate_stays(&[past, early]),
            Err(DomainError::OverlapsStay)
        );
        // Only the last stay may be open.
        assert_eq!(
            validate_stays(&[
                open,
                Stay {
                    entry: d(2027, 1, 1),
                    exit: None
                }
            ]),
            Err(DomainError::OverlapsStay)
        );
        let backwards = Stay {
            entry: d(2026, 6, 2),
            exit: Some(d(2026, 6, 1)),
        };
        assert_eq!(
            validate_stays(&[backwards]),
            Err(DomainError::ExitBeforeEntry)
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
