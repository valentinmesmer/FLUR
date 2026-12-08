// SPDX-License-Identifier: MIT

//! Pure departure logic: filters (MV3), delays (MV4), freshness (MV5).
//!
//! No IO, no clock: the upstream already delivers planned and realtime times.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::{Config, Grouping, TransportType};

/// Which way along its line a trip runs. The upstream marks it in the line id
/// (`swm:010U2:G:H:016`: `H` outward, `R` return); lines of one stop that run the same
/// way share it, whatever their destination (rule MV6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// Outward (`H`).
    Outward,
    /// Return (`R`).
    Return,
}

impl Direction {
    /// Reads the direction segment of an upstream line id; `None` if it has none.
    #[must_use]
    pub fn from_line_id(line_id: &str) -> Option<Self> {
        match line_id.split(':').nth(3)? {
            "H" => Some(Self::Outward),
            "R" => Some(Self::Return),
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
/// the normalized departures of a stop are cached (rule MV5).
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
    /// Delay in minutes as reported by the upstream.
    pub delay_minutes: i32,
    /// The trip is cancelled.
    pub cancelled: bool,
    /// Disruption messages.
    pub messages: Vec<String>,
}

/// A departure as the widget shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct DepartureView {
    /// Line label.
    pub line: String,
    /// Destination text.
    pub destination: String,
    /// Transport type (the widget colours the line badge by it).
    pub transport_type: TransportType,
    /// Direction along the line; departures of one direction are grouped (rule MV6).
    pub direction: Option<Direction>,
    /// Planned departure.
    pub planned_at: DateTime<Utc>,
    /// Realtime departure.
    pub realtime_at: DateTime<Utc>,
    /// Delay in minutes.
    pub delay_minutes: i32,
    /// Delay exceeds the configured threshold (rule MV4).
    pub delayed: bool,
    /// The trip is cancelled.
    pub cancelled: bool,
    /// Disruption messages.
    pub messages: Vec<String>,
}

/// `true` if the delay exceeds the threshold (rule MV4).
#[must_use]
pub fn is_delayed(delay_minutes: i32, threshold_minutes: u8) -> bool {
    delay_minutes > i32::from(threshold_minutes)
}

/// `true` while a cached snapshot is younger than `refresh_seconds` (rule MV5):
/// only then is the upstream not asked again.
#[must_use]
pub fn is_fresh(fetched_at: DateTime<Utc>, now: DateTime<Utc>, refresh_seconds: u32) -> bool {
    now.signed_duration_since(fetched_at) < chrono::Duration::seconds(i64::from(refresh_seconds))
}

/// Departures a board holds: the widget sizes decide how many of them they show.
pub const BOARD_SIZE: usize = 30;

/// Departures per group (a type, or a direction of a type) of a grouped board (rule MV6).
pub const GROUP_SIZE: usize = 10;

/// Builds the board (rule MV3): keeps the configured transport types and orders by realtime
/// departure. Ungrouped it keeps at most [`BOARD_SIZE`]; grouped (rule MV6) at most
/// [`GROUP_SIZE`] per group and [`GROUPED_BOARD_SIZE`] in all, so a busy bus line cannot push
/// a rare train off the board.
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
            messages: d.messages.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use rstest::rstest;

    use super::*;

    /// MV5: a snapshot is fresh for `refresh_seconds` (lower bound inclusive, upper bound exclusive).
    #[rstest]
    #[case(0, true)]
    #[case(29, true)]
    #[case(30, false)]
    #[case(31, false)]
    fn mv5_freshness_window(#[case] age_seconds: i64, #[case] fresh: bool) {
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
    fn mv4_delay_threshold(#[case] delay: i32, #[case] threshold: u8, #[case] delayed: bool) {
        assert_eq!(is_delayed(delay, threshold), delayed);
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
            messages: vec![],
        }
    }

    fn config() -> Config {
        Config::sample()
    }

    /// MG2: more matching departures than the board holds → the next [`BOARD_SIZE`].
    #[test]
    fn mg2_limits_to_the_board_size() {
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

    /// MV6: grouped by type, every line of a type shares the type's [`GROUP_SIZE`].
    #[test]
    fn mv6_group_by_type_caps_the_type() {
        let mut departures: Vec<_> = (0..6).map(|m| dep("54", TransportType::Bus, m)).collect();
        departures.extend((0..6).map(|m| dep("100", TransportType::Bus, m)));
        let view = select_departures(&departures, &grouped(Grouping::Type));
        assert_eq!(view.len(), GROUP_SIZE);
    }

    /// MV6: a busy line keeps [`GROUP_SIZE`] departures and leaves room for the rest.
    #[test]
    fn mv6_a_busy_line_cannot_push_others_off() {
        let mut departures: Vec<_> = (0..14).map(|m| dep("54", TransportType::Bus, m)).collect();
        departures.push(dep("U2", TransportType::Ubahn, 30));
        let view = select_departures(&departures, &grouped(Grouping::TypeDirection));
        let buses = view.iter().filter(|d| d.line == "54").count();
        assert_eq!((buses, view.len()), (GROUP_SIZE, GROUP_SIZE + 1));
        assert_eq!(view.last().unwrap().line, "U2");
    }

    /// MV6: lines running the same way share one direction and its [`GROUP_SIZE`];
    /// the other way is a group of its own.
    #[test]
    fn mv6_a_direction_spans_lines() {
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
    #[case("swm:010U2:G:H:016", Some(Direction::Outward))]
    #[case("swm:010U2:G:R:016", Some(Direction::Return))]
    #[case("swm:010U2:G:X:016", None)]
    #[case("swm:010U2", None)]
    fn mv6_direction_from_line_id(#[case] line_id: &str, #[case] direction: Option<Direction>) {
        assert_eq!(Direction::from_line_id(line_id), direction);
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
}
