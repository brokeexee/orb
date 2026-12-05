//! Model time: whole seconds on a single clock.
//!
//! The model has no wall clock. Callers pass an [`Instant`] into every
//! operation, which keeps every run reproducible.

use crate::error::{OrbError, Result};
use std::fmt;

/// Seconds since the start of the scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Instant(u64);

/// A non-negative span of seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Duration(u64);

impl Instant {
    pub const EPOCH: Instant = Instant(0);

    pub const fn from_secs(s: u64) -> Instant {
        Instant(s)
    }

    /// An instant on day zero given as hours, minutes, seconds.
    pub const fn hms(h: u64, m: u64, s: u64) -> Instant {
        Instant(h * 3600 + m * 60 + s)
    }

    pub const fn secs(self) -> u64 {
        self.0
    }

    pub fn plus(self, d: Duration) -> Instant {
        Instant(self.0.checked_add(d.0).expect("instant overflow"))
    }

    /// Time elapsed since `earlier`; an error if `earlier` is in the future.
    pub fn since(self, earlier: Instant) -> Result<Duration> {
        self.0
            .checked_sub(earlier.0)
            .map(Duration)
            .ok_or_else(|| OrbError::Invalid(format!("{earlier} is after {self}")))
    }

    /// Like [`Instant::since`] but clamps at zero.
    pub fn saturating_since(self, earlier: Instant) -> Duration {
        Duration(self.0.saturating_sub(earlier.0))
    }
}

impl Duration {
    pub const ZERO: Duration = Duration(0);

    pub const fn from_secs(s: u64) -> Duration {
        Duration(s)
    }

    pub const fn from_minutes(m: u64) -> Duration {
        Duration(m * 60)
    }

    pub const fn from_hours(h: u64) -> Duration {
        Duration(h * 3600)
    }

    pub const fn secs(self) -> u64 {
        self.0
    }

    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// Whole periods of length `period` that have started within the span.
    /// A span of one second with a half-hour period counts as one period.
    pub fn periods_started(self, period: Duration) -> Result<u64> {
        if period.0 == 0 {
            return Err(OrbError::DivisionByZero);
        }
        Ok(self.0.div_ceil(period.0))
    }

    /// Whole periods fully contained in the span.
    pub fn periods_completed(self, period: Duration) -> Result<u64> {
        if period.0 == 0 {
            return Err(OrbError::DivisionByZero);
        }
        Ok(self.0 / period.0)
    }
}

fn clock(total: u64) -> String {
    let (h, m, s) = (total / 3600, (total / 60) % 60, total % 60);
    format!("{h:02}:{m:02}:{s:02}")
}

impl fmt::Display for Instant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let day = self.0 / 86_400;
        if day == 0 {
            write!(f, "{}", clock(self.0))
        } else {
            write!(f, "d{day} {}", clock(self.0 % 86_400))
        }
    }
}

impl fmt::Display for Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", clock(self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_text() {
        assert_eq!(Instant::hms(10, 52, 30).to_string(), "10:52:30");
        assert_eq!(Instant::from_secs(90_000).to_string(), "d1 01:00:00");
        assert_eq!(Duration::from_minutes(95).to_string(), "01:35:00");
    }

    #[test]
    fn periods() {
        let half_hour = Duration::from_minutes(30);
        assert_eq!(
            Duration::from_secs(1).periods_started(half_hour).unwrap(),
            1
        );
        assert_eq!(
            Duration::from_secs(1800)
                .periods_started(half_hour)
                .unwrap(),
            1
        );
        assert_eq!(
            Duration::from_secs(1801)
                .periods_started(half_hour)
                .unwrap(),
            2
        );
        assert_eq!(
            Duration::from_secs(1801)
                .periods_completed(half_hour)
                .unwrap(),
            1
        );
        assert!(Duration::from_secs(1)
            .periods_started(Duration::ZERO)
            .is_err());
    }

    #[test]
    fn since_refuses_negative_spans() {
        let a = Instant::from_secs(10);
        let b = Instant::from_secs(4);
        assert_eq!(a.since(b).unwrap().secs(), 6);
        assert!(b.since(a).is_err());
        assert!(b.saturating_since(a).is_zero());
    }
}
