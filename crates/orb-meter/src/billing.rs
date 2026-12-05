//! From usage to charges.

use orb_core::{Amount, Duration, OrbError, Ratio, Result, Rounding};

/// Cost of the electricity drawn by `gpu_hours` of active computation at
/// `watts_per_gpu`, at `tariff_per_kwh`.
///
/// `kWh = gpu_hours * watts / 1000`. The result is rounded half-even to a
/// micro-unit.
pub fn energy_charge(
    gpu_hours: Ratio,
    watts_per_gpu: u32,
    tariff_per_kwh: Amount,
) -> Result<Amount> {
    if gpu_hours.is_negative() {
        return Err(OrbError::Invalid("negative GPU-hours".into()));
    }
    let kwh = gpu_hours.checked_mul(Ratio::new(watts_per_gpu as i128, 1000)?)?;
    tariff_per_kwh.mul_ratio(kwh, Rounding::HalfEven)
}

/// A rent bill for a group of identical machines released together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RentBill {
    pub machines: u32,
    /// Billing periods started while the group was held.
    pub periods: u64,
    /// `machines * periods`.
    pub machine_periods: u64,
    pub charge: Amount,
    /// Time paid for but not used: the tail of the last period.
    pub idle_tail: Duration,
}

/// Rent for `machines` held for `held`, billed per started `period` at
/// `rate_per_machine_period` each.
pub fn rent_charge(
    machines: u32,
    held: Duration,
    period: Duration,
    rate_per_machine_period: Amount,
) -> Result<RentBill> {
    if machines == 0 {
        return Err(OrbError::Invalid("no machines".into()));
    }
    let periods = held.periods_started(period)?;
    let machine_periods = periods
        .checked_mul(machines as u64)
        .ok_or(OrbError::Overflow)?;
    let charge = rate_per_machine_period.times(machine_periods as i128)?;
    let idle_tail = Duration::from_secs(periods * period.secs() - held.secs());
    Ok(RentBill {
        machines,
        periods,
        machine_periods,
        charge,
        idle_tail,
    })
}

/// The longest a group of `machines` can be held without the rent passing
/// `limit`, under started-period billing. `None` if even one period is too much.
pub fn longest_hold_within(
    machines: u32,
    period: Duration,
    rate_per_machine_period: Amount,
    limit: Amount,
) -> Result<Option<Duration>> {
    if machines == 0 || !rate_per_machine_period.is_positive() {
        return Err(OrbError::Invalid(
            "need machines and a positive rate".into(),
        ));
    }
    let per_period = rate_per_machine_period.times(machines as i128)?;
    let periods = limit.micro().div_euclid(per_period.micro());
    if periods <= 0 {
        return Ok(None);
    }
    Ok(Some(Duration::from_secs(periods as u64 * period.secs())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_for_six_gpu_hours() {
        // 6 GPU-h at 450 W is 2.7 kWh; at 0.20 per kWh that is 0.54.
        let c = energy_charge(Ratio::from_int(6), 450, Amount::from_cents(20)).unwrap();
        assert_eq!(c, Amount::from_cents(54));
    }

    #[test]
    fn rent_bills_started_periods() {
        let half_hour = Duration::from_minutes(30);
        let rate = Amount::from_cents(80);
        // Five machines for 1 h 36 min: four periods each, 24 min of idle tail.
        let bill = rent_charge(5, Duration::from_secs(5760), half_hour, rate).unwrap();
        assert_eq!(bill.periods, 4);
        assert_eq!(bill.machine_periods, 20);
        assert_eq!(bill.charge, Amount::from_units(16));
        assert_eq!(bill.idle_tail, Duration::from_minutes(24));
        // Exactly on a boundary nothing is wasted.
        let exact = rent_charge(6, Duration::from_secs(5400), half_hour, rate).unwrap();
        assert_eq!(exact.idle_tail, Duration::ZERO);
        assert_eq!(exact.charge, Amount::from_cents(1440));
    }

    #[test]
    fn longest_hold_under_a_limit() {
        let half_hour = Duration::from_minutes(30);
        let rate = Amount::from_cents(80);
        // 14.46 buys three periods of six machines (14.40) but not four.
        let hold = longest_hold_within(6, half_hour, rate, Amount::from_cents(1446)).unwrap();
        assert_eq!(hold, Some(Duration::from_minutes(90)));
        assert_eq!(
            longest_hold_within(6, half_hour, rate, Amount::from_cents(479)).unwrap(),
            None
        );
    }
}
