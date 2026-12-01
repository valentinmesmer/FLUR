// SPDX-License-Identifier: MIT

//! The kinds of calendar entries and what each of them looks like (concept doc `module-calendar`).
//!
//! A kind is either *stored* (people enter it; the [`Shape`] says which fields it uses) or
//! *derived* (computed from core data, read-only; see [`crate::derived`]). A new kind is one
//! variant here plus, for a stored kind, its shape, or, for a derived kind, its function in
//! [`crate::derived`].

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What an entry is.
///
/// The order is the order in lists on the same day.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A task of the flat with a day; can be ticked off.
    Todo,
    /// A resident's birthday. Derived from the profile, read-only.
    Birthday,
    /// A resident is away for some days.
    Absence,
}

/// Whether an entry of a kind uses a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    /// The field must be given.
    Required,
    /// The field may be given.
    Optional,
    /// The field must not be given.
    Forbidden,
}

/// The fields of a stored kind; the form of the frontend is built from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Shape {
    /// The text of the entry (what to do, why someone is away).
    pub title: Slot,
    /// The resident the entry belongs to. `Forbidden` = shared by the flat.
    pub resident: Slot,
    /// `true` if the entry can last several days; otherwise it is one day.
    pub spans_days: bool,
    /// `true` if the entry can be ticked off.
    pub completable: bool,
    /// `true` if the entry can repeat (a series of occurrences).
    pub repeatable: bool,
}

impl Kind {
    /// Every kind, in list order.
    pub const ALL: [Kind; 3] = [Kind::Todo, Kind::Birthday, Kind::Absence];

    /// Every kind as a set (the default config).
    #[must_use]
    pub fn all() -> BTreeSet<Kind> {
        Self::ALL.into_iter().collect()
    }

    /// The stable key stored in the database, the same as in the API.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Birthday => "birthday",
            Self::Absence => "absence",
        }
    }

    /// The kind of a stored key, `None` for a key this version does not know.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// The fields of a stored kind; `None` for a derived kind, which nobody can enter.
    #[must_use]
    pub fn shape(self) -> Option<Shape> {
        match self {
            Self::Todo => Some(Shape {
                title: Slot::Required,
                resident: Slot::Forbidden,
                spans_days: false,
                completable: true,
                repeatable: true,
            }),
            Self::Absence => Some(Shape {
                title: Slot::Optional,
                resident: Slot::Required,
                spans_days: true,
                completable: false,
                repeatable: false,
            }),
            Self::Birthday => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_match_serde() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_key(kind.key()), Some(kind));
            assert_eq!(
                serde_json::to_value(kind).unwrap(),
                serde_json::json!(kind.key())
            );
        }
        assert_eq!(Kind::from_key("party"), None);
    }

    #[test]
    fn only_todos_and_absences_are_stored() {
        let stored: Vec<_> = Kind::ALL
            .into_iter()
            .filter(|kind| kind.shape().is_some())
            .collect();
        assert_eq!(stored, [Kind::Todo, Kind::Absence]);
    }

    #[test]
    fn todos_are_shared_and_absences_belong_to_a_resident() {
        let todo = Kind::Todo.shape().unwrap();
        assert_eq!(todo.resident, Slot::Forbidden);
        assert!(todo.completable && todo.repeatable && !todo.spans_days);
        let absence = Kind::Absence.shape().unwrap();
        assert_eq!(absence.resident, Slot::Required);
        assert!(!absence.completable && !absence.repeatable && absence.spans_days);
    }
}
