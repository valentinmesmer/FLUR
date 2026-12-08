// SPDX-License-Identifier: MIT

//! Configuration of a transit instance and its semantic validation (concept doc `module-transit`).

use std::collections::BTreeMap;

use flur_module_api::{JsonPath, ValidationErrors};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::integration::StopId;

/// Current config version (rule C7).
pub const CONFIG_VERSION: u32 = 2;

/// Shortest refresh interval in seconds (polling floor for the external service).
pub const MIN_REFRESH_SECONDS: u32 = 60;

/// Longest accepted display text (station name).
const MAX_TEXT: usize = 80;

/// Transport type shared with `mvg`; mapped from the MOTIS `mode` (rule TR1 mapping).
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
#[schema(as = TransitTransportType)]
pub enum TransportType {
    /// U-Bahn.
    #[serde(rename = "UBAHN")]
    Ubahn,
    /// S-Bahn.
    #[serde(rename = "SBAHN")]
    Sbahn,
    /// City bus.
    #[serde(rename = "BUS")]
    Bus,
    /// Regional bus.
    #[serde(rename = "REGIONAL_BUS")]
    RegionalBus,
    /// Tram.
    #[serde(rename = "TRAM")]
    Tram,
    /// Regional train.
    #[serde(rename = "BAHN")]
    Bahn,
    /// Replacement service.
    #[serde(rename = "SEV")]
    Sev,
    /// Ferry.
    #[serde(rename = "SCHIFF")]
    Schiff,
}

impl TransportType {
    /// The API spelling (`"UBAHN"`).
    #[must_use]
    pub fn as_api(self) -> &'static str {
        match self {
            Self::Ubahn => "UBAHN",
            Self::Sbahn => "SBAHN",
            Self::Bus => "BUS",
            Self::RegionalBus => "REGIONAL_BUS",
            Self::Tram => "TRAM",
            Self::Bahn => "BAHN",
            Self::Sev => "SEV",
            Self::Schiff => "SCHIFF",
        }
    }

    /// Parses the API spelling (`"UBAHN"`); unknown values yield `None`.
    #[must_use]
    pub fn from_api(value: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(value.to_owned())).ok()
    }

    /// The MOTIS `mode` this type is asked for with; `None` if MOTIS has no such mode.
    #[must_use]
    pub fn as_motis(self) -> Option<&'static str> {
        match self {
            Self::Ubahn => Some("SUBWAY"),
            Self::Sbahn => Some("SUBURBAN"),
            Self::Bus => Some("BUS"),
            Self::Tram => Some("TRAM"),
            Self::Bahn => Some("REGIONAL_RAIL"),
            Self::Schiff => Some("FERRY"),
            Self::RegionalBus | Self::Sev => None,
        }
    }

    /// Maps a MOTIS `mode`; modes without a counterpart yield `None` and are dropped.
    #[must_use]
    pub fn from_motis(mode: &str) -> Option<Self> {
        match mode {
            "SUBWAY" => Some(Self::Ubahn),
            "SUBURBAN" => Some(Self::Sbahn),
            "BUS" => Some(Self::Bus),
            "TRAM" => Some(Self::Tram),
            "REGIONAL_RAIL" => Some(Self::Bahn),
            "FERRY" => Some(Self::Schiff),
            _ => None,
        }
    }
}

/// Colour of a line badge: one of the design system's category colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BadgeColor {
    /// Slate.
    Slate,
    /// Green.
    Green,
    /// Teal.
    Teal,
    /// Blue.
    Blue,
    /// Violet.
    Violet,
    /// Rose.
    Rose,
    /// Amber.
    Amber,
    /// Brown.
    Brown,
}

/// How the board groups departures (rule TR6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Grouping {
    /// One list in time order.
    #[default]
    None,
    /// One group per transport type.
    Type,
    /// One group per transport type, in it one per direction along the line.
    TypeDirection,
}

/// Names for the two directions along a line of one transport type; a direction without a name
/// is headed by its destinations (rule TR6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DirectionNames {
    /// Name of the `outward` direction, e.g. "Innenstadt".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outward: Option<String>,
    /// Name of the `return` direction.
    #[serde(default, rename = "return", skip_serializing_if = "Option::is_none")]
    pub back: Option<String>,
}

/// The stop to show departures for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Station {
    /// Opaque Transitous stop id (1–128 printable ASCII characters). It only ever becomes an
    /// encoded query value (rule TR1).
    #[schemars(length(min = 1, max = 128))]
    pub id: String,
    /// Display name of the stop (display only).
    pub name: String,
}

/// What the transit widget shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Stop to show departures for.
    pub station: Station,
    /// Transport types to show (at least one).
    pub transport_types: Vec<TransportType>,
    /// Badge colour per transport type; types without an entry use the widget's default colour.
    #[serde(default)]
    pub colors: BTreeMap<TransportType, BadgeColor>,
    /// How departures are grouped; larger widgets show the groups, smaller ones one list.
    #[serde(default)]
    pub grouping: Grouping,
    /// Own names for the directions per transport type, shown as the group heading when grouped
    /// by direction; directions without one keep their destinations as heading.
    #[serde(default)]
    pub direction_names: BTreeMap<TransportType, DirectionNames>,
    /// A departure is shown as delayed when its delay exceeds this many minutes.
    #[serde(default = "default_delay_threshold")]
    #[schemars(range(min = 0, max = 30))]
    pub delay_threshold_minutes: u8,
    /// How often the widget refreshes, in seconds; also the cache time.
    #[serde(default = "default_refresh")]
    #[schemars(range(min = 60, max = 300))]
    pub refresh_seconds: u32,
}

fn default_delay_threshold() -> u8 {
    2
}

fn default_refresh() -> u32 {
    60
}

impl Default for Config {
    fn default() -> Self {
        Self {
            station: Station {
                id: String::new(),
                name: String::new(),
            },
            transport_types: vec![TransportType::Ubahn],
            colors: BTreeMap::new(),
            grouping: Grouping::None,
            direction_names: BTreeMap::new(),
            delay_threshold_minutes: default_delay_threshold(),
            refresh_seconds: default_refresh(),
        }
    }
}

impl Config {
    /// The configured transport types, sorted and without duplicates, as the API spells them
    /// (comma separated). Stable, so it can be part of a cache key.
    #[must_use]
    pub fn transport_types_param(&self) -> String {
        let mut types = self.transport_types.clone();
        types.sort();
        types.dedup();
        types
            .iter()
            .map(|t| t.as_api())
            .collect::<Vec<_>>()
            .join(",")
    }

    /// The MOTIS `mode` filter for the upstream request: the configured types that MOTIS knows,
    /// sorted, comma separated. Empty if none of them exists upstream.
    #[must_use]
    pub fn motis_modes_param(&self) -> String {
        let mut modes: Vec<&str> = self
            .transport_types
            .iter()
            .filter_map(|t| t.as_motis())
            .collect();
        modes.sort_unstable();
        modes.dedup();
        modes.join(",")
    }

    /// Semantic validation (no IO). Codes: `invalid_format`, `out_of_range`, `empty`, `too_long`.
    ///
    /// # Errors
    /// All violations with their JSON paths (rule C4).
    pub fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let station = JsonPath::root().key("station");

        if StopId::parse(&self.station.id).is_err() {
            errors.push(station.clone().key("id").as_str(), "invalid_format");
        }
        check_text(
            &mut errors,
            &station.clone().key("name"),
            &self.station.name,
        );

        if self.transport_types.is_empty() {
            errors.push("transport_types", "empty");
        }

        for (kind, names) in &self.direction_names {
            let path = JsonPath::root().key("direction_names").key(kind.as_api());
            for (key, name) in [("outward", &names.outward), ("return", &names.back)] {
                if let Some(name) = name {
                    check_text(&mut errors, &path.clone().key(key), name);
                }
            }
        }

        range(
            &mut errors,
            "delay_threshold_minutes",
            u32::from(self.delay_threshold_minutes),
            0..=30,
        );
        range(
            &mut errors,
            "refresh_seconds",
            self.refresh_seconds,
            MIN_REFRESH_SECONDS..=300,
        );

        errors.into_result()
    }
}

/// Config migration to the current version (rule C7).
///
/// v1 -> v2: `refresh_seconds` below the polling floor (or missing) becomes the floor;
/// everything else is unchanged. A config that is not an object is returned as is
/// (validation rejects it).
#[must_use]
pub fn migrate(from: u32, mut cfg: serde_json::Value) -> serde_json::Value {
    if from < 2
        && let Some(object) = cfg.as_object_mut()
    {
        let stored = object
            .get("refresh_seconds")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let raised = stored.max(u64::from(MIN_REFRESH_SECONDS));
        object.insert("refresh_seconds".to_owned(), raised.into());
    }
    cfg
}

fn check_text(errors: &mut ValidationErrors, path: &JsonPath, text: &str) {
    if text.trim().is_empty() {
        errors.push(path.as_str(), "empty");
    } else if text.chars().count() > MAX_TEXT {
        errors.push(path.as_str(), "too_long");
    }
}

fn range(
    errors: &mut ValidationErrors,
    path: &str,
    value: u32,
    allowed: std::ops::RangeInclusive<u32>,
) {
    if !allowed.contains(&value) {
        errors.push(path, "out_of_range");
    }
}

#[cfg(test)]
impl Config {
    /// Valid configuration for tests; the real default has no stop chosen yet.
    pub(crate) fn sample() -> Self {
        Self {
            station: Station {
                id: "de-DELFI_de:09162:6".to_owned(),
                name: "Marienplatz".to_owned(),
            },
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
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

    /// C7: v1 -> v2 raises `refresh_seconds` to the floor and leaves the rest unchanged.
    #[rstest]
    #[case(Some(30), 60)]
    #[case(Some(15), 60)]
    #[case(None, 60)]
    #[case(Some(60), 60)]
    #[case(Some(120), 120)]
    #[case(Some(300), 300)]
    fn c7_migration_v1_raises_refresh_to_the_floor(
        #[case] stored: Option<u64>,
        #[case] expected: u64,
    ) {
        let mut v1 = json!({
            "station": { "global_id": "de:09162:130", "name": "x" },
            "transport_types": ["UBAHN"],
            "delay_threshold_minutes": 5
        });
        if let Some(seconds) = stored {
            v1["refresh_seconds"] = json!(seconds);
        }
        let mut want = v1.clone();
        want["refresh_seconds"] = json!(expected);
        assert_eq!(migrate(1, v1), want);
        assert_eq!(migrate(2, want.clone()), want);
        assert_eq!(migrate(1, json!("nope")), json!("nope"));
    }

    #[test]
    fn default_is_valid() {
        assert!(Config::sample().validate().is_ok());
    }

    #[test]
    fn minimal_config_gets_defaults() {
        let cfg: Config = serde_json::from_value(json!({
            "station": { "id": "de-DELFI_de:09162:130", "name": "Josephsplatz" },
            "transport_types": ["UBAHN"]
        }))
        .unwrap();
        assert_eq!((cfg.delay_threshold_minutes, cfg.refresh_seconds), (2, 60));
        assert!(cfg.validate().is_ok());
    }

    /// TG5 / Y4: an id that is empty, too long or has control or non-ASCII characters is rejected.
    #[rstest]
    #[case("")]
    #[case("de:09162:130\n")]
    #[case("de:09162:130\u{7f}")]
    #[case("Münchner Freiheit")]
    #[case(&"a".repeat(129))]
    fn tg5_malicious_id_is_rejected(#[case] id: &str) {
        let mut cfg = Config::sample();
        cfg.station.id = id.to_owned();
        assert_eq!(
            codes(&cfg),
            vec![("station.id".to_owned(), "invalid_format".to_owned())]
        );
    }

    #[test]
    fn valid_ids_pass() {
        for id in ["de-DELFI_de:09162:6", "x&mode=EVIL", "a", &"a".repeat(128)] {
            let mut cfg = Config::sample();
            cfg.station.id = id.to_owned();
            assert!(cfg.validate().is_ok(), "{id}");
        }
    }

    #[test]
    fn numeric_bounds_are_inclusive() {
        for (delay, refresh) in [(0, 60), (30, 300)] {
            let cfg = Config {
                delay_threshold_minutes: delay,
                refresh_seconds: refresh,
                ..Config::sample()
            };
            assert!(cfg.validate().is_ok());
        }
        let cfg = Config {
            delay_threshold_minutes: 31,
            refresh_seconds: 59,
            ..Config::sample()
        };
        assert_eq!(
            codes(&cfg),
            vec![
                ("delay_threshold_minutes".into(), "out_of_range".into()),
                ("refresh_seconds".into(), "out_of_range".into())
            ]
        );
        let cfg = Config {
            refresh_seconds: 301,
            ..Config::sample()
        };
        assert_eq!(codes(&cfg).len(), 1);
    }

    #[test]
    fn grouping_defaults_to_none_and_rejects_unknown_values() {
        let base = json!({
            "station": { "id": "de-DELFI_de:09162:130", "name": "x" },
            "transport_types": ["UBAHN"]
        });
        let cfg: Config = serde_json::from_value(base.clone()).unwrap();
        assert_eq!(cfg.grouping, Grouping::None);
        for (text, expected) in [
            ("type", Grouping::Type),
            ("type_direction", Grouping::TypeDirection),
        ] {
            let mut value = base.clone();
            value["grouping"] = json!(text);
            let cfg: Config = serde_json::from_value(value).unwrap();
            assert_eq!(cfg.grouping, expected);
        }
        let mut value = base;
        value["grouping"] = json!("rainbow");
        assert!(serde_json::from_value::<Config>(value).is_err());
    }

    #[test]
    fn transport_types_param_is_sorted_and_deduplicated() {
        let cfg = Config {
            transport_types: vec![
                TransportType::Bahn,
                TransportType::Ubahn,
                TransportType::Bahn,
            ],
            ..Config::sample()
        };
        assert_eq!(cfg.transport_types_param(), "UBAHN,BAHN");
    }

    #[test]
    fn colours_are_palette_names_only() {
        let ok: Result<Config, _> = serde_json::from_value(serde_json::json!({
            "station": {"id": "de-DELFI_de:09162:6", "name": "Marienplatz"},
            "transport_types": ["UBAHN"],
            "colors": {"UBAHN": "violet"},
        }));
        assert!(ok.is_ok());
        let bad: Result<Config, _> = serde_json::from_value(serde_json::json!({
            "station": {"id": "de-DELFI_de:09162:6", "name": "Marienplatz"},
            "transport_types": ["UBAHN"],
            "colors": {"UBAHN": "hotpink"},
        }));
        assert!(bad.is_err());
    }

    #[test]
    fn direction_names_round_trip_and_are_optional() {
        let cfg: Config = serde_json::from_value(json!({
            "station": { "id": "de-DELFI_de:09162:130", "name": "x" },
            "transport_types": ["BUS"],
            "direction_names": { "BUS": { "outward": "Innenstadt", "return": "Haslbach" } }
        }))
        .unwrap();
        let names = &cfg.direction_names[&TransportType::Bus];
        assert_eq!(names.outward.as_deref(), Some("Innenstadt"));
        assert_eq!(names.back.as_deref(), Some("Haslbach"));
        assert!(cfg.validate().is_ok());
        assert_eq!(
            serde_json::to_value(&cfg).unwrap()["direction_names"],
            json!({ "BUS": { "outward": "Innenstadt", "return": "Haslbach" } })
        );
        assert!(Config::sample().direction_names.is_empty());
    }

    #[test]
    fn direction_names_are_validated_like_texts() {
        let mut cfg = Config::sample();
        cfg.direction_names.insert(
            TransportType::Bus,
            DirectionNames {
                outward: Some(" ".to_owned()),
                back: Some("x".repeat(81)),
            },
        );
        assert_eq!(
            codes(&cfg),
            vec![
                ("direction_names.BUS.outward".into(), "empty".into()),
                ("direction_names.BUS.return".into(), "too_long".into()),
            ]
        );
    }

    #[test]
    fn direction_names_reject_unknown_directions() {
        assert!(serde_json::from_value::<DirectionNames>(json!({ "sideways": "x" })).is_err());
    }

    #[test]
    fn transport_types_must_not_be_empty() {
        let cfg = Config {
            transport_types: vec![],
            ..Config::sample()
        };
        assert_eq!(
            codes(&cfg),
            vec![("transport_types".into(), "empty".into())]
        );
    }

    #[test]
    fn overlong_text_is_rejected() {
        let mut cfg = Config::sample();
        cfg.station.name = "x".repeat(81);
        assert_eq!(
            codes(&cfg),
            vec![("station.name".into(), "too_long".into())]
        );
    }

    #[test]
    fn unknown_fields_and_types_are_rejected() {
        assert!(
            serde_json::from_value::<Config>(json!({
                "station": { "id": "de-DELFI_de:09162:130", "name": "x", "url": "https://evil" },
                "transport_types": ["UBAHN"]
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<Config>(json!({
                "station": { "id": "de-DELFI_de:09162:130", "name": "x" },
                "transport_types": ["ROCKET"]
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<Config>(json!({
                "station": { "id": "de-DELFI_de:09162:130", "name": "x" },
                "transport_types": ["UBAHN"],
                "directions": []
            }))
            .is_err()
        );
    }

    #[test]
    fn transport_type_spelling() {
        assert_eq!(TransportType::from_api("UBAHN"), Some(TransportType::Ubahn));
        assert_eq!(
            TransportType::from_api("REGIONAL_BUS"),
            Some(TransportType::RegionalBus)
        );
        assert_eq!(TransportType::from_api("ROCKET"), None);
    }

    /// Mode mapping (concept doc table): known modes map, the rest is dropped.
    #[test]
    fn motis_mode_mapping() {
        for (mode, expected) in [
            ("SUBWAY", Some(TransportType::Ubahn)),
            ("SUBURBAN", Some(TransportType::Sbahn)),
            ("BUS", Some(TransportType::Bus)),
            ("TRAM", Some(TransportType::Tram)),
            ("REGIONAL_RAIL", Some(TransportType::Bahn)),
            ("FERRY", Some(TransportType::Schiff)),
            ("ROCKET", None),
            ("HIGHSPEED_RAIL", None),
            ("COACH", None),
        ] {
            assert_eq!(TransportType::from_motis(mode), expected, "{mode}");
        }
        assert_eq!(TransportType::Ubahn.as_motis(), Some("SUBWAY"));
        assert_eq!(TransportType::Sev.as_motis(), None);
    }

    #[test]
    fn motis_modes_param_is_sorted_and_skips_unknown() {
        let cfg = Config {
            transport_types: vec![
                TransportType::Tram,
                TransportType::Sev,
                TransportType::Bus,
                TransportType::Tram,
            ],
            ..Config::sample()
        };
        assert_eq!(cfg.motis_modes_param(), "BUS,TRAM");
    }
}
