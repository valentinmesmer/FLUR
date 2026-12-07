// SPDX-License-Identifier: MIT

//! Configuration of a shopping list: none (concept doc `module-shopping`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Current config version (rule C7).
pub const CONFIG_VERSION: u32 = 1;

/// The shopping list has no settings; `{}` is its whole configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn empty_object_is_the_config() {
        let cfg: Config = serde_json::from_value(json!({})).unwrap();
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn unknown_fields_are_rejected() {
        assert!(serde_json::from_value::<Config>(json!({ "email": "a@b.c" })).is_err());
    }
}
