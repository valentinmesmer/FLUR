// SPDX-License-Identifier: MIT

//! Client for the Transitous API (MOTIS 2; rules TR1, TR5 timeout, TR7).
//!
//! Request URLs are built **only** from the constant base URL, literal endpoint paths and
//! validated values: a [`StopId`] (the only way to name a stop), the closed MOTIS mode list
//! and a checked search [`StationQuery`], all added as encoded query parameters. Nothing from
//! a request or from free-text config ever becomes part of a URL. The upstream error body
//! is never passed on.
//!
//! Caching and stale-on-error (TR5) belong to the routes.

use std::time::Duration;

use chrono::{DateTime, Utc};
use flur_module_api::ApiError;
use reqwest::Url;
use serde::Deserialize;

use crate::config::TransportType;
use crate::domain::{Departure, Direction, delay_minutes};

/// Production base URL of Transitous.
pub const TRANSITOUS_BASE_URL: &str = "https://api.transitous.org";

/// Upstream timeout (rule TR5).
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// Departures requested per call (the module filters afterwards, TR3).
const FETCH_LIMIT: &str = "40";

/// Language of upstream texts (alert headers, stop names).
const LANGUAGE: &str = "de";

/// Longest accepted stop search text.
const MAX_QUERY_CHARS: usize = 64;

/// Longest accepted stop id.
const MAX_STOP_ID_CHARS: usize = 128;

/// An opaque Transitous stop id: 1–128 printable ASCII characters. The real format is
/// unverified, so there is no stricter pattern; safety comes from query encoding (TR1).
///
/// ```
/// use flur_module_transit::StopId;
///
/// assert!(StopId::parse("de-DELFI_de:09162:6").is_ok());
/// assert!(StopId::parse("").is_err());
/// assert!(StopId::parse("a\nb").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopId(String);

/// The value is not a valid stop id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid stop id (expected 1-128 printable ASCII characters)")]
pub struct InvalidStopId;

impl StopId {
    /// Validates a stop id.
    ///
    /// # Errors
    /// [`InvalidStopId`] if the value is empty, longer than 128 characters or contains
    /// anything but printable ASCII.
    pub fn parse(value: &str) -> Result<Self, InvalidStopId> {
        let valid = !value.is_empty()
            && value.len() <= MAX_STOP_ID_CHARS
            && value.bytes().all(|b| (0x20..=0x7e).contains(&b));
        if valid {
            Ok(Self(value.to_owned()))
        } else {
            Err(InvalidStopId)
        }
    }

    /// The id.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A checked stop search text (1–64 characters, no control characters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StationQuery(String);

/// The search text is empty, too long or contains control characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid station search text")]
pub struct InvalidStationQuery;

impl StationQuery {
    /// Validates and trims a search text.
    ///
    /// # Errors
    /// [`InvalidStationQuery`] for empty, overlong or control-character input.
    pub fn parse(value: &str) -> Result<Self, InvalidStationQuery> {
        let value = value.trim();
        let valid = !value.is_empty()
            && value.chars().count() <= MAX_QUERY_CHARS
            && !value.chars().any(char::is_control);
        if valid {
            Ok(Self(value.to_owned()))
        } else {
            Err(InvalidStationQuery)
        }
    }
}

/// Failure talking to Transitous. Never carries URLs or upstream bodies.
#[derive(Debug, thiserror::Error)]
pub enum TransitError {
    /// Network error, timeout or non-success status.
    #[error("Transitous is unavailable")]
    Unavailable,
    /// The answer was not in the expected format.
    #[error("Transitous returned an unexpected response")]
    BadResponse,
}

impl From<TransitError> for ApiError {
    /// Both variants are `502 integration_unavailable` (TR5).
    fn from(_: TransitError) -> Self {
        ApiError::integration_unavailable()
    }
}

/// A stop found by the search (config helper).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
#[schema(as = TransitStation)]
pub struct Station {
    /// Stop id, ready for `station.id`.
    pub id: String,
    /// Stop name.
    pub name: String,
    /// Place, e.g. `München`.
    pub place: String,
    /// Transport types served by the stop (known ones only).
    pub transport_types: Vec<TransportType>,
}

/// HTTP client for the Transitous API.
#[derive(Debug, Clone)]
pub struct TransitClient {
    http: reqwest::Client,
    base: Url,
}

impl Default for TransitClient {
    fn default() -> Self {
        Self::new()
    }
}

impl TransitClient {
    /// Client for the production API.
    ///
    /// # Panics
    /// Never in practice: the constant base URL parses.
    #[must_use]
    pub fn new() -> Self {
        Self::with_base_url(TRANSITOUS_BASE_URL.parse().expect("constant URL"))
    }

    /// Client for another base URL (tests with a mock server).
    ///
    /// # Panics
    /// If the TLS backend cannot be initialised.
    #[must_use]
    pub fn with_base_url(mut base: Url) -> Self {
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!(
                "flur/",
                env!("CARGO_PKG_VERSION"),
                " (+",
                env!("CARGO_PKG_REPOSITORY"),
                ")"
            ))
            .build()
            .expect("HTTP client");
        Self { http, base }
    }

    /// Fetches and normalizes the upcoming departures of a stop, limited upstream to `modes`
    /// (comma separated MOTIS modes from `Config::motis_modes_param`). An empty list means that
    /// none of the configured types exists upstream: nothing is asked and nothing returned.
    ///
    /// Entries of unknown modes are dropped; they cannot match any configured filter.
    ///
    /// # Errors
    /// [`TransitError`] on network failure, timeout, non-success status or malformed JSON.
    pub async fn departures(
        &self,
        stop: &StopId,
        modes: &str,
    ) -> Result<Vec<Departure>, TransitError> {
        if modes.is_empty() {
            return Ok(Vec::new());
        }
        let mut url = self.endpoint("api/v6/stoptimes");
        url.query_pairs_mut()
            .append_pair("stopId", stop.as_str())
            .append_pair("n", FETCH_LIMIT)
            // Applied upstream, so rare types at big stops are not pushed off the n results.
            .append_pair("mode", modes)
            .append_pair("language", LANGUAGE);
        let raw: RawStopTimes = self.get_json(url).await?;
        Ok(raw
            .stop_times
            .into_iter()
            .filter_map(RawStopTime::normalize)
            .collect())
    }

    /// Searches stops by name (config helper).
    ///
    /// # Errors
    /// [`TransitError`] as for [`departures`](Self::departures).
    pub async fn search_stations(
        &self,
        query: &StationQuery,
    ) -> Result<Vec<Station>, TransitError> {
        let mut url = self.endpoint("api/v1/geocode");
        url.query_pairs_mut()
            .append_pair("text", &query.0)
            .append_pair("type", "STOP")
            .append_pair("language", LANGUAGE);
        let raw: Vec<RawMatch> = self.get_json(url).await?;
        Ok(raw
            .into_iter()
            .filter(|m| m.kind.as_deref().is_none_or(|k| k == "STOP"))
            .filter_map(|m| {
                let id = StopId::parse(m.id.as_deref()?).ok()?;
                let place = m
                    .areas
                    .iter()
                    .find(|a| a.default)
                    .map(|a| a.name.clone())
                    .unwrap_or_default();
                Some(Station {
                    id: id.0,
                    name: m.name,
                    place,
                    transport_types: m
                        .modes
                        .iter()
                        .filter_map(|mode| TransportType::from_motis(mode))
                        .collect(),
                })
            })
            .collect())
    }

    fn endpoint(&self, path: &str) -> Url {
        // `path` is always a literal of this module.
        self.base.join(path).expect("literal endpoint path")
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, url: Url) -> Result<T, TransitError> {
        let response = self.http.get(url).send().await.map_err(|error| {
            tracing::warn!(timeout = error.is_timeout(), "Transitous request failed");
            TransitError::Unavailable
        })?;
        let status = response.status();
        if !status.is_success() {
            // The `{error}` body is deliberately not read, logged or passed on.
            tracing::warn!(%status, "Transitous answered with an error status");
            return Err(TransitError::Unavailable);
        }
        response.json().await.map_err(|error| {
            tracing::warn!(
                decode = error.is_decode(),
                "Transitous response not readable"
            );
            TransitError::BadResponse
        })
    }
}

/// Wire format of `/api/v6/stoptimes`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawStopTimes {
    #[serde(default)]
    stop_times: Vec<RawStopTime>,
}

/// Wire format of one stop time.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawStopTime {
    place: RawPlace,
    mode: String,
    #[serde(default)]
    real_time: bool,
    #[serde(default)]
    headsign: String,
    display_name: Option<String>,
    #[serde(default)]
    cancelled: bool,
    #[serde(default)]
    trip_cancelled: bool,
    direction_id: Option<RawDirectionId>,
}

/// The `directionId` as the upstream spells it (a string; tolerated as number).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawDirectionId {
    Text(String),
    Number(i64),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPlace {
    departure: Option<DateTime<Utc>>,
    scheduled_departure: Option<DateTime<Utc>>,
    #[serde(default)]
    alerts: Vec<RawAlert>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAlert {
    header_text: Option<String>,
}

impl RawStopTime {
    fn normalize(self) -> Option<Departure> {
        let transport_type = TransportType::from_motis(&self.mode)?;
        let planned_at = self.place.scheduled_departure.or(self.place.departure)?;
        // Without realtime data the upstream's `departure` is the timetable time (rule TR7).
        let realtime_at = if self.real_time {
            self.place.departure.unwrap_or(planned_at)
        } else {
            planned_at
        };
        let direction = self.direction_id.and_then(|id| {
            let text = match id {
                RawDirectionId::Text(text) => text,
                RawDirectionId::Number(number) => number.to_string(),
            };
            Direction::from_direction_id(&text)
        });
        Some(Departure {
            line: self.display_name.unwrap_or_default(),
            destination: self.headsign,
            transport_type,
            direction,
            planned_at,
            realtime_at,
            delay_minutes: delay_minutes(planned_at, realtime_at),
            cancelled: self.cancelled || self.trip_cancelled,
            realtime: self.real_time,
            messages: self
                .place
                .alerts
                .into_iter()
                .filter_map(|a| a.header_text)
                .collect(),
        })
    }
}

/// Wire format of one geocoder match.
#[derive(Debug, Deserialize)]
struct RawMatch {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    name: String,
    #[serde(default)]
    areas: Vec<RawArea>,
    #[serde(default)]
    modes: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RawArea {
    name: String,
    #[serde(default)]
    default: bool,
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("de-DELFI_de:09162:6", true)]
    #[case("x&mode=EVIL", true)]
    #[case("a", true)]
    #[case("", false)]
    #[case("a\nb", false)]
    #[case("a\u{7f}", false)]
    #[case("Münchner Freiheit", false)]
    fn stop_id_validation(#[case] value: &str, #[case] valid: bool) {
        assert_eq!(StopId::parse(value).is_ok(), valid);
    }

    #[test]
    fn overlong_stop_id_is_rejected() {
        assert!(StopId::parse(&"a".repeat(128)).is_ok());
        assert!(StopId::parse(&"a".repeat(129)).is_err());
    }

    #[rstest]
    #[case("Josephs", true)]
    #[case("  Marienplatz  ", true)]
    #[case("", false)]
    #[case("   ", false)]
    #[case("a\nb", false)]
    fn query_validation(#[case] value: &str, #[case] valid: bool) {
        assert_eq!(StationQuery::parse(value).is_ok(), valid);
    }

    #[test]
    fn overlong_query_is_rejected() {
        assert!(StationQuery::parse(&"a".repeat(64)).is_ok());
        assert!(StationQuery::parse(&"a".repeat(65)).is_err());
    }

    #[test]
    fn base_url_gets_a_trailing_slash() {
        let client = TransitClient::with_base_url("http://localhost:1/x".parse().unwrap());
        assert_eq!(
            client.endpoint("api/v6/stoptimes").as_str(),
            "http://localhost:1/x/api/v6/stoptimes"
        );
    }
}
