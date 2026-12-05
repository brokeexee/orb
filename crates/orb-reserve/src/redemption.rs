//! Redemption windows.
//!
//! Requests received in the same window are treated alike. If the ladder can
//! pay everyone, everyone is paid in full less the fee. If it cannot, each
//! request is paid the same fraction and the rest is carried to the next
//! window. No request is served ahead of another because it arrived a moment
//! earlier, which removes the reason to run.

use crate::ladder::{Draw, Ladder};
use orb_core::{AccountId, Amount, OrbError, Ratio, Result, Rounding};

/// A holder's request to redeem units for reserve assets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    pub holder: AccountId,
    pub amount: Amount,
}

/// What one holder received.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub holder: AccountId,
    pub requested: Amount,
    /// Units actually redeemed (retired from supply).
    pub redeemed: Amount,
    /// Fee kept by the reserve, taken out of `redeemed`.
    pub fee: Amount,
    /// Reserve assets paid out: `redeemed - fee`.
    pub paid: Amount,
    /// Units left with the holder for the next window.
    pub deferred: Amount,
}

/// One settlement window of redemptions.
#[derive(Debug, Clone)]
pub struct Window {
    /// Fee as a fraction of the amount redeemed.
    pub fee: Ratio,
    requests: Vec<Request>,
}

/// The result of closing a window.
#[derive(Debug, Clone)]
pub struct Closed {
    pub outcomes: Vec<Outcome>,
    pub draw: Draw,
    /// Fraction of each request that was met.
    pub fill: Ratio,
}

impl Closed {
    pub fn total_redeemed(&self) -> Amount {
        self.outcomes.iter().map(|o| o.redeemed).sum()
    }

    pub fn total_paid(&self) -> Amount {
        self.outcomes.iter().map(|o| o.paid).sum()
    }

    pub fn total_fees(&self) -> Amount {
        self.outcomes.iter().map(|o| o.fee).sum()
    }
}

impl Window {
    pub fn new(fee: Ratio) -> Result<Window> {
        if fee.is_negative() || fee >= Ratio::ONE {
            return Err(OrbError::Invalid("fee must lie in [0, 1)".into()));
        }
        Ok(Window {
            fee,
            requests: Vec::new(),
        })
    }

    pub fn submit(&mut self, holder: AccountId, amount: Amount) -> Result<()> {
        if !amount.is_positive() {
            return Err(OrbError::Invalid("redemption must be positive".into()));
        }
        self.requests.push(Request { holder, amount });
        Ok(())
    }

    pub fn requested(&self) -> Amount {
        self.requests.iter().map(|r| r.amount).sum()
    }

    /// Closes the window against the ladder.
    ///
    /// The payout needed for a full fill is `requested * (1 - fee)`. If the
    /// ladder's liquidation value is below that, the fill fraction is the
    /// ratio of the two and every request is scaled by it (rounded down, so
    /// the reserve is never asked for more than it has).
    pub fn close(self, ladder: &mut Ladder) -> Result<Closed> {
        let keep = self.fee.complement()?;
        let requested = self.requested();
        let full_payout = requested.mul_ratio(keep, Rounding::Floor)?;
        let available = ladder.liquidation_value()?;
        let fill = if full_payout.is_zero() || available >= full_payout {
            Ratio::ONE
        } else {
            available.ratio_to(full_payout)?
        };

        let mut outcomes = Vec::with_capacity(self.requests.len());
        let mut to_pay = Amount::ZERO;
        for r in &self.requests {
            let redeemed = r.amount.mul_ratio(fill, Rounding::Floor)?;
            let paid = redeemed.mul_ratio(keep, Rounding::Floor)?;
            let fee = redeemed - paid;
            to_pay = to_pay.checked_add(paid)?;
            outcomes.push(Outcome {
                holder: r.holder,
                requested: r.amount,
                redeemed,
                fee,
                paid,
                deferred: r.amount - redeemed,
            });
        }
        let draw = ladder.draw(to_pay)?;
        if !draw.shortfall.is_zero() {
            return Err(OrbError::Corrupt(format!(
                "ladder fell {} short of a payout it was sized for",
                draw.shortfall
            )));
        }
        Ok(Closed {
            outcomes,
            draw,
            fill,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ladder::fixtures::three_rungs;

    #[test]
    fn a_covered_window_pays_everyone_in_full() {
        let mut ladder = three_rungs();
        let mut w = Window::new(Ratio::from_bps(50)).unwrap();
        w.submit(AccountId(1), Amount::from_units(40)).unwrap();
        w.submit(AccountId(2), Amount::from_units(60)).unwrap();
        let closed = w.close(&mut ladder).unwrap();
        assert_eq!(closed.fill, Ratio::ONE);
        assert_eq!(closed.total_redeemed(), Amount::from_units(100));
        assert_eq!(closed.total_fees(), Amount::from_cents(50));
        assert_eq!(closed.total_paid(), Amount::from_cents(9950));
        assert_eq!(closed.draw.deepest_tier(), Some(0));
        assert!(closed.outcomes.iter().all(|o| o.deferred.is_zero()));
    }

    #[test]
    fn a_run_is_shared_pro_rata() {
        // Liquidation value is 656; requests total 1000 with no fee.
        let mut ladder = three_rungs();
        let mut w = Window::new(Ratio::ZERO).unwrap();
        w.submit(AccountId(1), Amount::from_units(250)).unwrap();
        w.submit(AccountId(2), Amount::from_units(750)).unwrap();
        let closed = w.close(&mut ladder).unwrap();
        assert_eq!(closed.fill, Ratio::new(656, 1000).unwrap());
        assert_eq!(closed.outcomes[0].paid, Amount::from_units(164));
        assert_eq!(closed.outcomes[1].paid, Amount::from_units(492));
        assert_eq!(closed.outcomes[0].deferred, Amount::from_units(86));
        // Both holders were filled at the same rate.
        let a = closed.outcomes[0]
            .paid
            .ratio_to(closed.outcomes[0].requested)
            .unwrap();
        let b = closed.outcomes[1]
            .paid
            .ratio_to(closed.outcomes[1].requested)
            .unwrap();
        assert_eq!(a, b);
        assert_eq!(ladder.face(), Amount::ZERO);
    }

    #[test]
    fn conservation_per_holder() {
        let mut ladder = three_rungs();
        let mut w = Window::new(Ratio::from_percent(1)).unwrap();
        for (i, units) in [333i64, 211, 507].iter().enumerate() {
            w.submit(AccountId(i as u64), Amount::from_units(*units))
                .unwrap();
        }
        let closed = w.close(&mut ladder).unwrap();
        for o in &closed.outcomes {
            assert_eq!(o.paid + o.fee + o.deferred, o.requested);
        }
        assert!(closed.total_paid() <= Amount::from_units(656));
    }

    #[test]
    fn bad_inputs() {
        assert!(Window::new(Ratio::ONE).is_err());
        let mut w = Window::new(Ratio::ZERO).unwrap();
        assert!(w.submit(AccountId(1), Amount::ZERO).is_err());
    }
}
