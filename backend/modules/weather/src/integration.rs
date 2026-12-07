// SPDX-License-Identifier: MIT

//! Client for Bright Sky, the JSON API for the open data of the Deutscher Wetterdienst
//! (rules WE1, WE2).
//!
//! Request URLs are built **only** from the constant base URL, literal endpoint names and
//! validated values added as encoded query parameters: rounded [`Coordinates`], a time zone
//! name that comes from the tenant and dates. Nothing from a request or from free-text config
//! ever becomes part of a URL.
//!
//! Caching and stale-on-error (WE3) belong to the routes.

use std::time::Duration;

use chrono::{DateTime, Duration as Days, NaiveDate, Utc};
use flur_module_api::{ApiError, TenantTz};
use reqwest::Url;
use serde::{Deserialize, Serialize};

use crate::domain::{Alert, Condition, Current, Hour, Severity};

/// Production base URL of Bright Sky.
pub const BRIGHT_SKY_BASE_URL: &str = "https://api.brightsky.dev/";

/// Production base URL of the Open-Meteo geocoding API (place search, rule WE7).
pub const GEOCODING_BASE_URL: &str = "https://geocoding-api.open-meteo.com/";

/// Most places the search returns.
const MAX_PLACES: &str = "8";

/// Longest accepted search text, in characters.
const MAX_QUERY_CHARS: usize = 64;

/// Upstream timeout (rule WE2).
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// The forecast covers today and this many days after it.
const FORECAST_DAYS_AFTER_TODAY: i64 = 3;

/// A place as the upstream is asked for it: validated and rounded to two decimals (about 1 km),
/// so the exact position of a flat never leaves the instance (rule WE1).
///
/// ```
/// use flur_module_weather::Coordinates;
///
/// let place = Coordinates::new(48.1371, 11.5754).unwrap();
/// assert_eq!((place.latitude(), place.longitude()), ("48.14", "11.58"));
/// assert!(Coordinates::new(91.0, 0.0).is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coordinates {
    latitude: String,
    longitude: String,
}

/// The latitude or longitude is not a number in range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid coordinates (latitude -90..90, longitude -180..180)")]
pub struct InvalidCoordinates;

impl Coordinates {
    /// Validates and rounds a place.
    ///
    /// # Errors
    /// [`InvalidCoordinates`] for values that are not finite or out of range.
    pub fn new(latitude: f64, longitude: f64) -> Result<Self, InvalidCoordinates> {
        let latitude = round2(latitude, 90.0)?;
        let longitude = round2(longitude, 180.0)?;
        Ok(Self {
            latitude: format!("{latitude:.2}"),
            longitude: format!("{longitude:.2}"),
        })
    }

    /// The rounded latitude as sent upstream (`"48.14"`).
    #[must_use]
    pub fn latitude(&self) -> &str {
        &self.latitude
    }

    /// The rounded longitude as sent upstream (`"11.58"`).
    #[must_use]
    pub fn longitude(&self) -> &str {
        &self.longitude
    }
}

/// Rounds to two decimals; `-0.0` becomes `0.0` so `-0.001` is not spelled `-0.00`.
fn round2(value: f64, limit: f64) -> Result<f64, InvalidCoordinates> {
    if !value.is_finite() || value.abs() > limit {
        return Err(InvalidCoordinates);
    }
    Ok((value * 100.0).round() / 100.0 + 0.0)
}

/// A checked place search text (1–64 characters, no control characters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceQuery(String);

/// The search text is empty, too long or contains control characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid place search text")]
pub struct InvalidPlaceQuery;

impl PlaceQuery {
    /// Validates and trims a search text.
    ///
    /// # Errors
    /// [`InvalidPlaceQuery`] for empty, overlong or control-character input.
    pub fn parse(value: &str) -> Result<Self, InvalidPlaceQuery> {
        let value = value.trim();
        let valid = !value.is_empty()
            && value.chars().count() <= MAX_QUERY_CHARS
            && !value.chars().any(char::is_control);
        if valid {
            Ok(Self(value.to_owned()))
        } else {
            Err(InvalidPlaceQuery)
        }
    }
}

/// A place found by the search. The coordinates are already rounded to two decimals (rule WE1),
/// so what the form stores is what is later sent.
#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Place {
    /// Name of the place, in German where the geocoder knows it.
    pub name: String,
    /// State or region and country, to tell places of the same name apart (`Bayern, Deutschland`).
    pub region: String,
    /// Latitude, -90 to 90, two decimals.
    pub latitude: f64,
    /// Longitude, -180 to 180, two decimals.
    pub longitude: f64,
}

/// Failure talking to Bright Sky. Never carries URLs or upstream bodies.
#[derive(Debug, thiserror::Error)]
pub enum WeatherError {
    /// Network error, timeout or non-success status.
    #[error("the weather service is unavailable")]
    Unavailable,
    /// The answer was not in the expected format.
    #[error("the weather service returned an unexpected response")]
    BadResponse,
}

impl From<WeatherError> for ApiError {
    /// Both variants are `502 integration_unavailable` (WE3).
    fn from(_: WeatherError) -> Self {
        ApiError::integration_unavailable()
    }
}

/// What one fetch brings back (rule WE2).
#[derive(Debug, Clone, PartialEq)]
pub struct Fetched {
    /// The latest observation.
    pub current: Current,
    /// The hourly forecast of today and the following days.
    pub hours: Vec<Hour>,
    /// Warnings of the place; empty when the warning call failed.
    pub alerts: Vec<Alert>,
}

/// HTTP client for Bright Sky.
#[derive(Debug, Clone)]
pub struct WeatherClient {
    http: reqwest::Client,
    base: Url,
    geocoding: Url,
}

impl Default for WeatherClient {
    fn default() -> Self {
        Self::new()
    }
}

impl WeatherClient {
    /// Client for the production API.
    ///
    /// # Panics
    /// Never in practice: the constant base URL parses.
    #[must_use]
    pub fn new() -> Self {
        Self::with_base_urls(
            BRIGHT_SKY_BASE_URL.parse().expect("constant URL"),
            GEOCODING_BASE_URL.parse().expect("constant URL"),
        )
    }

    /// Client for another base URL, used for the weather and the place search (tests with a
    /// local server).
    #[must_use]
    pub fn with_base_url(base: Url) -> Self {
        Self::with_base_urls(base.clone(), base)
    }

    /// Client for separate base URLs of the weather and the geocoding service.
    ///
    /// # Panics
    /// If the TLS backend cannot be initialised.
    #[must_use]
    pub fn with_base_urls(mut base: Url, mut geocoding: Url) -> Self {
        for url in [&mut base, &mut geocoding] {
            if !url.path().ends_with('/') {
                url.set_path(&format!("{}/", url.path()));
            }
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
        Self {
            http,
            base,
            geocoding,
        }
    }

    /// Fetches current weather, forecast and warnings together (rule WE2). The first two are
    /// required; a failing warning call yields no alerts.
    ///
    /// # Errors
    /// [`WeatherError`] when the current weather or the forecast cannot be fetched.
    pub async fn fetch(
        &self,
        place: &Coordinates,
        tz: TenantTz,
        today: NaiveDate,
    ) -> Result<Fetched, WeatherError> {
        let (current, forecast, alerts) = tokio::join!(
            self.current(place, tz),
            self.forecast(place, tz, today),
            self.alerts(place, tz),
        );
        let alerts = alerts.unwrap_or_else(|_| {
            tracing::warn!("weather warnings unavailable, showing none");
            Vec::new()
        });
        Ok(Fetched {
            current: current?,
            hours: forecast?,
            alerts,
        })
    }

    async fn current(&self, place: &Coordinates, tz: TenantTz) -> Result<Current, WeatherError> {
        let url = self.endpoint("current_weather", place, tz, &[]);
        let raw: RawCurrentResponse = self.get_json(url).await?;
        Ok(raw.weather.normalize())
    }

    async fn forecast(
        &self,
        place: &Coordinates,
        tz: TenantTz,
        today: NaiveDate,
    ) -> Result<Vec<Hour>, WeatherError> {
        let last = today + Days::days(FORECAST_DAYS_AFTER_TODAY);
        let (first, last) = (today.to_string(), last.to_string());
        let url = self.endpoint(
            "weather",
            place,
            tz,
            &[("date", first.as_str()), ("last_date", last.as_str())],
        );
        let raw: RawForecastResponse = self.get_json(url).await?;
        Ok(raw.weather.into_iter().map(RawHour::normalize).collect())
    }

    async fn alerts(&self, place: &Coordinates, tz: TenantTz) -> Result<Vec<Alert>, WeatherError> {
        let url = self.endpoint("alerts", place, tz, &[]);
        let raw: RawAlertsResponse = self.get_json(url).await?;
        Ok(raw
            .alerts
            .into_iter()
            .filter_map(RawAlert::normalize)
            .collect())
    }

    /// Searches places by name (config helper, rule WE7). Only the search text leaves the
    /// instance.
    ///
    /// # Errors
    /// [`WeatherError`] when the geocoder cannot be asked or answers in another format.
    pub async fn search_places(&self, query: &PlaceQuery) -> Result<Vec<Place>, WeatherError> {
        let mut url = self
            .geocoding
            .join("v1/search")
            .expect("literal endpoint name");
        url.query_pairs_mut()
            .append_pair("name", &query.0)
            .append_pair("count", MAX_PLACES)
            .append_pair("language", "de")
            .append_pair("format", "json");
        let raw: RawGeocoding = self.get_json(url).await?;
        Ok(raw
            .results
            .into_iter()
            .filter_map(RawPlace::normalize)
            .collect())
    }

    /// `name` is always a literal of this module; every value is added encoded.
    fn endpoint(
        &self,
        name: &str,
        place: &Coordinates,
        tz: TenantTz,
        extra: &[(&str, &str)],
    ) -> Url {
        let mut url = self.base.join(name).expect("literal endpoint name");
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("lat", place.latitude())
                .append_pair("lon", place.longitude())
                .append_pair("tz", tz.name())
                .append_pair("units", "dwd");
            for (key, value) in extra {
                query.append_pair(key, value);
            }
        }
        url
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, url: Url) -> Result<T, WeatherError> {
        let response = self.http.get(url).send().await.map_err(|error| {
            tracing::warn!(timeout = error.is_timeout(), "weather request failed");
            WeatherError::Unavailable
        })?;
        let status = response.status();
        if !status.is_success() {
            tracing::warn!(%status, "weather service answered with an error status");
            return Err(WeatherError::Unavailable);
        }
        response.json().await.map_err(|error| {
            tracing::warn!(decode = error.is_decode(), "weather response not readable");
            WeatherError::BadResponse
        })
    }
}

/// Wire format of the geocoding answer; without hits the `results` key is missing.
#[derive(Debug, Deserialize)]
struct RawGeocoding {
    #[serde(default)]
    results: Vec<RawPlace>,
}

/// Wire format of one geocoding hit.
#[derive(Debug, Deserialize)]
struct RawPlace {
    name: String,
    latitude: f64,
    longitude: f64,
    admin1: Option<String>,
    country: Option<String>,
}

impl RawPlace {
    /// A hit with unusable coordinates or without a name is dropped.
    fn normalize(self) -> Option<Place> {
        let name = self.name.trim().to_owned();
        let place = Coordinates::new(self.latitude, self.longitude).ok()?;
        if name.is_empty() || name.chars().count() > crate::config::MAX_TEXT {
            return None;
        }
        let region = [self.admin1, self.country]
            .into_iter()
            .flatten()
            .map(|part| part.trim().to_owned())
            .filter(|part| !part.is_empty() && *part != name)
            .collect::<Vec<_>>()
            .join(", ");
        Some(Place {
            name,
            region,
            latitude: place.latitude().parse().ok()?,
            longitude: place.longitude().parse().ok()?,
        })
    }
}

#[derive(Debug, Deserialize)]
struct RawCurrentResponse {
    weather: RawCurrent,
}

/// Wire format of the current weather (`/current_weather`).
#[derive(Debug, Deserialize)]
struct RawCurrent {
    timestamp: Option<DateTime<Utc>>,
    temperature: Option<f64>,
    icon: Option<String>,
    wind_speed_10: Option<f64>,
    wind_gust_speed_60: Option<f64>,
    relative_humidity: Option<f64>,
    precipitation_60: Option<f64>,
    pressure_msl: Option<f64>,
}

impl RawCurrent {
    fn normalize(self) -> Current {
        let (condition, night) = Condition::from_icon(self.icon.as_deref());
        Current {
            observed_at: self.timestamp,
            temperature: self.temperature,
            condition,
            night,
            wind_speed: self.wind_speed_10,
            wind_gust: self.wind_gust_speed_60,
            humidity: percent(self.relative_humidity),
            precipitation: self.precipitation_60,
            pressure: self.pressure_msl,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawForecastResponse {
    weather: Vec<RawHour>,
}

/// Wire format of one forecast hour (`/weather`).
#[derive(Debug, Deserialize)]
struct RawHour {
    timestamp: DateTime<Utc>,
    temperature: Option<f64>,
    icon: Option<String>,
    precipitation: Option<f64>,
    precipitation_probability: Option<f64>,
    wind_speed: Option<f64>,
    wind_gust_speed: Option<f64>,
}

impl RawHour {
    fn normalize(self) -> Hour {
        let (condition, night) = Condition::from_icon(self.icon.as_deref());
        Hour {
            at: self.timestamp,
            temperature: self.temperature,
            condition,
            night,
            precipitation: self.precipitation.unwrap_or(0.0),
            precipitation_probability: percent(self.precipitation_probability),
            wind_speed: self.wind_speed,
            wind_gust: self.wind_gust_speed,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawAlertsResponse {
    alerts: Vec<RawAlert>,
}

/// Wire format of one warning (`/alerts`); the German texts are shown as delivered.
#[derive(Debug, Deserialize)]
struct RawAlert {
    alert_id: Option<String>,
    event_de: Option<String>,
    headline_de: Option<String>,
    description_de: Option<String>,
    instruction_de: Option<String>,
    severity: Option<String>,
    onset: Option<DateTime<Utc>>,
    expires: Option<DateTime<Utc>>,
}

impl RawAlert {
    /// A warning without an id cannot be told apart and is dropped.
    fn normalize(self) -> Option<Alert> {
        let headline = self.headline_de.unwrap_or_default();
        Some(Alert {
            id: self.alert_id?,
            event: self.event_de.unwrap_or_else(|| headline.clone()),
            headline,
            description: self.description_de.unwrap_or_default(),
            instruction: self.instruction_de.filter(|text| !text.trim().is_empty()),
            severity: Severity::from_upstream(self.severity.as_deref()),
            onset: self.onset,
            expires: self.expires,
        })
    }
}

/// A percentage as a whole number from 0 to 100; anything else is absent.
fn percent(value: Option<f64>) -> Option<u8> {
    let value = value?;
    if !(0.0..=100.0).contains(&value) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(value.round() as u8)
}

#[cfg(test)]
mod tests {

    const PLACES: &str = r#"{"results":[
        {"name":"München","latitude":48.13743,"longitude":11.57549,"admin1":"Bayern","country":"Deutschland"},
        {"name":"Berlin","latitude":52.52437,"longitude":13.41053,"admin1":"Berlin","country":"Deutschland"},
        {"name":"Kaputt","latitude":95.0,"longitude":11.0},
        {"name":"  ","latitude":48.0,"longitude":11.0}]}"#;

    fn places(body: &str) -> Vec<Place> {
        let raw: RawGeocoding = serde_json::from_str(body).unwrap();
        raw.results
            .into_iter()
            .filter_map(RawPlace::normalize)
            .collect()
    }

    /// WG11: hits carry rounded coordinates and a region without the name repeated; hits with
    /// unusable coordinates or no name are dropped.
    #[test]
    fn wg11_places_are_rounded_and_cleaned() {
        let found = places(PLACES);
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[0],
            Place {
                name: "München".to_owned(),
                region: "Bayern, Deutschland".to_owned(),
                latitude: 48.14,
                longitude: 11.58,
            }
        );
        assert_eq!(found[1].region, "Deutschland");
    }

    /// WG12: a search without hits has no `results` key.
    #[test]
    fn wg12_no_hits_is_an_empty_list() {
        assert!(places("{\"generationtime_ms\":0.4}").is_empty());
    }

    #[rstest]
    #[case("München", true)]
    #[case("  Bad Tölz  ", true)]
    #[case("", false)]
    #[case("   ", false)]
    #[case("a\nb", false)]
    fn place_query_is_checked(#[case] value: &str, #[case] valid: bool) {
        assert_eq!(PlaceQuery::parse(value).is_ok(), valid);
    }

    #[test]
    fn place_query_is_at_most_64_characters() {
        assert!(PlaceQuery::parse(&"a".repeat(64)).is_ok());
        assert!(PlaceQuery::parse(&"a".repeat(65)).is_err());
    }
    use rstest::rstest;

    use super::*;

    const CURRENT: &str = include_str!("../tests/fixtures/current_weather.json");
    const FORECAST: &str = include_str!("../tests/fixtures/weather.json");
    const ALERTS: &str = include_str!("../tests/fixtures/alerts.json");

    /// WG1: coordinates are rounded to two decimals before they are used.
    #[rstest]
    #[case(48.1371, 11.5754, "48.14", "11.58")]
    #[case(-33.8688, 151.2093, "-33.87", "151.21")]
    #[case(-0.001, 0.004, "0.00", "0.00")]
    #[case(90.0, -180.0, "90.00", "-180.00")]
    #[case(52.5, 13.0, "52.50", "13.00")]
    fn wg1_coordinates_are_rounded(
        #[case] lat: f64,
        #[case] lon: f64,
        #[case] want_lat: &str,
        #[case] want_lon: &str,
    ) {
        let place = Coordinates::new(lat, lon).unwrap();
        assert_eq!((place.latitude(), place.longitude()), (want_lat, want_lon));
    }

    #[rstest]
    #[case(90.01, 0.0)]
    #[case(-90.5, 0.0)]
    #[case(0.0, 180.01)]
    #[case(f64::NAN, 0.0)]
    #[case(0.0, f64::NEG_INFINITY)]
    fn invalid_coordinates_are_rejected(#[case] lat: f64, #[case] lon: f64) {
        assert_eq!(Coordinates::new(lat, lon), Err(InvalidCoordinates));
    }

    #[test]
    fn base_url_gets_a_trailing_slash_and_requests_carry_only_validated_values() {
        let client = WeatherClient::with_base_url("http://localhost:1/api".parse().unwrap());
        let place = Coordinates::new(48.1371, 11.5754).unwrap();
        let tz = TenantTz::parse("Europe/Berlin").unwrap();
        let url = client.endpoint("current_weather", &place, tz, &[]);
        assert_eq!(
            url.as_str(),
            "http://localhost:1/api/current_weather?lat=48.14&lon=11.58&tz=Europe%2FBerlin&units=dwd"
        );
    }

    #[test]
    fn current_weather_is_normalized() {
        let raw: RawCurrentResponse = serde_json::from_str(CURRENT).unwrap();
        let current = raw.weather.normalize();
        assert_eq!(current.temperature, Some(-2.0));
        assert_eq!(current.condition, Condition::Cloudy);
        assert!(!current.night);
        assert_eq!(current.humidity, Some(87));
        assert_eq!(current.wind_speed, Some(3.6));
        assert_eq!(current.wind_gust, Some(9.4));
        assert_eq!(current.precipitation, Some(0.0));
        assert_eq!(current.pressure, Some(1040.6));
        assert_eq!(
            current.observed_at.map(|at| at.to_rfc3339()),
            Some("2026-12-07T14:00:00+00:00".to_owned())
        );
    }

    #[test]
    fn forecast_hours_are_normalized() {
        let raw: RawForecastResponse = serde_json::from_str(FORECAST).unwrap();
        let hours: Vec<Hour> = raw.weather.into_iter().map(RawHour::normalize).collect();
        assert_eq!(hours.len(), 6);
        assert_eq!(hours[0].temperature, Some(-2.9));
        assert_eq!(hours[0].condition, Condition::Cloudy);
        assert_eq!(hours[0].precipitation_probability, None);
        assert_eq!(hours[1].wind_gust, Some(11.9));
        assert!(hours.windows(2).all(|pair| pair[0].at < pair[1].at));
    }

    #[test]
    fn missing_values_stay_absent_and_precipitation_defaults_to_zero() {
        let raw: RawForecastResponse = serde_json::from_str(
            r#"{"weather":[{"timestamp":"2026-12-07T10:00:00+01:00","temperature":null,
                "icon":null,"precipitation":null,"precipitation_probability":120}]}"#,
        )
        .unwrap();
        let hour = raw.weather.into_iter().next().unwrap().normalize();
        assert_eq!(hour.temperature, None);
        assert_eq!(hour.condition, Condition::Unknown);
        assert!(hour.precipitation.abs() < 1e-9);
        assert_eq!(hour.precipitation_probability, None);
        // The offset of the upstream is converted to UTC.
        assert_eq!(hour.at.to_rfc3339(), "2026-12-07T09:00:00+00:00");
    }

    #[test]
    fn alerts_are_normalized_and_those_without_an_id_are_dropped() {
        let raw: RawAlertsResponse = serde_json::from_str(ALERTS).unwrap();
        let alerts: Vec<Alert> = raw
            .alerts
            .into_iter()
            .filter_map(RawAlert::normalize)
            .collect();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].event, "FROST");
        assert_eq!(alerts[0].severity, Severity::Minor);
        assert_eq!(alerts[0].headline, "Amtliche WARNUNG vor FROST");
        assert!(alerts[0].onset.is_some() && alerts[0].expires.is_some());

        let nameless: RawAlertsResponse =
            serde_json::from_str(r#"{"alerts":[{"event_de":"FROST"}]}"#).unwrap();
        assert!(
            nameless
                .alerts
                .into_iter()
                .filter_map(RawAlert::normalize)
                .next()
                .is_none()
        );
    }

    #[test]
    fn a_blank_instruction_is_absent() {
        let raw: RawAlertsResponse = serde_json::from_str(
            r#"{"alerts":[{"alert_id":"a","instruction_de":"  ","severity":"severe"}]}"#,
        )
        .unwrap();
        let alert = raw.alerts.into_iter().next().unwrap().normalize().unwrap();
        assert_eq!(alert.instruction, None);
        assert_eq!(alert.severity, Severity::Severe);
    }

    #[rstest]
    #[case(Some(87.4), Some(87))]
    #[case(Some(0.0), Some(0))]
    #[case(Some(100.0), Some(100))]
    #[case(Some(-1.0), None)]
    #[case(Some(100.5), None)]
    #[case(None, None)]
    fn percentages(#[case] value: Option<f64>, #[case] expected: Option<u8>) {
        assert_eq!(percent(value), expected);
    }
}
