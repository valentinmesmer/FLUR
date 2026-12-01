// SPDX-License-Identifier: MIT

//! Configuration of a Bring! instance (concept doc `module-bring`).

use flur_module_api::ValidationErrors;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Current config version (rule C7).
pub const CONFIG_VERSION: u32 = 1;

/// One Bring! list of one Bring! account.
///
/// The password is never part of the config: it is the `password` secret of the
/// instance (rule C5), so the config is always safe to display and export (BG5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// E-mail address of the Bring! account.
    pub email: String,
    /// UUID of the Bring! list (picked in the config form via the lists helper).
    pub list_uuid: Uuid,
    /// Also show the recently bought items.
    #[serde(default)]
    pub show_recently: bool,
}

impl Default for Config {
    /// A starting point for the form: the account and the list still have to be filled in,
    /// so the default is deliberately not valid yet (no sensible default for credentials).
    fn default() -> Self {
        Self {
            email: String::new(),
            list_uuid: Uuid::nil(),
            show_recently: false,
        }
    }
}

impl Config {
    /// Semantic validation without IO. Codes: `invalid_format`, `required`.
    ///
    /// # Errors
    /// All violations with their JSON paths (rule C4).
    pub fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        if !is_plausible_email(&self.email) {
            errors.push("email", "invalid_format");
        }
        if self.list_uuid.is_nil() {
            errors.push("list_uuid", "required");
        }
        errors.into_result()
    }
}

/// Cheap shape check (`local@domain.tld`, no whitespace or control characters); the real
/// check is the login at Bring!.
pub(crate) fn is_plausible_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    email.len() <= 254
        && !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use serde_json::json;

    use super::*;

    const UUID: &str = "11111111-2222-3333-4444-555555555555";

    fn valid_config() -> Config {
        Config {
            email: "flat@example.org".to_owned(),
            list_uuid: UUID.parse().unwrap(),
            ..Config::default()
        }
    }

    #[test]
    fn valid_config_passes() {
        assert!(valid_config().validate().is_ok());
    }

    #[test]
    fn the_empty_default_is_not_valid_yet() {
        let errors = Config::default().validate().unwrap_err();
        let paths: Vec<_> = errors.errors().iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["email", "list_uuid"]);
    }

    #[rstest]
    #[case("flat@example.org", true)]
    #[case("a.b+c@sub.example.org", true)]
    #[case("", false)]
    #[case("no-at-sign", false)]
    #[case("@example.org", false)]
    #[case("flat@", false)]
    #[case("flat@localhost", false)]
    #[case("flat@@example.org", false)]
    #[case("fl at@example.org", false)]
    #[case("flat@example.org\n", false)]
    #[case("flat@.org", false)]
    fn email_shape(#[case] email: &str, #[case] valid: bool) {
        let cfg = Config {
            email: email.to_owned(),
            ..valid_config()
        };
        assert_eq!(cfg.validate().is_ok(), valid, "{email:?}");
    }

    #[test]
    fn structural_rules() {
        let ok = json!({ "email": "flat@example.org", "list_uuid": UUID });
        let cfg: Config = serde_json::from_value(ok.clone()).unwrap();
        assert!(!cfg.show_recently);

        // Unknown field (a password has no place in the config), list_uuid not a UUID.
        let mut extra = ok.clone();
        extra["password"] = json!("hunter2");
        assert!(serde_json::from_value::<Config>(extra).is_err());
        let mut bad_uuid = ok;
        bad_uuid["list_uuid"] = json!("not-a-uuid");
        assert!(serde_json::from_value::<Config>(bad_uuid).is_err());
    }

    /// BG5: an exported config has no password field at all.
    #[test]
    fn bg5_export_has_no_password() {
        let exported = serde_json::to_value(valid_config()).unwrap();
        assert!(exported.get("password").is_none());
        assert!(exported.get("password_secret").is_none());
    }
}
