// SPDX-License-Identifier: MIT

//! Configuration of an expenses instance: the currency of the pot (concept doc
//! `module-expenses`).

use flur_module_api::ValidationErrors;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Current config version (rule C7).
pub const CONFIG_VERSION: u32 = 1;

/// The currencies a pot can use; all have two decimals, so amounts are whole cents everywhere.
pub const CURRENCIES: [&str; 9] = [
    "EUR", "CHF", "GBP", "USD", "PLN", "CZK", "SEK", "NOK", "DKK",
];

/// The pot. Every field has a default, so `{}` is a valid pot in euros.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// ISO 4217 currency of every amount in this pot. Changing it does not convert amounts.
    #[serde(default = "default_currency")]
    #[schemars(extend("enum" = ["EUR", "CHF", "GBP", "USD", "PLN", "CZK", "SEK", "NOK", "DKK"]))]
    pub currency: String,
}

fn default_currency() -> String {
    "EUR".to_owned()
}

impl Default for Config {
    /// Euros.
    fn default() -> Self {
        Self {
            currency: default_currency(),
        }
    }
}

impl Config {
    /// Semantic validation without IO. Code: `invalid_format`.
    ///
    /// # Errors
    /// All violations with their JSON paths (rule C4).
    pub fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        if !CURRENCIES.contains(&self.currency.as_str()) {
            errors.push("currency", "invalid_format");
        }
        errors.into_result()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn empty_object_is_euro() {
        let cfg: Config = serde_json::from_value(json!({})).unwrap();
        assert_eq!(cfg, Config::default());
        assert_eq!(cfg.currency, "EUR");
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn every_supported_currency_is_valid_and_others_are_not() {
        for currency in CURRENCIES {
            let cfg = Config {
                currency: currency.to_owned(),
            };
            assert!(cfg.validate().is_ok(), "{currency}");
        }
        for currency in ["JPY", "eur", "", "EURO"] {
            let errors = Config {
                currency: currency.to_owned(),
            }
            .validate()
            .unwrap_err();
            assert_eq!(errors.errors()[0].path, "currency");
            assert_eq!(errors.errors()[0].code, "invalid_format");
        }
    }

    #[test]
    fn unknown_fields_are_rejected() {
        assert!(serde_json::from_value::<Config>(json!({ "currenc": "EUR" })).is_err());
    }
}
