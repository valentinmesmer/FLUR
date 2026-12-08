// SPDX-License-Identifier: MIT

//! Pure departure logic: filters (TR3), delays (TR4), freshness (TR5).
//!
//! No IO, no clock: the upstream already delivers planned and realtime times; the delay is
//! computed from them by [`delay_minutes`].

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::{Config, Grouping, TransportType};

/// Which way along its line a trip runs, from the GTFS `directionId` of the upstream
/// (`0` outward, `1` return; the meaning is unverified, concept doc `module-transit`). Lines of
/// one stop that run the same way share it, whatever their destination (rule TR6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// Outward (`0`).
    Outward,
    /// Return (`1`).
    Return,
}

impl Direction {
    /// Reads a `directionId`; `None` for anything but `0` and `1`.
    #[must_use]
    pub fn from_direction_id(direction_id: &str) -> Option<Self> {
        match direction_id {
            "0" => Some(Self::Outward),
            "1" => Some(Self::Return),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Outward => "outward",
            Self::Return => "return",
        }
    }
}

/// A normalized departure as delivered by the upstream. Serializable because
/// the normalized departures of a stop are cached (rule TR5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Departure {
    /// Line label, e.g. `U2`.
    pub line: String,
    /// Destination text.
    pub destination: String,
    /// Transport type.
    pub transport_type: TransportType,
    /// Direction along the line, if the upstream names one.
    pub direction: Option<Direction>,
    /// Planned departure.
    pub planned_at: DateTime<Utc>,
    /// Realtime departure (equals `planned_at` without realtime data).
    pub realtime_at: DateTime<Utc>,
    /// Delay in minutes (rule TR4).
    pub delay_minutes: i32,
    /// The trip is cancelled (`cancelled || tripCancelled`).
    pub cancelled: bool,
    /// The times come from realtime data; `false` means timetable only (rule TR7).
    pub realtime: bool,
    /// Disruption messages (alert headers).
    pub messages: Vec<String>,
}

/// A departure as the widget shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = TransitDepartureView)]
pub struct DepartureView {
    /// Line label.
    pub line: String,
    /// Destination text.
    pub destination: String,
    /// Transport type (the widget colours the line badge by it).
    pub transport_type: TransportType,
    /// Direction along the line; departures of one direction are grouped (rule TR6).
    pub direction: Option<Direction>,
    /// Planned departure.
    pub planned_at: DateTime<Utc>,
    /// Realtime departure.
    pub realtime_at: DateTime<Utc>,
    /// Delay in minutes.
    pub delay_minutes: i32,
    /// Delay exceeds the configured threshold (rule TR4).
    pub delayed: bool,
    /// The trip is cancelled.
    pub cancelled: bool,
    /// The times come from realtime data; `false` means timetable only (rule TR7).
    pub realtime: bool,
    /// Disruption messages.
    pub messages: Vec<String>,
}

/// Rounded minutes of `realtime − planned` (half a minute rounds up); the delay of rule TR4.
#[must_use]
pub fn delay_minutes(planned: DateTime<Utc>, realtime: DateTime<Utc>) -> i32 {
    let seconds = realtime.signed_duration_since(planned).num_seconds();
    i32::try_from((seconds + 30).div_euclid(60)).unwrap_or(i32::MAX)
}

/// `true` if the delay exceeds the threshold (rule TR4).
#[must_use]
pub fn is_delayed(delay_minutes: i32, threshold_minutes: u8) -> bool {
    delay_minutes > i32::from(threshold_minutes)
}

/// `true` while a cached snapshot is younger than `refresh_seconds` (rule TR5):
/// only then is the upstream not asked again.
#[must_use]
pub fn is_fresh(fetched_at: DateTime<Utc>, now: DateTime<Utc>, refresh_seconds: u32) -> bool {
    now.signed_duration_since(fetched_at) < chrono::Duration::seconds(i64::from(refresh_seconds))
}

/// Departures a board holds: the widget sizes decide how many of them they show.
pub const BOARD_SIZE: usize = 30;

/// Departures per group (a type, or a direction of a type) of a grouped board (rule TR6).
pub const GROUP_SIZE: usize = 10;

/// Builds the board (rule TR3): keeps the configured transport types and orders by realtime
/// departure. Ungrouped it keeps at most [`BOARD_SIZE`]; grouped (rule TR6) at most
/// [`GROUP_SIZE`] per group, so a busy bus line cannot push a rare train off the board.
#[must_use]
pub fn select_departures(departures: &[Departure], config: &Config) -> Vec<DepartureView> {
    let mut matching: Vec<&Departure> = departures
        .iter()
        .filter(|d| config.transport_types.contains(&d.transport_type))
        .collect();
    matching.sort_by_key(|d| d.realtime_at);

    let mut seen: HashMap<(&str, &str), usize> = HashMap::new();
    let kept = matching.into_iter().filter(|d| {
        let key = match config.grouping {
            Grouping::None => return true,
            Grouping::Type => (d.transport_type.as_api(), ""),
            Grouping::TypeDirection => (
                d.transport_type.as_api(),
                d.direction.map_or("", Direction::as_str),
            ),
        };
        let count = seen.entry(key).or_default();
        *count += 1;
        *count <= GROUP_SIZE
    });
    let limit = match config.grouping {
        Grouping::None => BOARD_SIZE,
        Grouping::Type | Grouping::TypeDirection => usize::MAX,
    };

    kept.take(limit)
        .map(|d| DepartureView {
            line: d.line.clone(),
            destination: d.destination.clone(),
            transport_type: d.transport_type,
            direction: d.direction,
            planned_at: d.planned_at,
            realtime_at: d.realtime_at,
            delay_minutes: d.delay_minutes,
            delayed: is_delayed(d.delay_minutes, config.delay_threshold_minutes),
            cancelled: d.cancelled,
            realtime: d.realtime,
            messages: d.messages.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use rstest::rstest;

    use super::*;

    /// TR5: a snapshot is fresh for `refresh_seconds` (lower bound inclusive, upper bound exclusive).
    #[rstest]
    #[case(0, true)]
    #[case(29, true)]
    #[case(30, false)]
    #[case(31, false)]
    fn tr5_freshness_window(#[case] age_seconds: i64, #[case] fresh: bool) {
        let fetched = Utc.with_ymd_and_hms(2026, 11, 12, 8, 0, 0).unwrap();
        let now = fetched + chrono::Duration::seconds(age_seconds);
        assert_eq!(is_fresh(fetched, now, 30), fresh);
    }

    #[test]
    fn a_snapshot_from_the_future_counts_as_fresh() {
        let now = Utc.with_ymd_and_hms(2026, 11, 12, 8, 0, 0).unwrap();
        assert!(is_fresh(now + chrono::Duration::seconds(5), now, 30));
    }

    #[rstest]
    #[case(0, 2, false)]
    #[case(2, 2, false)]
    #[case(3, 2, true)]
    #[case(-1, 0, false)]
    #[case(1, 0, true)]
    fn tr4_delay_threshold(#[case] delay: i32, #[case] threshold: u8, #[case] delayed: bool) {
        assert_eq!(is_delayed(delay, threshold), delayed);
    }

    /// TG9: rounded minutes of `departure − scheduledDeparture`.
    #[rstest]
    #[case(0, 0)]
    #[case(29, 0)]
    #[case(30, 1)]
    #[case(180, 3)]
    #[case(200, 3)]
    #[case(-90, -1)]
    fn tg9_delay_is_rounded_minutes(#[case] seconds: i64, #[case] minutes: i32) {
        let planned = Utc.with_ymd_and_hms(2026, 11, 12, 8, 0, 0).unwrap();
        let realtime = planned + chrono::Duration::seconds(seconds);
        assert_eq!(delay_minutes(planned, realtime), minutes);
    }

    fn dep(line: &str, transport_type: TransportType, minute: u32) -> Departure {
        let at = Utc.with_ymd_and_hms(2026, 11, 12, 8, minute, 0).unwrap();
        Departure {
            line: line.to_owned(),
            destination: "Ziel".to_owned(),
            transport_type,
            direction: Some(Direction::Outward),
            planned_at: at,
            realtime_at: at,
            delay_minutes: 0,
            cancelled: false,
            realtime: true,
            messages: vec![],
        }
    }

    fn config() -> Config {
        Config::sample()
    }

    /// TG1: more matching departures than the board holds → the next [`BOARD_SIZE`].
    #[test]
    fn tg1_limits_to_the_board_size() {
        let departures: Vec<_> = (0..45)
            .map(|m| dep("U2", TransportType::Ubahn, m))
            .collect();
        assert_eq!(select_departures(&departures, &config()).len(), BOARD_SIZE);
    }

    fn grouped(grouping: Grouping) -> Config {
        Config {
            transport_types: vec![TransportType::Ubahn, TransportType::Bus],
            grouping,
            ..config()
        }
    }

    /// TG7 (TR6): grouped by type, every line of a type shares the type's [`GROUP_SIZE`].
    #[test]
    fn tg7_group_by_type_caps_the_type() {
        let mut departures: Vec<_> = (0..6).map(|m| dep("54", TransportType::Bus, m)).collect();
        departures.extend((0..6).map(|m| dep("100", TransportType::Bus, m)));
        let view = select_departures(&departures, &grouped(Grouping::Type));
        assert_eq!(view.len(), GROUP_SIZE);
    }

    /// TG6 (TR6): a busy line keeps [`GROUP_SIZE`] departures and leaves room for the rest.
    #[test]
    fn tg6_a_busy_line_cannot_push_others_off() {
        let mut departures: Vec<_> = (0..14).map(|m| dep("54", TransportType::Bus, m)).collect();
        departures.push(dep("U2", TransportType::Ubahn, 30));
        let view = select_departures(&departures, &grouped(Grouping::TypeDirection));
        let buses = view.iter().filter(|d| d.line == "54").count();
        assert_eq!((buses, view.len()), (GROUP_SIZE, GROUP_SIZE + 1));
        assert_eq!(view.last().unwrap().line, "U2");
    }

    /// TG8 (TR6): lines running the same way share one direction and its [`GROUP_SIZE`];
    /// the other way is a group of its own.
    #[test]
    fn tg8_a_direction_spans_lines() {
        let mut departures = Vec::new();
        for m in 0..14 {
            departures.push(dep("U2", TransportType::Ubahn, m));
            departures.push(dep("U8", TransportType::Ubahn, m));
            let mut back = dep("U2", TransportType::Ubahn, m);
            back.direction = Some(Direction::Return);
            departures.push(back);
        }
        let view = select_departures(&departures, &grouped(Grouping::TypeDirection));
        let outward = view
            .iter()
            .filter(|d| d.direction == Some(Direction::Outward));
        assert_eq!((outward.count(), view.len()), (GROUP_SIZE, 2 * GROUP_SIZE));
    }

    #[rstest]
    #[case("0", Some(Direction::Outward))]
    #[case("1", Some(Direction::Return))]
    #[case("2", None)]
    #[case("", None)]
    fn tr6_direction_from_direction_id(#[case] id: &str, #[case] direction: Option<Direction>) {
        assert_eq!(Direction::from_direction_id(id), direction);
    }

    #[test]
    fn orders_by_realtime_not_planned() {
        let mut late = dep("U2", TransportType::Ubahn, 1);
        late.realtime_at += chrono::Duration::minutes(10);
        late.delay_minutes = 10;
        let early = dep("U2", TransportType::Ubahn, 5);
        let view = select_departures(&[late.clone(), early.clone()], &config());
        assert_eq!(view[0].planned_at, early.planned_at);
        assert_eq!(view[1].planned_at, late.planned_at);
        assert!(view[1].delayed);
        assert!(!view[0].delayed);
    }

    #[test]
    fn filters_transport_types() {
        let departures = vec![
            dep("U2", TransportType::Ubahn, 1),
            dep("54", TransportType::Bus, 2),
            dep("S1", TransportType::Sbahn, 3),
        ];
        let view = select_departures(&departures, &config());
        let lines: Vec<_> = view.iter().map(|d| d.line.as_str()).collect();
        assert_eq!(lines, ["U2"]);

        let cfg = Config {
            transport_types: vec![TransportType::Bus, TransportType::Sbahn],
            ..config()
        };
        let lines: Vec<_> = select_departures(&departures, &cfg)
            .into_iter()
            .map(|d| d.line)
            .collect();
        assert_eq!(lines, ["54", "S1"]);
    }

    #[test]
    fn cancelled_departures_are_kept_and_flagged() {
        let mut cancelled = dep("U2", TransportType::Ubahn, 1);
        cancelled.cancelled = true;
        cancelled.messages = vec!["Fahrtausfall".to_owned()];
        let view = select_departures(&[cancelled], &config());
        assert!(view[0].cancelled);
        assert_eq!(view[0].messages, ["Fahrtausfall"]);
    }

    /// TG12 (TR7): the timetable-only flag reaches the view.
    #[test]
    fn tg12_realtime_flag_is_passed_through() {
        let mut timetable = dep("U2", TransportType::Ubahn, 1);
        timetable.realtime = false;
        let view = select_departures(&[timetable], &config());
        assert!(!view[0].realtime);
    }
}
