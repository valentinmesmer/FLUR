// SPDX-License-Identifier: MIT

//! Configuration of a clock instance (concept doc `module-clock`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Current config version. Bump on incompatible changes and add a
/// `migrate_config` step with a test (rule C7).
pub const CONFIG_VERSION: u32 = 1;

/// What the clock widget shows. The time follows the tenant time zone; date and calendar week
/// come with the widget size, not with the config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Show seconds. Without seconds the clock updates on the minute change.
    #[serde(default = "yes")]
    pub show_seconds: bool,
}

fn yes() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self { show_seconds: true }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn empty_object_yields_the_defaults() {
        let cfg: Config = serde_json::from_value(json!({})).unwrap();
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn default_serializes_all_fields() {
        assert_eq!(
            serde_json::to_value(Config::default()).unwrap(),
            json!({ "show_seconds": true })
        );
    }

    #[test]
    fn unknown_fields_are_rejected() {
        assert!(serde_json::from_value::<Config>(json!({ "show_secs": true })).is_err());
    }

    #[test]
    fn wrong_types_are_rejected() {
        assert!(serde_json::from_value::<Config>(json!({ "show_seconds": "yes" })).is_err());
    }
}
