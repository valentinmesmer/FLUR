// SPDX-License-Identifier: MIT

//! Clock and tenant time zone helpers (concept doc `time-handling`, rules T1–T6).
//!
//! * **T1** Code never calls `Utc::now()` directly; it uses the injected
//!   [`Clock`]. [`SystemClock`] is the only place that reads the real time,
//!   tests use [`FakeClock`].
//! * **T2** Wall-clock → instant conversion ([`TenantTz::to_instant`]):
//!   ambiguous times (DST fall-back) take the earlier instant, non-existent
//!   times (spring-forward) move forward to the first valid instant.
//! * **T3** Day arithmetic happens on [`NaiveDate`], never by adding 24 h to
//!   instants.
//! * **T5** "Completed on day X" is [`TenantTz::local_date`] of the instant.

use std::fmt;
use std::str::FromStr;
use std::sync::{Arc, Mutex, PoisonError};

use chrono::offset::LocalResult;
use chrono::{
    DateTime, Duration, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone, Timelike, Utc,
};
use chrono_tz::Tz;

/// Source of the current time. Inject it; never read the system time directly.
pub trait Clock: Send + Sync + 'static {
    /// The current instant.
    fn now(&self) -> DateTime<Utc>;

    /// "Today" in the tenant's time zone (never the server's local date).
    fn today_in(&self, tz: TenantTz) -> NaiveDate {
        tz.local_date(self.now())
    }
}

/// The real clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// A controllable clock for tests. Clones share the same time.
///
/// ```
/// use chrono::{Duration, TimeZone, Utc};
/// use flur_module_api::time::{Clock, FakeClock};
///
/// let clock = FakeClock::new(Utc.with_ymd_and_hms(2026, 11, 12, 8, 0, 0).unwrap());
/// clock.advance(Duration::hours(2));
/// assert_eq!(clock.now(), Utc.with_ymd_and_hms(2026, 11, 12, 10, 0, 0).unwrap());
/// ```
#[derive(Clone, Debug)]
pub struct FakeClock(Arc<Mutex<DateTime<Utc>>>);

impl FakeClock {
    /// A clock frozen at `now`.
    #[must_use]
    pub fn new(now: DateTime<Utc>) -> Self {
        Self(Arc::new(Mutex::new(now)))
    }

    /// Sets the time.
    pub fn set(&self, now: DateTime<Utc>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = now;
    }

    /// Moves the time forward (or backward for a negative duration).
    pub fn advance(&self, by: Duration) {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *guard += by;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The IANA time zone of a tenant (`tenant.timezone`, e.g. `Europe/Berlin`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TenantTz(Tz);

/// The given string is not an IANA time zone name.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown time zone `{0}`")]
pub struct UnknownTimeZone(pub String);

impl TenantTz {
    /// Parses an IANA name.
    ///
    /// # Errors
    /// [`UnknownTimeZone`] if the name is not in the IANA database.
    pub fn parse(name: &str) -> Result<Self, UnknownTimeZone> {
        name.parse::<Tz>()
            .map(Self)
            .map_err(|_| UnknownTimeZone(name.to_owned()))
    }

    /// The IANA name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.0.name()
    }

    /// The underlying `chrono-tz` zone.
    #[must_use]
    pub fn tz(&self) -> Tz {
        self.0
    }

    /// The tenant-local calendar date of an instant (rule T5).
    #[must_use]
    pub fn local_date(&self, instant: DateTime<Utc>) -> NaiveDate {
        instant.with_timezone(&self.0).date_naive()
    }

    /// Resolves a wall-clock time of the flat to an instant (rule T2).
    ///
    /// * unambiguous: the instant;
    /// * ambiguous (DST fall-back): the earlier instant;
    /// * non-existent (spring-forward gap): the first valid instant after the gap.
    #[must_use]
    pub fn to_instant(&self, date: NaiveDate, time: NaiveTime) -> DateTime<Utc> {
        let naive = date.and_time(time);
        match self.0.from_local_datetime(&naive) {
            LocalResult::Single(dt) => dt.with_timezone(&Utc),
            LocalResult::Ambiguous(earlier, later) => earlier.min(later).with_timezone(&Utc),
            LocalResult::None => self.first_instant_at_or_after(naive),
        }
    }

    /// The instant at which the tenant-local `date` begins (00:00, or the first
    /// valid instant when midnight does not exist).
    #[must_use]
    pub fn start_of_day(&self, date: NaiveDate) -> DateTime<Utc> {
        self.to_instant(date, NaiveTime::MIN)
    }

    /// Smallest instant whose local wall time is ≥ `naive` (used for gaps).
    fn first_instant_at_or_after(&self, naive: NaiveDateTime) -> DateTime<Utc> {
        let naive = naive.with_nanosecond(0).unwrap_or(naive);
        let local = |seconds: i64| {
            DateTime::from_timestamp(seconds, 0)
                .unwrap_or_default()
                .with_timezone(&self.0)
                .naive_local()
        };
        let base = naive.and_utc().timestamp();
        // Offsets lie within -12h..=+14h, so these bounds bracket the answer.
        let mut low = base - 15 * 3600;
        let mut high = base + 15 * 3600;
        debug_assert!(local(low) < naive && local(high) >= naive);
        // Binary search over whole seconds: local time is monotonic around a gap.
        while high - low > 1 {
            let mid = low + (high - low) / 2;
            if local(mid) >= naive {
                high = mid;
            } else {
                low = mid;
            }
        }
        DateTime::from_timestamp(high, 0).unwrap_or_default()
    }

    /// UTC offset (in seconds) in effect at `instant`; for diagnostics and tests.
    #[must_use]
    pub fn offset_seconds_at(&self, instant: DateTime<Utc>) -> i32 {
        instant
            .with_timezone(&self.0)
            .offset()
            .fix()
            .local_minus_utc()
    }
}

impl fmt::Display for TenantTz {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for TenantTz {
    type Err = UnknownTimeZone;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn berlin() -> TenantTz {
        TenantTz::parse("Europe/Berlin").unwrap()
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn time(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap()
    }

    // TH1: completion at 23:30 Europe/Berlin (22:30 UTC) -> completion day = Berlin date
    #[test]
    fn th1_completion_day_is_the_tenant_local_date() {
        let completed = utc(2026, 11, 12, 22, 30);
        assert_eq!(berlin().local_date(completed), date(2026, 11, 12));
        // 23:30 UTC on 12 Nov is already 13 Nov in Berlin
        assert_eq!(
            berlin().local_date(utc(2026, 11, 12, 23, 30)),
            date(2026, 11, 13)
        );
    }

    // TH2: Monday 2026-03-23 00:00 -> Monday 2026-03-30 00:00 Europe/Berlin = 167 h
    #[test]
    fn th2_week_across_spring_forward_is_167_hours() {
        let start = berlin().start_of_day(date(2026, 3, 23));
        let end = berlin().start_of_day(date(2026, 3, 30));
        assert_eq!(end - start, Duration::hours(167));
    }

    // TH3: wall time 02:30 on 2026-03-29 Europe/Berlin -> resolves to 03:00 local
    #[test]
    fn th3_nonexistent_time_moves_to_first_valid_instant() {
        let instant = berlin().to_instant(date(2026, 3, 29), time(2, 30));
        let local = instant.with_timezone(&berlin().tz()).naive_local();
        assert_eq!(local, date(2026, 3, 29).and_time(time(3, 0)));
        assert_eq!(instant, utc(2026, 3, 29, 1, 0));
    }

    // TH4: wall time 02:30 on 2026-10-25 Europe/Berlin -> the earlier 02:30 (CEST)
    #[test]
    fn th4_ambiguous_time_takes_the_earlier_instant() {
        let instant = berlin().to_instant(date(2026, 10, 25), time(2, 30));
        assert_eq!(instant, utc(2026, 10, 25, 0, 30));
        assert_eq!(berlin().offset_seconds_at(instant), 2 * 3600);
    }

    #[rstest]
    #[case(date(2026, 1, 15), time(8, 0), utc(2026, 1, 15, 7, 0))]
    #[case(date(2026, 7, 15), time(8, 0), utc(2026, 7, 15, 6, 0))]
    fn unambiguous_times_convert_exactly(
        #[case] day: NaiveDate,
        #[case] wall: NaiveTime,
        #[case] expected: DateTime<Utc>,
    ) {
        assert_eq!(berlin().to_instant(day, wall), expected);
    }

    #[test]
    fn today_uses_the_tenant_zone_not_utc() {
        let clock = FakeClock::new(utc(2026, 11, 12, 23, 30));
        assert_eq!(clock.today_in(berlin()), date(2026, 11, 13));
        let utc_zone = TenantTz::parse("UTC").unwrap();
        assert_eq!(clock.today_in(utc_zone), date(2026, 11, 12));
    }

    #[test]
    fn fake_clock_clones_share_time() {
        let a = FakeClock::new(utc(2026, 1, 1, 0, 0));
        let b = a.clone();
        a.advance(Duration::days(1));
        assert_eq!(b.now(), utc(2026, 1, 2, 0, 0));
        b.set(utc(2030, 1, 1, 0, 0));
        assert_eq!(a.now(), utc(2030, 1, 1, 0, 0));
    }

    #[test]
    fn unknown_zone_is_rejected() {
        assert_eq!(
            TenantTz::parse("Mars/Olympus"),
            Err(UnknownTimeZone("Mars/Olympus".to_owned()))
        );
        assert_eq!(berlin().to_string(), "Europe/Berlin");
    }
}
