//! How many GPUs should one job rent?
//!
//! The job has a fixed price and needs a fixed amount of computation. Part
//! of the work is preparation that does not parallelise; the rest divides
//! evenly across the rented GPUs. Rent is billed per started period for
//! every GPU in the group until the group is released.
//!
//! More GPUs finish sooner, but each started period is paid for by all of
//! them, so the bill is a step function of group size and is not monotone.
//! [`Contract::row`] computes one group size exactly; [`Contract::table`]
//! lists several.

use orb_core::{Amount, Duration, Instant, OrbError, Ratio, Result, Rounding};
use orb_meter::{energy_charge, rent_charge};

/// The fixed terms of the job and of its inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contract {
    /// Paid by the customer on acceptance.
    pub price: Amount,
    /// Paid to the human reviewer, once.
    pub review_fee: Amount,
    pub rate_per_gpu_hour: Amount,
    /// Computation the job actually needs, in GPU-hours.
    pub active_gpu_hours: u32,
    pub watts_per_gpu: u32,
    pub tariff_per_kwh: Amount,
    /// Serial preparation: the whole group waits for it.
    pub prep: Duration,
    /// Parallel work, expressed as time on a single GPU.
    pub shared: Duration,
    /// Billing period for rent.
    pub period: Duration,
    /// When the group is rented.
    pub start: Instant,
    /// The reviewer's slot, measured from `start`.
    pub review_after: Duration,
    /// Delay the plan should be able to absorb.
    pub late_input: Duration,
}

/// The result for one group size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub gpus: u32,
    /// Billing periods started before the result is ready.
    pub periods: u64,
    /// `gpus * periods`.
    pub gpu_periods: u64,
    /// GPU time paid for and not used.
    pub unused_gpu_time: Duration,
    /// Seconds from `start` to a ready result, exact.
    pub ready_after: Ratio,
    /// The same as a clock time, rounded to the nearest second.
    pub ready_at: Instant,
    pub rent: Amount,
    pub energy: Amount,
    pub total_cost: Amount,
    /// `price - total_cost`.
    pub net: Amount,
    /// Seconds between a ready result and the reviewer's slot, exact.
    pub slack: Ratio,
    /// Latest moment the work could begin and still make the slot.
    pub latest_start: Instant,
    /// Whether the slack absorbs `late_input`.
    pub absorbs_late_input: bool,
    /// Whether the price covers the cost.
    pub covers_cost: bool,
}

impl Contract {
    /// The reference contract used throughout the documentation: an 18.00 job,
    /// a 3.00 review, GPUs at 1.60 per hour billed by the half hour, six
    /// GPU-hours of work of which half an hour is serial, starting at 09:00
    /// for a reviewer's slot at 11:00.
    pub fn reference() -> Contract {
        Contract {
            price: Amount::from_cents(1800),
            review_fee: Amount::from_cents(300),
            rate_per_gpu_hour: Amount::from_cents(160),
            active_gpu_hours: 6,
            watts_per_gpu: 450,
            tariff_per_kwh: Amount::from_cents(20),
            prep: Duration::from_secs(1800),
            shared: Duration::from_secs(19_800),
            period: Duration::from_secs(1800),
            start: Instant::hms(9, 0, 0),
            review_after: Duration::from_secs(7200),
            late_input: Duration::from_secs(1200),
        }
    }

    /// Electricity for the active GPU-hours. Independent of group size.
    pub fn energy(&self) -> Result<Amount> {
        energy_charge(
            Ratio::from_int(self.active_gpu_hours as i128),
            self.watts_per_gpu,
            self.tariff_per_kwh,
        )
    }

    /// Rent per GPU per billing period.
    pub fn rate_per_period(&self) -> Result<Amount> {
        self.rate_per_gpu_hour.mul_ratio(
            Ratio::new(self.period.secs() as i128, 3600)?,
            Rounding::HalfEven,
        )
    }

    /// The most that can be spent on rent before the job loses money.
    pub fn rent_limit(&self) -> Result<Amount> {
        Ok(self.price - self.review_fee - self.energy()?)
    }

    /// Cost of the inputs if only the active GPU-hours were billed. This is
    /// the floor that started-period billing adds to.
    pub fn input_cost(&self) -> Result<Amount> {
        let compute = self
            .rate_per_gpu_hour
            .times(self.active_gpu_hours as i128)?;
        Ok(self.review_fee + self.energy()? + compute)
    }

    /// Exact figures for a group of `gpus`.
    pub fn row(&self, gpus: u32) -> Result<Row> {
        if gpus == 0 {
            return Err(OrbError::Invalid("a group needs at least one GPU".into()));
        }
        let ready_after = Ratio::from_int(self.prep.secs() as i128)
            .checked_add(Ratio::new(self.shared.secs() as i128, gpus as i128)?)?;
        // Billing sees whole seconds; a fraction of a second starts the next one.
        let held = Duration::from_secs(ready_after.round(Rounding::Ceil) as u64);
        let bill = rent_charge(gpus, held, self.period, self.rate_per_period()?)?;
        let energy = self.energy()?;
        let total_cost = self.review_fee + energy + bill.charge;
        let net = self.price - total_cost;

        let paid_secs = bill.machine_periods * self.period.secs();
        let used_secs = self.active_gpu_hours as u64 * 3600;
        let unused_gpu_time = Duration::from_secs(paid_secs.saturating_sub(used_secs));

        let slack = Ratio::from_int(self.review_after.secs() as i128).checked_sub(ready_after)?;
        let ready_at = self.start.plus(Duration::from_secs(
            ready_after.round(Rounding::HalfEven) as u64
        ));
        let slack_secs = slack.round(Rounding::HalfEven).max(0) as u64;
        Ok(Row {
            gpus,
            periods: bill.periods,
            gpu_periods: bill.machine_periods,
            unused_gpu_time,
            ready_after,
            ready_at,
            rent: bill.charge,
            energy,
            total_cost,
            net,
            slack,
            latest_start: self.start.plus(Duration::from_secs(slack_secs)),
            absorbs_late_input: slack >= Ratio::from_int(self.late_input.secs() as i128),
            covers_cost: !net.is_negative(),
        })
    }

    /// Rows for several group sizes.
    pub fn table(&self, groups: &[u32]) -> Result<Vec<Row>> {
        groups.iter().map(|n| self.row(*n)).collect()
    }

    /// The group size with the highest net result among those that both
    /// cover their cost and absorb the late input. Ties go to the smaller group.
    pub fn best(&self, groups: &[u32]) -> Result<Option<Row>> {
        let mut best: Option<Row> = None;
        for row in self.table(groups)? {
            if !(row.covers_cost && row.absorbs_late_input) {
                continue;
            }
            if best.map_or(true, |b| row.net > b.net) {
                best = Some(row);
            }
        }
        Ok(best)
    }
}

/// The group sizes shown in the documentation.
pub const REFERENCE_GROUPS: [u32; 5] = [4, 5, 6, 7, 8];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_parts_of_the_contract() {
        let c = Contract::reference();
        assert_eq!(c.energy().unwrap(), Amount::from_cents(54));
        assert_eq!(c.rate_per_period().unwrap(), Amount::from_cents(80));
        assert_eq!(c.rent_limit().unwrap(), Amount::from_cents(1446));
        // 3.00 + 0.54 + 9.60 = 13.14, leaving 4.86 of an 18.00 price.
        assert_eq!(c.input_cost().unwrap(), Amount::from_cents(1314));
        assert_eq!(c.price - c.input_cost().unwrap(), Amount::from_cents(486));
    }

    #[test]
    fn four_gpus() {
        let r = Contract::reference().row(4).unwrap();
        assert_eq!(r.periods, 4);
        assert_eq!(r.gpu_periods, 16);
        assert_eq!(r.unused_gpu_time, Duration::from_hours(2));
        assert_eq!(r.ready_at.to_string(), "10:52:30");
        assert_eq!(r.rent, Amount::from_cents(1280));
        assert_eq!(r.net, Amount::from_cents(166));
        assert_eq!(r.latest_start.to_string(), "09:07:30");
        assert!(r.covers_cost && !r.absorbs_late_input);
    }

    #[test]
    fn the_sixth_gpu_pays_for_itself_and_the_fifth_does_not() {
        let c = Contract::reference();
        let five = c.row(5).unwrap();
        let six = c.row(6).unwrap();
        // Five GPUs still start a fourth period; six finish inside the third.
        assert_eq!((five.periods, six.periods), (4, 3));
        assert_eq!(five.net, Amount::from_cents(-154));
        assert_eq!(six.net, Amount::from_cents(6));
        assert!(six.absorbs_late_input);
    }

    #[test]
    fn non_integer_ready_times_round_to_the_second() {
        let r = Contract::reference().row(7).unwrap();
        assert_eq!(r.ready_after, Ratio::new(32_400, 7).unwrap());
        assert_eq!(r.ready_at.to_string(), "10:17:09");
        assert_eq!(r.latest_start.to_string(), "09:42:51");
        assert_eq!(r.net, Amount::from_cents(-234));
    }

    #[test]
    fn best_group_meets_both_conditions() {
        let c = Contract::reference();
        let best = c.best(&REFERENCE_GROUPS).unwrap().unwrap();
        assert_eq!(best.gpus, 6);
        assert!(c.row(0).is_err());
    }

    #[test]
    fn rent_is_not_monotone_in_group_size() {
        let c = Contract::reference();
        let rents: Vec<Amount> = (1..=12).map(|n| c.row(n).unwrap().rent).collect();
        let rises = rents.windows(2).filter(|w| w[1] > w[0]).count();
        let falls = rents.windows(2).filter(|w| w[1] < w[0]).count();
        assert!(rises > 0 && falls > 0, "{rents:?}");
    }
}
