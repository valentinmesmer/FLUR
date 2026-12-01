// SPDX-License-Identifier: MIT

//! Configuration of a calendar instance: which kinds of entries it offers (concept doc
//! `module-calendar`).

use std::collections::BTreeSet;

use flur_module_api::ValidationErrors;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::kind::Kind;

/// Current config version (rule C7).
pub const CONFIG_VERSION: u32 = 1;

/// The calendar: the kinds of entries it shows and, where the kind is entered by people, offers.
///
/// Every field has a default, so `{}` is a valid calendar with all kinds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Kinds of entries this calendar shows. Todos and absences are entered by the flat, birthdays
    /// come from the residents' profiles. A kind that is left out is neither shown nor offered.
    #[serde(default = "Kind::all")]
    pub kinds: BTreeSet<Kind>,
}

impl Default for Config {
    /// All kinds.
    fn default() -> Self {
        Self { kinds: Kind::all() }
    }
}

impl Config {
    /// Semantic validation without IO. Every combination of kinds is valid; the check exists so
    /// that a future setting has its place.
    ///
    /// # Errors
    /// All violations with their JSON paths (rule C4).
    pub fn validate(&self) -> Result<(), ValidationErrors> {
        ValidationErrors::new().into_result()
    }

    /// `true` if the calendar offers `kind`.
    #[must_use]
    pub fn has(&self, kind: Kind) -> bool {
        self.kinds.contains(&kind)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn empty_object_yields_all_kinds() {
        let cfg: Config = serde_json::from_value(json!({})).unwrap();
        assert_eq!(cfg, Config::default());
        assert_eq!(cfg.kinds.len(), 3);
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn kinds_are_a_set_in_snake_case() {
        let cfg: Config =
            serde_json::from_value(json!({ "kinds": ["absence", "todo", "todo"] })).unwrap();
        assert!(cfg.has(Kind::Todo) && cfg.has(Kind::Absence) && !cfg.has(Kind::Birthday));
        assert_eq!(
            serde_json::to_value(&cfg).unwrap(),
            json!({ "kinds": ["todo", "absence"] })
        );
    }

    #[test]
    fn no_kind_at_all_is_valid() {
        let cfg: Config = serde_json::from_value(json!({ "kinds": [] })).unwrap();
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn unknown_kinds_and_fields_are_rejected() {
        assert!(serde_json::from_value::<Config>(json!({ "kinds": ["party"] })).is_err());
        assert!(serde_json::from_value::<Config>(json!({ "kind": [] })).is_err());
    }
}
