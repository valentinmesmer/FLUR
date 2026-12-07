// SPDX-License-Identifier: MIT

//! Pure weather logic: conditions, the view derived from a snapshot (rules WE4, WE5), freshness (WE3).
//!
//! No IO, no clock: the caller passes `now` and the flat's time zone.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use chrono::{DateTime, Duration, NaiveDate, Timelike, Utc};
use flur_module_api::TenantTz;
use serde::{Deserialize, Serialize};

/// Hourly entries a view holds (rule WE4).
pub const HOURS_SHOWN: usize = 24;

/// Days a view holds: today and the following ones (rule WE4).
pub const DAYS_SHOWN: i64 = 4;

/// First and last local hour that counts for the condition of a day (rule WE4).
const DAYTIME: std::ops::RangeInclusive<u32> = 6..=21;

/// What the sky does, as the widget draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// Clear sky.
    Clear,
    /// Some clouds.
    PartlyCloudy,
    /// Overcast.
    Cloudy,
    /// Fog.
    Fog,
    /// Windy.
    Wind,
    /// Rain.
    Rain,
    /// Sleet.
    Sleet,
    /// Snow.
    Snow,
    /// Hail.
    Hail,
    /// Thunderstorm.
    Thunderstorm,
    /// The upstream names nothing known.
    Unknown,
}

impl Condition {
    /// Reads an upstream icon name (`partly-cloudy-night`) into the condition and whether it
    /// is a night icon. A missing or unknown icon is [`Condition::Unknown`].
    #[must_use]
    pub fn from_icon(icon: Option<&str>) -> (Self, bool) {
        let Some(icon) = icon else {
            return (Self::Unknown, false);
        };
        let night = icon.ends_with("-night");
        let base = icon
            .strip_suffix("-night")
            .or_else(|| icon.strip_suffix("-day"))
            .unwrap_or(icon);
        let condition = match base {
            "clear" => Self::Clear,
            "partly-cloudy" => Self::PartlyCloudy,
            "cloudy" => Self::Cloudy,
            "fog" => Self::Fog,
            "wind" => Self::Wind,
            "rain" => Self::Rain,
            "sleet" => Self::Sleet,
            "snow" => Self::Snow,
            "hail" => Self::Hail,
            "thunderstorm" => Self::Thunderstorm,
            _ => Self::Unknown,
        };
        (condition, night)
    }

    /// How much attention the condition deserves; breaks ties for the condition of a day.
    fn severity(self) -> u8 {
        match self {
            Self::Unknown | Self::Clear => 0,
            Self::PartlyCloudy => 1,
            Self::Cloudy => 2,
            Self::Wind => 3,
            Self::Fog => 4,
            Self::Rain => 5,
            Self::Sleet => 6,
            Self::Snow => 7,
            Self::Hail => 8,
            Self::Thunderstorm => 9,
        }
    }
}

/// How serious an official warning is (DWD levels).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Minor.
    Minor,
    /// Moderate.
    Moderate,
    /// Severe.
    Severe,
    /// Extreme.
    Extreme,
}

impl Severity {
    /// Reads the upstream spelling; anything unknown counts as minor.
    #[must_use]
    pub fn from_upstream(value: Option<&str>) -> Self {
        match value {
            Some("moderate") => Self::Moderate,
            Some("severe") => Self::Severe,
            Some("extreme") => Self::Extreme,
            _ => Self::Minor,
        }
    }
}

/// The latest observation of the nearest station.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Current {
    /// When the station observed it.
    pub observed_at: Option<DateTime<Utc>>,
    /// Temperature in °C.
    pub temperature: Option<f64>,
    /// Sky.
    pub condition: Condition,
    /// A night icon (moon instead of sun).
    pub night: bool,
    /// Wind speed in km/h.
    pub wind_speed: Option<f64>,
    /// Gust speed in km/h.
    pub wind_gust: Option<f64>,
    /// Relative humidity in percent.
    pub humidity: Option<u8>,
    /// Precipitation of the last hour in mm.
    pub precipitation: Option<f64>,
    /// Air pressure at sea level in hPa.
    pub pressure: Option<f64>,
}

/// One hourly forecast entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Hour {
    /// Start of the hour.
    pub at: DateTime<Utc>,
    /// Temperature in °C.
    pub temperature: Option<f64>,
    /// Sky.
    pub condition: Condition,
    /// A night icon (moon instead of sun).
    pub night: bool,
    /// Precipitation in mm.
    pub precipitation: f64,
    /// Probability of precipitation in percent, when the upstream knows it.
    pub precipitation_probability: Option<u8>,
    /// Wind speed in km/h.
    pub wind_speed: Option<f64>,
    /// Gust speed in km/h.
    pub wind_gust: Option<f64>,
}

/// An official warning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Alert {
    /// Stable id of the warning.
    pub id: String,
    /// Kind of event, e.g. `FROST`.
    pub event: String,
    /// One-line headline.
    pub headline: String,
    /// What to expect.
    pub description: String,
    /// What to do.
    pub instruction: Option<String>,
    /// Seriousness.
    pub severity: Severity,
    /// Start of the validity.
    pub onset: Option<DateTime<Utc>>,
    /// End of the validity.
    pub expires: Option<DateTime<Utc>>,
}

/// One day of the outlook.
#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Day {
    /// The day in the flat's time zone.
    pub date: NaiveDate,
    /// Lowest temperature in °C.
    pub temperature_min: Option<f64>,
    /// Highest temperature in °C.
    pub temperature_max: Option<f64>,
    /// Condition of the day (rule WE4).
    pub condition: Condition,
    /// Precipitation sum in mm.
    pub precipitation: f64,
}

/// What is cached per place (rule WE3); the view is derived on read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// When the upstream was asked.
    pub fetched_at: DateTime<Utc>,
    /// The latest observation.
    pub current: Current,
    /// The hourly forecast of today and the following days.
    pub hours: Vec<Hour>,
    /// All warnings of the place.
    pub alerts: Vec<Alert>,
}

/// What the widget shows, derived from a snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct WeatherView {
    /// The latest observation.
    pub current: Current,
    /// The next hours.
    pub hours: Vec<Hour>,
    /// Today and the following days.
    pub days: Vec<Day>,
    /// Warnings that have not expired, the most severe first.
    pub alerts: Vec<Alert>,
}

/// `true` while a cached snapshot is younger than `refresh_seconds` (rule WE3): only then is the
/// upstream not asked again.
#[must_use]
pub fn is_fresh(fetched_at: DateTime<Utc>, now: DateTime<Utc>, refresh_seconds: u32) -> bool {
    now.signed_duration_since(fetched_at) < Duration::seconds(i64::from(refresh_seconds))
}

/// Derives the view from a snapshot (rules WE4, WE5).
#[must_use]
pub fn build_view(snapshot: &Snapshot, now: DateTime<Utc>, tz: TenantTz) -> WeatherView {
    let hours = upcoming_hours(&snapshot.hours, now);
    let mut current = snapshot.current.clone();
    if current.temperature.is_none() {
        // WE5: the station reports no temperature, the forecast hour does.
        current.temperature = hours.first().and_then(|hour| hour.temperature);
    }
    WeatherView {
        current,
        hours,
        days: days(&snapshot.hours, tz, tz.local_date(now)),
        alerts: active_alerts(&snapshot.alerts, now),
    }
}

/// The next [`HOURS_SHOWN`] entries, starting with the hour that is running (rule WE4).
#[must_use]
pub fn upcoming_hours(hours: &[Hour], now: DateTime<Utc>) -> Vec<Hour> {
    let mut upcoming: Vec<Hour> = hours
        .iter()
        .filter(|hour| hour.at + Duration::hours(1) > now)
        .cloned()
        .collect();
    upcoming.sort_by_key(|hour| hour.at);
    upcoming.truncate(HOURS_SHOWN);
    upcoming
}

/// Today and the following days as local dates with their minimum, maximum, precipitation sum
/// and condition (rule WE4).
#[must_use]
pub fn days(hours: &[Hour], tz: TenantTz, today: NaiveDate) -> Vec<Day> {
    let last = today + Duration::days(DAYS_SHOWN - 1);
    let mut by_date: BTreeMap<NaiveDate, Vec<&Hour>> = BTreeMap::new();
    for hour in hours {
        let date = tz.local_date(hour.at);
        if (today..=last).contains(&date) {
            by_date.entry(date).or_default().push(hour);
        }
    }
    by_date
        .into_iter()
        .map(|(date, hours)| {
            let temperatures = hours.iter().filter_map(|hour| hour.temperature);
            Day {
                date,
                temperature_min: temperatures.clone().reduce(f64::min),
                temperature_max: temperatures.reduce(f64::max),
                condition: day_condition(&hours, tz),
                precipitation: round1(hours.iter().map(|hour| hour.precipitation).sum()),
            }
        })
        .collect()
}

/// The most frequent condition of the daytime hours (all hours when none is in the daytime);
/// on a tie the more severe one. [`Condition::Unknown`] only counts when nothing else is known.
fn day_condition(hours: &[&Hour], tz: TenantTz) -> Condition {
    let daytime: Vec<&Hour> = hours
        .iter()
        .copied()
        .filter(|hour| DAYTIME.contains(&hour.at.with_timezone(&tz.tz()).hour()))
        .collect();
    let pool = if daytime.is_empty() { hours } else { &daytime };
    let mut counts: Vec<(Condition, usize)> = Vec::new();
    for hour in pool
        .iter()
        .filter(|hour| hour.condition != Condition::Unknown)
    {
        match counts.iter_mut().find(|(c, _)| *c == hour.condition) {
            Some((_, count)) => *count += 1,
            None => counts.push((hour.condition, 1)),
        }
    }
    counts
        .into_iter()
        .max_by_key(|(condition, count)| (*count, condition.severity()))
        .map_or(Condition::Unknown, |(condition, _)| condition)
}

/// Warnings that have not expired, the most severe first, then by onset (rule WE4).
#[must_use]
pub fn active_alerts(alerts: &[Alert], now: DateTime<Utc>) -> Vec<Alert> {
    let mut active: Vec<Alert> = alerts
        .iter()
        .filter(|alert| alert.expires.is_none_or(|expires| expires > now))
        .cloned()
        .collect();
    active.sort_by_key(|alert| (Reverse(alert.severity), alert.onset));
    active
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use rstest::rstest;

    use super::*;

    fn berlin() -> TenantTz {
        TenantTz::parse("Europe/Berlin").unwrap()
    }

    fn at(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, day, hour, minute, 0)
            .unwrap()
    }

    fn hour(at: DateTime<Utc>, temperature: Option<f64>, condition: Condition, rain: f64) -> Hour {
        Hour {
            at,
            temperature,
            condition,
            night: false,
            precipitation: rain,
            precipitation_probability: None,
            wind_speed: None,
            wind_gust: None,
        }
    }

    fn alert(
        id: &str,
        severity: Severity,
        onset_hour: u32,
        expires: Option<DateTime<Utc>>,
    ) -> Alert {
        Alert {
            id: id.to_owned(),
            event: "FROST".to_owned(),
            headline: "h".to_owned(),
            description: "d".to_owned(),
            instruction: None,
            severity,
            onset: Some(at(7, onset_hour, 0)),
            expires,
        }
    }

    fn current(temperature: Option<f64>) -> Current {
        Current {
            observed_at: None,
            temperature,
            condition: Condition::Cloudy,
            night: false,
            wind_speed: None,
            wind_gust: None,
            humidity: None,
            precipitation: None,
            pressure: None,
        }
    }

    #[rstest]
    #[case(Some("clear-day"), Condition::Clear, false)]
    #[case(Some("clear-night"), Condition::Clear, true)]
    #[case(Some("partly-cloudy-night"), Condition::PartlyCloudy, true)]
    #[case(Some("cloudy"), Condition::Cloudy, false)]
    #[case(Some("fog"), Condition::Fog, false)]
    #[case(Some("wind"), Condition::Wind, false)]
    #[case(Some("rain"), Condition::Rain, false)]
    #[case(Some("sleet"), Condition::Sleet, false)]
    #[case(Some("snow"), Condition::Snow, false)]
    #[case(Some("hail"), Condition::Hail, false)]
    #[case(Some("thunderstorm"), Condition::Thunderstorm, false)]
    #[case(Some("tornado"), Condition::Unknown, false)]
    #[case(None, Condition::Unknown, false)]
    fn icons_map_to_conditions(
        #[case] icon: Option<&str>,
        #[case] condition: Condition,
        #[case] night: bool,
    ) {
        assert_eq!(Condition::from_icon(icon), (condition, night));
    }

    #[rstest]
    #[case(Some("minor"), Severity::Minor)]
    #[case(Some("moderate"), Severity::Moderate)]
    #[case(Some("severe"), Severity::Severe)]
    #[case(Some("extreme"), Severity::Extreme)]
    #[case(Some("apocalyptic"), Severity::Minor)]
    #[case(None, Severity::Minor)]
    fn severities_map(#[case] value: Option<&str>, #[case] expected: Severity) {
        assert_eq!(Severity::from_upstream(value), expected);
    }

    #[test]
    fn freshness_is_strictly_below_the_refresh_interval() {
        let fetched = at(7, 12, 0);
        assert!(is_fresh(fetched, at(7, 12, 9), 600));
        assert!(!is_fresh(fetched, at(7, 12, 10), 600));
        assert!(!is_fresh(fetched, at(7, 13, 0), 600));
    }

    /// WG6: 96 hourly entries, now 14:20: the view starts with the running hour and holds 24.
    #[test]
    fn wg6_hours_start_with_the_running_hour() {
        let hours: Vec<Hour> = (0..96)
            .map(|i| {
                hour(
                    at(7, 0, 0) + Duration::hours(i),
                    Some(0.0),
                    Condition::Cloudy,
                    0.0,
                )
            })
            .collect();
        let view = upcoming_hours(&hours, at(7, 14, 20));
        assert_eq!(view.len(), HOURS_SHOWN);
        assert_eq!(view[0].at, at(7, 14, 0));
        assert_eq!(view[23].at, at(8, 13, 0));
    }

    #[test]
    fn hours_are_sorted_and_the_past_is_dropped() {
        let hours = vec![
            hour(at(7, 16, 0), None, Condition::Clear, 0.0),
            hour(at(7, 12, 0), None, Condition::Clear, 0.0),
            hour(at(7, 15, 0), None, Condition::Clear, 0.0),
        ];
        let view = upcoming_hours(&hours, at(7, 15, 59));
        assert_eq!(
            view.iter().map(|h| h.at).collect::<Vec<_>>(),
            vec![at(7, 15, 0), at(7, 16, 0)]
        );
        assert!(upcoming_hours(&hours, at(7, 17, 0)).is_empty());
    }

    /// WG7: rain only at night does not make a rainy day.
    #[test]
    fn wg7_night_hours_do_not_count_for_the_day() {
        // Berlin is UTC+1 in December: 02:00–04:00 UTC is 03:00–05:00 local.
        let mut hours: Vec<Hour> = (0..24)
            .map(|i| {
                hour(
                    at(7, 0, 0) + Duration::hours(i),
                    Some(1.0),
                    Condition::Clear,
                    0.0,
                )
            })
            .collect();
        for entry in &mut hours[2..5] {
            entry.condition = Condition::Rain;
            entry.precipitation = 1.5;
        }
        let day = &days(&hours, berlin(), tz_date(7))[0];
        assert_eq!(day.condition, Condition::Clear);
        assert!((day.precipitation - 4.5).abs() < 1e-9);
    }

    fn tz_date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
    }

    #[test]
    fn a_tie_takes_the_more_severe_condition() {
        // 09:00–12:00 local: two hours rain, two hours clear.
        let hours = vec![
            hour(at(7, 8, 0), None, Condition::Clear, 0.0),
            hour(at(7, 9, 0), None, Condition::Rain, 0.2),
            hour(at(7, 10, 0), None, Condition::Clear, 0.0),
            hour(at(7, 11, 0), None, Condition::Rain, 0.2),
        ];
        assert_eq!(
            days(&hours, berlin(), tz_date(7))[0].condition,
            Condition::Rain
        );
    }

    #[test]
    fn a_day_without_daytime_hours_uses_all_hours_and_unknown_is_a_last_resort() {
        let night = vec![hour(at(7, 1, 0), None, Condition::Snow, 0.0)];
        assert_eq!(
            days(&night, berlin(), tz_date(7))[0].condition,
            Condition::Snow
        );
        let nothing = vec![hour(at(7, 10, 0), None, Condition::Unknown, 0.0)];
        assert_eq!(
            days(&nothing, berlin(), tz_date(7))[0].condition,
            Condition::Unknown
        );
    }

    #[test]
    fn days_cover_today_and_three_more_in_the_local_zone() {
        // 23:30 UTC on the 6th is already the 7th in Berlin.
        let hours: Vec<Hour> = (0..130)
            .map(|i| {
                hour(
                    at(6, 23, 0) + Duration::hours(i),
                    Some(f64::from(i32::try_from(i).unwrap()) - 20.0),
                    Condition::Cloudy,
                    0.0,
                )
            })
            .collect();
        let result = days(&hours, berlin(), tz_date(7));
        assert_eq!(
            result.iter().map(|d| d.date).collect::<Vec<_>>(),
            vec![tz_date(7), tz_date(8), tz_date(9), tz_date(10)]
        );
        // The first local day starts at the very first entry (00:00 local on the 7th).
        assert_eq!(result[0].temperature_min, Some(-20.0));
        assert_eq!(result[0].temperature_max, Some(3.0));
        // Entries before today are not part of any day.
        assert!(
            days(&hours, berlin(), tz_date(8))
                .iter()
                .all(|d| d.date >= tz_date(8))
        );
    }

    #[test]
    fn missing_temperatures_stay_absent() {
        let hours = vec![hour(at(7, 10, 0), None, Condition::Cloudy, 0.04)];
        let day = &days(&hours, berlin(), tz_date(7))[0];
        assert_eq!((day.temperature_min, day.temperature_max), (None, None));
        assert!(day.precipitation.abs() < 1e-9);
    }

    /// WG8, WG9: expired warnings are dropped, the most severe first, then by onset.
    #[test]
    fn wg8_wg9_alerts_are_active_and_ordered() {
        let now = at(7, 12, 0);
        let alerts = vec![
            alert("minor-late", Severity::Minor, 11, None),
            alert(
                "expired",
                Severity::Extreme,
                8,
                Some(now - Duration::minutes(1)),
            ),
            alert(
                "minor-early",
                Severity::Minor,
                9,
                Some(now + Duration::hours(1)),
            ),
            alert(
                "severe",
                Severity::Severe,
                10,
                Some(now + Duration::hours(2)),
            ),
            alert("ends-now", Severity::Severe, 6, Some(now)),
        ];
        let ids: Vec<String> = active_alerts(&alerts, now)
            .into_iter()
            .map(|a| a.id)
            .collect();
        assert_eq!(ids, vec!["severe", "minor-early", "minor-late"]);
    }

    /// WG10 (WE5): without a station temperature the running forecast hour is used.
    #[test]
    fn wg10_missing_temperature_falls_back_to_the_forecast_hour() {
        let snapshot = Snapshot {
            fetched_at: at(7, 12, 0),
            current: current(None),
            hours: vec![
                hour(at(7, 11, 0), Some(5.0), Condition::Cloudy, 0.0),
                hour(at(7, 12, 0), Some(6.5), Condition::Cloudy, 0.0),
            ],
            alerts: vec![],
        };
        let view = build_view(&snapshot, at(7, 12, 20), berlin());
        assert_eq!(view.current.temperature, Some(6.5));

        let mut observed = snapshot.clone();
        observed.current.temperature = Some(-2.0);
        assert_eq!(
            build_view(&observed, at(7, 12, 20), berlin())
                .current
                .temperature,
            Some(-2.0)
        );
    }
}
