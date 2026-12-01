// SPDX-License-Identifier: MIT

//! Configuration of an analytics instance (concept doc `module-analytics`).

use flur_module_api::ValidationErrors;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Current config version (rule C7).
pub const CONFIG_VERSION: u32 = 1;

// Plain comments on purpose: doc comments on variants make the schema `oneOf`/`const`, which the
// generic config form does not render (it needs a plain `enum`). A new evaluation is one variant
// here, one function in `domain`, one field of the report and one renderer in the frontend.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)] // plain comments, see above
pub enum Section {
    // Share of the tasks each resident did, absences taken into account.
    Participation,
    // Share of the tasks done, per task.
    Tasks,
    // Completions by hour of the day.
    Hours,
    // Completions by day within the round and its catch-up window.
    Delay,
}

impl Section {
    /// All evaluations, in the default order.
    pub const ALL: [Self; 4] = [Self::Participation, Self::Tasks, Self::Hours, Self::Delay];
}

// Plain comments on purpose, see `Section`. Chosen in the view, computed on every request.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)] // plain comments, see above
pub enum Period {
    // Since the latest move-in of any resident.
    #[default]
    SinceMoveIn,
    // The last month.
    Month,
    // The last three months.
    Quarter,
    // The last six months.
    HalfYear,
    // The last twelve months.
    Year,
    // Everything that was recorded.
    All,
}

/// Which evaluations an instance shows. Both fields have defaults, so `{}` is valid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The evaluations to show, in this order; each at most once.
    #[serde(default = "default_sections")]
    #[schemars(length(min = 1))]
    pub sections: Vec<Section>,
    /// The period the view opens with.
    #[serde(default)]
    pub default_period: Period,
}

fn default_sections() -> Vec<Section> {
    Section::ALL.to_vec()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sections: default_sections(),
            default_period: Period::default(),
        }
    }
}

impl Config {
    /// Semantic rules: at least one evaluation, none twice.
    ///
    /// # Errors
    /// `required` for an empty list, `duplicate` for a repeated evaluation.
    pub fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        if self.sections.is_empty() {
            errors.push("sections", "required");
        }
        for (index, section) in self.sections.iter().enumerate() {
            if self.sections[..index].contains(section) {
                errors.push(format!("sections[{index}]"), "duplicate");
            }
        }
        errors.into_result()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_valid_and_shows_everything() {
        let config = Config::default();
        assert!(config.validate().is_ok());
        assert_eq!(config.sections, Section::ALL);
    }

    #[test]
    fn empty_and_repeated_sections_are_rejected() {
        let empty = Config {
            sections: vec![],
            ..Config::default()
        };
        assert_eq!(empty.validate().unwrap_err().errors()[0].path, "sections");
        let twice = Config {
            sections: vec![Section::Hours, Section::Tasks, Section::Hours],
            ..Config::default()
        };
        let errors = twice.validate().unwrap_err();
        assert_eq!(errors.errors()[0].path, "sections[2]");
        assert_eq!(errors.errors()[0].code, "duplicate");
    }

    #[test]
    fn unknown_fields_are_rejected() {
        assert!(serde_json::from_str::<Config>(r#"{"sectoins": []}"#).is_err());
    }
}
