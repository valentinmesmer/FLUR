// SPDX-License-Identifier: MIT

//! Configuration of a weather instance and its semantic validation (concept doc `module-weather`).

use flur_module_api::{JsonPath, ValidationErrors};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::integration::Coordinates;

/// Current config version (rule C7).
pub const CONFIG_VERSION: u32 = 1;

/// Shortest refresh interval in seconds (polling floor for the shared external service).
pub const MIN_REFRESH_SECONDS: u32 = 300;

/// Longest refresh interval in seconds.
pub const MAX_REFRESH_SECONDS: u32 = 1800;

/// Longest accepted display text (location name).
pub(crate) const MAX_TEXT: usize = 80;

/// The place to show the weather for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Location {
    /// Display name of the place (display only).
    pub name: String,
    /// Latitude in degrees, -90 to 90. Rounded to two decimals (about 1 km) before it is sent
    /// to the weather service (rule WE1).
    #[schemars(range(min = -90.0, max = 90.0))]
    pub latitude: f64,
    /// Longitude in degrees, -180 to 180. Rounded like the latitude.
    #[schemars(range(min = -180.0, max = 180.0))]
    pub longitude: f64,
}

/// What the weather widget shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Place to show the weather for.
    pub location: Location,
    /// How often the widget refreshes, in seconds; also the cache time.
    #[serde(default = "default_refresh")]
    #[schemars(range(min = 300, max = 1800))]
    pub refresh_seconds: u32,
}

fn default_refresh() -> u32 {
    600
}

impl Default for Config {
    fn default() -> Self {
        Self {
            location: Location {
                name: "München".to_owned(),
                latitude: 48.14,
                longitude: 11.58,
            },
            refresh_seconds: default_refresh(),
        }
    }
}

impl Config {
    /// The configured place as validated, rounded coordinates, or `None` when out of range.
    #[must_use]
    pub fn coordinates(&self) -> Option<Coordinates> {
        Coordinates::new(self.location.latitude, self.location.longitude).ok()
    }

    /// Semantic validation (no IO). Codes: `out_of_range`, `empty`, `too_long`.
    ///
    /// # Errors
    /// All violations with their JSON paths (rule C4).
    pub fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let location = JsonPath::root().key("location");

        let name = &self.location.name;
        if name.trim().is_empty() {
            errors.push(location.clone().key("name").as_str(), "empty");
        } else if name.chars().count() > MAX_TEXT {
            errors.push(location.clone().key("name").as_str(), "too_long");
        }

        if !in_range(self.location.latitude, 90.0) {
            errors.push(location.clone().key("latitude").as_str(), "out_of_range");
        }
        if !in_range(self.location.longitude, 180.0) {
            errors.push(location.key("longitude").as_str(), "out_of_range");
        }

        if !(MIN_REFRESH_SECONDS..=MAX_REFRESH_SECONDS).contains(&self.refresh_seconds) {
            errors.push("refresh_seconds", "out_of_range");
        }

        errors.into_result()
    }
}

/// `true` for a finite value within `-limit..=limit`.
fn in_range(value: f64, limit: f64) -> bool {
    value.is_finite() && (-limit..=limit).contains(&value)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn codes(config: &Config) -> Vec<(String, String)> {
        config
            .validate()
            .err()
            .map(|e| {
                e.errors()
                    .iter()
                    .map(|f| (f.path.clone(), f.code.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn default_is_valid() {
        assert!(Config::default().validate().is_ok());
    }

    #[test]
    fn minimal_config_gets_defaults() {
        let cfg: Config = serde_json::from_value(json!({
            "location": { "name": "Berlin", "latitude": 52.52, "longitude": 13.4 }
        }))
        .unwrap();
        assert_eq!(cfg.refresh_seconds, 600);
        assert!(cfg.validate().is_ok());
    }

    /// WG2: out-of-range numbers are rejected at their paths.
    #[test]
    fn wg2_out_of_range_values_are_rejected() {
        let mut cfg = Config::default();
        cfg.location.latitude = 91.0;
        cfg.location.longitude = -181.0;
        cfg.refresh_seconds = 299;
        assert_eq!(
            codes(&cfg),
            vec![
                ("location.latitude".into(), "out_of_range".into()),
                ("location.longitude".into(), "out_of_range".into()),
                ("refresh_seconds".into(), "out_of_range".into()),
            ]
        );
        cfg.refresh_seconds = 1801;
        assert_eq!(
            codes(&cfg).last(),
            Some(&("refresh_seconds".to_owned(), "out_of_range".to_owned()))
        );
    }

    #[test]
    fn numeric_bounds_are_inclusive() {
        for (lat, lon, refresh) in [(-90.0, -180.0, 300), (90.0, 180.0, 1800)] {
            let mut cfg = Config::default();
            cfg.location.latitude = lat;
            cfg.location.longitude = lon;
            cfg.refresh_seconds = refresh;
            assert!(cfg.validate().is_ok(), "{lat} {lon} {refresh}");
            assert!(cfg.coordinates().is_some());
        }
    }

    #[test]
    fn not_a_number_is_rejected() {
        let mut cfg = Config::default();
        cfg.location.latitude = f64::NAN;
        cfg.location.longitude = f64::INFINITY;
        assert_eq!(
            codes(&cfg),
            vec![
                ("location.latitude".into(), "out_of_range".into()),
                ("location.longitude".into(), "out_of_range".into()),
            ]
        );
        assert!(cfg.coordinates().is_none());
    }

    #[test]
    fn name_is_checked() {
        let mut cfg = Config::default();
        cfg.location.name = "  ".to_owned();
        assert_eq!(codes(&cfg), vec![("location.name".into(), "empty".into())]);
        cfg.location.name = "x".repeat(81);
        assert_eq!(
            codes(&cfg),
            vec![("location.name".into(), "too_long".into())]
        );
        cfg.location.name = "x".repeat(80);
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn unknown_fields_are_rejected() {
        assert!(
            serde_json::from_value::<Config>(json!({
                "location": { "name": "x", "latitude": 1.0, "longitude": 1.0, "url": "https://evil" }
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<Config>(json!({
                "location": { "name": "x", "latitude": 1.0, "longitude": 1.0 },
                "api_key": "secret"
            }))
            .is_err()
        );
    }
}
