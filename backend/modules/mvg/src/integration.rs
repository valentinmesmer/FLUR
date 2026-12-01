// SPDX-License-Identifier: MIT

//! Client for the MVG API (rules MV1, MV5 timeout).
//!
//! Request URLs are built **only** from the constant base URL and validated
//! values: a [`GlobalId`] (the only way to name a stop) and a checked search
//! [`StationQuery`], both added as encoded query parameters. Nothing from a
//! request or from free-text config ever becomes part of a URL.
//!
//! Caching and stale-on-error (MV5) belong to the routes (T16).

use std::time::Duration;

use chrono::{DateTime, Utc};
use flur_module_api::ApiError;
use reqwest::Url;
use serde::Deserialize;

use crate::config::TransportType;
use crate::domain::{Departure, Direction};

/// Production base URL of the MVG API.
pub const MVG_BASE_URL: &str = "https://www.mvg.de/api/bgw-pt/v3/";

/// Upstream timeout (rule MV5).
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// Departures requested per call (the module filters afterwards, MV3).
const FETCH_LIMIT: &str = "40";

/// Longest accepted stop search text.
const MAX_QUERY_CHARS: usize = 64;

/// A validated MVG global stop id (`^de:\d{5}:\d+$`).
///
/// ```
/// use flur_module_mvg::GlobalId;
///
/// assert!(GlobalId::parse("de:09162:130").is_ok());
/// assert!(GlobalId::parse("de:09162:130&x=1").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalId(String);

/// The value is not a valid global stop id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid MVG global id (expected de:<5 digits>:<digits>)")]
pub struct InvalidGlobalId;

impl GlobalId {
    /// Validates a stop id.
    ///
    /// # Errors
    /// [`InvalidGlobalId`] unless the value matches `^de:\d{5}:\d+$` exactly.
    pub fn parse(value: &str) -> Result<Self, InvalidGlobalId> {
        let mut parts = value.split(':');
        let valid = parts.next() == Some("de")
            && parts
                .next()
                .is_some_and(|p| p.len() == 5 && p.bytes().all(|b| b.is_ascii_digit()))
            && parts
                .next()
                .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            && parts.next().is_none();
        if valid {
            Ok(Self(value.to_owned()))
        } else {
            Err(InvalidGlobalId)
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

/// Failure talking to MVG. Never carries URLs or upstream bodies.
#[derive(Debug, thiserror::Error)]
pub enum MvgError {
    /// Network error, timeout or non-success status.
    #[error("MVG is unavailable")]
    Unavailable,
    /// The answer was not in the expected format.
    #[error("MVG returned an unexpected response")]
    BadResponse,
}

impl From<MvgError> for ApiError {
    /// Both variants are `502 integration_unavailable` (MV5).
    fn from(_: MvgError) -> Self {
        ApiError::integration_unavailable()
    }
}

/// A stop found by the search (config helper).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub struct Station {
    /// Global stop id, ready for `station.global_id`.
    pub global_id: String,
    /// Stop name.
    pub name: String,
    /// Place, e.g. `München`.
    pub place: String,
    /// Transport types served by the stop (known ones only).
    pub transport_types: Vec<TransportType>,
}

/// HTTP client for the MVG API.
#[derive(Debug, Clone)]
pub struct MvgClient {
    http: reqwest::Client,
    base: Url,
}

impl Default for MvgClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MvgClient {
    /// Client for the production API.
    ///
    /// # Panics
    /// Never in practice: the constant base URL parses.
    #[must_use]
    pub fn new() -> Self {
        Self::with_base_url(MVG_BASE_URL.parse().expect("constant URL"))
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

    /// Fetches and normalizes the upcoming departures of a stop, limited upstream to
    /// `transport_types` (comma separated API names from [`Config::transport_types_param`]).
    ///
    /// Entries of unknown transport types are dropped; they cannot match any configured filter.
    ///
    /// # Errors
    /// [`MvgError`] on network failure, timeout, non-success status or malformed JSON.
    pub async fn departures(
        &self,
        stop: &GlobalId,
        transport_types: &str,
    ) -> Result<Vec<Departure>, MvgError> {
        let mut url = self.endpoint("departures");
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("globalId", stop.as_str())
                .append_pair("limit", FETCH_LIMIT);
            // The upstream returns only the next departures of *all* types; at big stops rare
            // types (regional trains) would never show up unless they are asked for.
            if !transport_types.is_empty() {
                query.append_pair("transportTypes", transport_types);
            }
        }
        let raw: Vec<RawDeparture> = self.get_json(url).await?;
        Ok(raw
            .into_iter()
            .filter_map(RawDeparture::normalize)
            .collect())
    }

    /// Searches stops by name (config helper).
    ///
    /// # Errors
    /// [`MvgError`] as for [`departures`](Self::departures).
    pub async fn search_stations(&self, query: &StationQuery) -> Result<Vec<Station>, MvgError> {
        let mut url = self.endpoint("locations");
        url.query_pairs_mut().append_pair("query", &query.0);
        let raw: Vec<RawLocation> = self.get_json(url).await?;
        Ok(raw
            .into_iter()
            .filter(|l| l.kind == "STATION")
            .filter_map(|l| {
                let global_id = GlobalId::parse(l.global_id.as_deref()?).ok()?;
                Some(Station {
                    global_id: global_id.0,
                    name: l.name,
                    place: l.place.unwrap_or_default(),
                    transport_types: l
                        .transport_types
                        .iter()
                        .filter_map(|t| TransportType::from_api(t))
                        .collect(),
                })
            })
            .collect())
    }

    fn endpoint(&self, name: &str) -> Url {
        // `name` is always a literal of this module.
        self.base.join(name).expect("literal endpoint name")
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, url: Url) -> Result<T, MvgError> {
        let response = self.http.get(url).send().await.map_err(|error| {
            tracing::warn!(timeout = error.is_timeout(), "MVG request failed");
            MvgError::Unavailable
        })?;
        let status = response.status();
        if !status.is_success() {
            tracing::warn!(%status, "MVG answered with an error status");
            return Err(MvgError::Unavailable);
        }
        response.json().await.map_err(|error| {
            tracing::warn!(decode = error.is_decode(), "MVG response not readable");
            MvgError::BadResponse
        })
    }
}

/// Wire format of one departure (`/departures`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDeparture {
    label: String,
    destination: String,
    transport_type: String,
    line_id: Option<String>,
    planned_departure_time: i64,
    realtime_departure_time: Option<i64>,
    delay_in_minutes: Option<i32>,
    #[serde(default)]
    cancelled: bool,
    #[serde(default)]
    messages: Vec<String>,
}

impl RawDeparture {
    fn normalize(self) -> Option<Departure> {
        let transport_type = TransportType::from_api(&self.transport_type)?;
        let planned_at = millis(self.planned_departure_time)?;
        let realtime_at = match self.realtime_departure_time {
            Some(ms) => millis(ms)?,
            None => planned_at,
        };
        Some(Departure {
            line: self.label,
            destination: self.destination,
            transport_type,
            direction: self.line_id.as_deref().and_then(Direction::from_line_id),
            planned_at,
            realtime_at,
            delay_minutes: self.delay_in_minutes.unwrap_or(0),
            cancelled: self.cancelled,
            messages: self.messages,
        })
    }
}

fn millis(ms: i64) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp_millis(ms)
}

/// Wire format of one location (`/locations`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLocation {
    #[serde(rename = "type")]
    kind: String,
    /// Only stations carry a global id; addresses and POIs do not.
    global_id: Option<String>,
    name: String,
    place: Option<String>,
    #[serde(default)]
    transport_types: Vec<String>,
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("de:09162:130", true)]
    #[case("de:09162:6", true)]
    #[case("de:09162:130&x=1", false)]
    #[case("de:09162:130:1", false)]
    #[case("de:09162", false)]
    #[case("DE:09162:130", false)]
    #[case("de:0916a:130", false)]
    #[case("de:09162:+5", false)]
    #[case("de:09162:130 ", false)]
    #[case("https://evil", false)]
    fn global_id_validation(#[case] value: &str, #[case] valid: bool) {
        assert_eq!(GlobalId::parse(value).is_ok(), valid);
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
        let client = MvgClient::with_base_url("http://localhost:1/api".parse().unwrap());
        assert_eq!(
            client.endpoint("departures").as_str(),
            "http://localhost:1/api/departures"
        );
    }
}
