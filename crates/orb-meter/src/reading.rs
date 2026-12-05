//! Cumulative meter readings.

use orb_core::{Digest, Duration, Hasher, Instant, MeterId, OrbError, Ratio, Result};

/// One reading of a cumulative counter, in thousandths of the counting unit
/// (watt-hours for an energy meter, milli-GPU-hours for a compute meter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub at: Instant,
    pub counter: u64,
}

/// A stretch with no reading for longer than the reporting interval allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap {
    pub from: Instant,
    pub to: Instant,
    pub length: Duration,
}

/// Readings from one meter, in time order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    meter: MeterId,
    readings: Vec<Reading>,
}

impl Series {
    pub fn new(meter: MeterId) -> Series {
        Series {
            meter,
            readings: Vec::new(),
        }
    }

    pub fn meter(&self) -> MeterId {
        self.meter
    }

    pub fn readings(&self) -> &[Reading] {
        &self.readings
    }

    pub fn len(&self) -> usize {
        self.readings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.readings.is_empty()
    }

    /// Appends a reading. Time must advance and the counter must not fall:
    /// a cumulative counter that goes backwards has been reset or replaced,
    /// and the series can no longer vouch for the total.
    pub fn push(&mut self, at: Instant, counter: u64) -> Result<()> {
        if let Some(last) = self.readings.last() {
            if at <= last.at {
                return Err(OrbError::Invalid(format!(
                    "reading at {at} does not follow {}",
                    last.at
                )));
            }
            if counter < last.counter {
                return Err(OrbError::Invalid(format!(
                    "counter fell from {} to {counter}",
                    last.counter
                )));
            }
        }
        self.readings.push(Reading { at, counter });
        Ok(())
    }

    /// Total registered between the first and the last reading.
    pub fn total(&self) -> u64 {
        match (self.readings.first(), self.readings.last()) {
            (Some(a), Some(b)) => b.counter - a.counter,
            _ => 0,
        }
    }

    /// Time covered by the series.
    pub fn span(&self) -> Duration {
        match (self.readings.first(), self.readings.last()) {
            (Some(a), Some(b)) => b.at.saturating_since(a.at),
            _ => Duration::ZERO,
        }
    }

    /// The counter at an arbitrary instant inside the series, interpolated
    /// linearly between the neighbouring readings. Exact as a fraction.
    pub fn counter_at(&self, at: Instant) -> Result<Ratio> {
        let (first, last) = match (self.readings.first(), self.readings.last()) {
            (Some(a), Some(b)) => (a, b),
            _ => return Err(OrbError::Invalid("series is empty".into())),
        };
        if at < first.at || at > last.at {
            return Err(OrbError::Invalid(format!("{at} is outside the series")));
        }
        let i = self.readings.partition_point(|r| r.at <= at);
        let before = self.readings[i - 1];
        if before.at == at || i == self.readings.len() {
            return Ok(Ratio::from_int(before.counter as i128));
        }
        let after = self.readings[i];
        let slope = Ratio::new(
            (after.counter - before.counter) as i128,
            (after.at.secs() - before.at.secs()) as i128,
        )?;
        let elapsed = Ratio::from_int((at.secs() - before.at.secs()) as i128);
        Ratio::from_int(before.counter as i128).checked_add(slope.checked_mul(elapsed)?)
    }

    /// Usage between two instants inside the series.
    pub fn usage_between(&self, from: Instant, to: Instant) -> Result<Ratio> {
        if to < from {
            return Err(OrbError::Invalid("interval runs backwards".into()));
        }
        self.counter_at(to)?.checked_sub(self.counter_at(from)?)
    }

    /// Stretches longer than `max_interval` without a reading.
    pub fn gaps(&self, max_interval: Duration) -> Vec<Gap> {
        self.readings
            .windows(2)
            .filter_map(|w| {
                let length = w[1].at.saturating_since(w[0].at);
                (length > max_interval).then_some(Gap {
                    from: w[0].at,
                    to: w[1].at,
                    length,
                })
            })
            .collect()
    }

    /// Mean rate over the series, in counter units per hour.
    pub fn mean_rate_per_hour(&self) -> Result<Ratio> {
        let secs = self.span().secs();
        if secs == 0 {
            return Err(OrbError::DivisionByZero);
        }
        Ratio::new(self.total() as i128 * 3600, secs as i128)
    }

    /// A digest that fixes the meter and every reading. Two parties holding
    /// the same digest hold the same series.
    pub fn commit(&self) -> Digest {
        let mut h = Hasher::new();
        h.update(b"orb/meter/v1");
        h.u64(self.meter.raw());
        h.u64(self.readings.len() as u64);
        for r in &self.readings {
            h.u64(r.at.secs());
            h.u64(r.counter);
        }
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: u64) -> Instant {
        Instant::from_secs(s)
    }

    fn series() -> Series {
        let mut s = Series::new(MeterId(3));
        s.push(t(0), 1_000).unwrap();
        s.push(t(900), 1_450).unwrap();
        s.push(t(1800), 1_900).unwrap();
        s.push(t(5400), 2_700).unwrap();
        s
    }

    #[test]
    fn totals_and_rates() {
        let s = series();
        assert_eq!(s.total(), 1_700);
        assert_eq!(s.span(), Duration::from_minutes(90));
        // 1700 over 1.5 h
        assert_eq!(
            s.mean_rate_per_hour().unwrap(),
            Ratio::new(3400, 3).unwrap()
        );
    }

    #[test]
    fn interpolation_is_exact() {
        let s = series();
        assert_eq!(s.counter_at(t(450)).unwrap(), Ratio::from_int(1_225));
        assert_eq!(s.counter_at(t(900)).unwrap(), Ratio::from_int(1_450));
        assert_eq!(s.counter_at(t(5400)).unwrap(), Ratio::from_int(2_700));
        // 800 over 3600 s is 2/9 per second.
        assert_eq!(
            s.counter_at(t(1801)).unwrap(),
            Ratio::new(17_102, 9).unwrap()
        );
        assert_eq!(
            s.usage_between(t(450), t(1800)).unwrap(),
            Ratio::from_int(675)
        );
        assert!(s.counter_at(t(5401)).is_err());
    }

    #[test]
    fn gaps_are_reported() {
        let s = series();
        let gaps = s.gaps(Duration::from_minutes(15));
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].length, Duration::from_hours(1));
        assert!(s.gaps(Duration::from_hours(1)).is_empty());
    }

    #[test]
    fn counters_do_not_run_backwards() {
        let mut s = series();
        assert!(s.push(t(5400), 2_800).is_err());
        assert!(s.push(t(6000), 2_699).is_err());
        assert!(s.push(t(6000), 2_700).is_ok());
    }

    #[test]
    fn commitment_changes_with_any_reading() {
        let a = series();
        let mut b = Series::new(MeterId(3));
        b.push(t(0), 1_000).unwrap();
        b.push(t(900), 1_451).unwrap();
        b.push(t(1800), 1_900).unwrap();
        b.push(t(5400), 2_700).unwrap();
        assert_ne!(a.commit(), b.commit());
        assert_eq!(a.commit(), series().commit());
    }
}
