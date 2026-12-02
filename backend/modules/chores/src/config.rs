// SPDX-License-Identifier: MIT

//! Configuration of a chores instance: the plan (concept doc `module-chores`).

use std::collections::HashSet;

use flur_module_api::{JsonPath, ValidationErrors};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Current config version (rule C7).
pub const CONFIG_VERSION: u32 = 1;

/// Longest round in days (eight weeks).
pub const MAX_LENGTH_DAYS: u8 = 56;
/// Longest catch-up window in days.
pub const MAX_CATCH_UP_DAYS: u8 = 28;
/// Most tasks of one plan.
pub const MAX_TASKS: usize = 50;
/// Most tasks one person gets per round.
pub const MAX_TASKS_PER_PERSON: u8 = 10;
/// Longest gap between two rounds of a task.
pub const MAX_EVERY_PERIODS: u8 = 52;

/// The cleaning plan: the rhythm of the rounds and the tasks.
///
/// Every field has a default, so `{}` is a valid, empty plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Day of the week a round starts on. Rounds of 7, 14, … days always start on this day.
    #[serde(default = "default_start_weekday")]
    pub start_weekday: Weekday,
    /// Length of a round in days, 1–56 (7 = from Wednesday to the next Tuesday).
    #[serde(default = "default_length_days")]
    #[schemars(range(min = 1, max = 56))]
    pub length_days: u8,
    /// How many days after a round its tasks can still be done, 0–28 (0 = no catching up). Counted
    /// from the first day of the next round.
    #[serde(default = "default_catch_up_days")]
    #[schemars(range(min = 0, max = 28))]
    pub catch_up_days: u8,
    /// How many of the tasks due every round one person gets at most, 1–10. With more tasks than
    /// places (people × this number) tasks take turns sitting out.
    #[serde(default = "one")]
    #[schemars(range(min = 1, max = 10))]
    pub tasks_per_person: u8,
    /// The tasks, in the order they are handed out.
    #[serde(default)]
    pub tasks: Vec<Task>,
}

fn default_start_weekday() -> Weekday {
    Weekday::Monday
}

fn default_length_days() -> u8 {
    7
}

fn default_catch_up_days() -> u8 {
    2
}

impl Default for Config {
    /// Weeks from Monday, two days to catch up, no tasks yet.
    fn default() -> Self {
        Self {
            start_weekday: default_start_weekday(),
            length_days: default_length_days(),
            catch_up_days: default_catch_up_days(),
            tasks_per_person: 1,
            tasks: Vec::new(),
        }
    }
}

/// Day of the week on which a round starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    /// Monday.
    Monday,
    /// Tuesday.
    Tuesday,
    /// Wednesday.
    Wednesday,
    /// Thursday.
    Thursday,
    /// Friday.
    Friday,
    /// Saturday.
    Saturday,
    /// Sunday.
    Sunday,
}

impl Weekday {
    /// The `chrono` weekday.
    #[must_use]
    pub fn to_chrono(self) -> chrono::Weekday {
        match self {
            Self::Monday => chrono::Weekday::Mon,
            Self::Tuesday => chrono::Weekday::Tue,
            Self::Wednesday => chrono::Weekday::Wed,
            Self::Thursday => chrono::Weekday::Thu,
            Self::Friday => chrono::Weekday::Fri,
            Self::Saturday => chrono::Weekday::Sat,
            Self::Sunday => chrono::Weekday::Sun,
        }
    }
}

/// One task of the plan. It goes to the next person each time; `every_periods` says how often.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Task {
    /// Stable key (`[a-z0-9-]{1,40}`, unique). Done tasks refer to it.
    pub key: String,
    /// Name shown to the flat, 1–60 characters.
    pub name: String,
    /// What belongs to the task, up to 200 characters.
    #[serde(default)]
    pub description: Option<String>,
    /// The task is due every n-th round, 1–52 (1 = every round).
    #[serde(default = "one")]
    #[schemars(range(min = 1, max = 52))]
    pub every_periods: u8,
}

fn one() -> u8 {
    1
}

/// `true` for `[a-z0-9-]{1,40}`.
fn is_valid_key(key: &str) -> bool {
    (1..=40).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Config {
    /// Semantic validation without IO. Codes: `out_of_range`, `invalid_format`, `required`,
    /// `duplicate`, `too_many`.
    ///
    /// # Errors
    /// All violations with their JSON paths (rule C4).
    pub fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        if !(1..=MAX_LENGTH_DAYS).contains(&self.length_days) {
            errors.push("length_days", "out_of_range");
        }
        if self.catch_up_days > MAX_CATCH_UP_DAYS {
            errors.push("catch_up_days", "out_of_range");
        }
        if !(1..=MAX_TASKS_PER_PERSON).contains(&self.tasks_per_person) {
            errors.push("tasks_per_person", "out_of_range");
        }
        if self.tasks.len() > MAX_TASKS {
            errors.push("tasks", "too_many");
        }
        let mut keys = HashSet::new();
        for (index, task) in self.tasks.iter().enumerate() {
            let path = JsonPath::root().key("tasks").index(index);
            task.validate(path.clone(), &mut errors);
            if !keys.insert(task.key.as_str()) {
                errors.push(path.key("key"), "duplicate");
            }
        }
        errors.into_result()
    }
}

impl Task {
    fn validate(&self, path: JsonPath, errors: &mut ValidationErrors) {
        if !is_valid_key(&self.key) {
            errors.push(path.clone().key("key"), "invalid_format");
        }
        let name = self.name.trim();
        if name.is_empty() {
            errors.push(path.clone().key("name"), "required");
        } else if name.chars().count() > 60 {
            errors.push(path.clone().key("name"), "out_of_range");
        }
        if self
            .description
            .as_ref()
            .is_some_and(|text| text.trim().chars().count() > 200)
        {
            errors.push(path.clone().key("description"), "out_of_range");
        }
        if !(1..=MAX_EVERY_PERIODS).contains(&self.every_periods) {
            errors.push(path.key("every_periods"), "out_of_range");
        }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use serde_json::json;

    use super::*;

    fn task(key: &str) -> Task {
        Task {
            key: key.to_owned(),
            name: "Küche".to_owned(),
            description: None,
            every_periods: 1,
        }
    }

    fn config(tasks: Vec<Task>) -> Config {
        Config {
            tasks,
            ..Config::default()
        }
    }

    fn first_error(config: &Config) -> (String, String) {
        let errors = config.validate().unwrap_err();
        let first = &errors.errors()[0];
        (first.path.clone(), first.code.clone())
    }

    #[test]
    fn empty_object_yields_the_defaults() {
        let cfg: Config = serde_json::from_value(json!({})).unwrap();
        assert_eq!(cfg, Config::default());
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn defaults_are_one_week_from_monday_with_two_days_catch_up() {
        let cfg = Config::default();
        assert_eq!(cfg.start_weekday, Weekday::Monday);
        assert_eq!((cfg.length_days, cfg.catch_up_days), (7, 2));
    }

    #[test]
    fn unknown_fields_are_rejected() {
        assert!(serde_json::from_value::<Config>(json!({ "task": [] })).is_err());
        assert!(
            serde_json::from_value::<Config>(
                json!({ "tasks": [{ "key": "a", "name": "A", "x": 1 }] })
            )
            .is_err()
        );
    }

    #[test]
    fn a_task_needs_only_key_and_name() {
        let cfg: Config =
            serde_json::from_value(json!({ "tasks": [{ "key": "kitchen", "name": "Küche" }] }))
                .unwrap();
        assert_eq!(cfg.tasks[0], task("kitchen"));
        assert!(cfg.validate().is_ok());
    }

    #[rstest]
    #[case(0, 2, false)]
    #[case(1, 0, true)]
    #[case(56, 28, true)]
    #[case(57, 2, false)]
    #[case(7, 29, false)]
    fn rhythm_is_bounded(#[case] length: u8, #[case] catch_up: u8, #[case] valid: bool) {
        let cfg = Config {
            length_days: length,
            catch_up_days: catch_up,
            ..Config::default()
        };
        assert_eq!(cfg.validate().is_ok(), valid);
    }

    #[test]
    fn keys_must_be_unique_and_well_formed() {
        let cfg = config(vec![task("kitchen"), task("kitchen")]);
        assert_eq!(
            first_error(&cfg),
            ("tasks[1].key".into(), "duplicate".into())
        );
        for bad in ["", "Küche", "a b", "UPPER", &"x".repeat(41)] {
            assert_eq!(
                first_error(&config(vec![task(bad)])),
                ("tasks[0].key".into(), "invalid_format".into()),
                "key {bad:?}"
            );
        }
    }

    #[test]
    fn name_is_required_and_bounded() {
        let mut blank = task("a");
        blank.name = "   ".into();
        assert_eq!(
            first_error(&config(vec![blank])),
            ("tasks[0].name".into(), "required".into())
        );
        let mut long = task("a");
        long.name = "x".repeat(61);
        assert_eq!(
            first_error(&config(vec![long])),
            ("tasks[0].name".into(), "out_of_range".into())
        );
    }

    #[rstest]
    #[case(1, true)]
    #[case(4, true)]
    #[case(52, true)]
    #[case(0, false)]
    #[case(53, false)]
    fn frequency_is_bounded(#[case] every: u8, #[case] valid: bool) {
        let mut t = task("a");
        t.every_periods = every;
        assert_eq!(config(vec![t]).validate().is_ok(), valid);
    }

    #[rstest]
    #[case(1, true)]
    #[case(10, true)]
    #[case(0, false)]
    #[case(11, false)]
    fn tasks_per_person_is_bounded(#[case] count: u8, #[case] valid: bool) {
        let cfg = Config {
            tasks_per_person: count,
            ..Config::default()
        };
        assert_eq!(cfg.validate().is_ok(), valid);
    }

    #[test]
    fn too_many_tasks_are_rejected() {
        let tasks = (0..=MAX_TASKS).map(|i| task(&format!("t{i}"))).collect();
        assert_eq!(
            first_error(&config(tasks)),
            ("tasks".into(), "too_many".into())
        );
    }

    #[test]
    fn weekday_round_trips_through_serde() {
        assert_eq!(
            serde_json::from_value::<Weekday>(json!("wednesday")).unwrap(),
            Weekday::Wednesday
        );
    }
}
