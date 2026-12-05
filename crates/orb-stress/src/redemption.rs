//! Redemption shocks of increasing size.

use orb_core::{AccountId, Amount, OrbError, Ratio, Result, Rounding};
use orb_reserve::{Ladder, Window};

/// The result of one shock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShockResult {
    /// Share of supply presented for redemption.
    pub shock: Ratio,
    pub requested: Amount,
    /// Fraction of each request that was met.
    pub fill: Ratio,
    pub paid: Amount,
    pub fees: Amount,
    pub deferred: Amount,
    /// Deepest ladder tier that had to be sold, if any.
    pub deepest_tier: Option<u8>,
    /// Face value lost to sale discounts.
    pub discount_cost: Amount,
    /// Face value left in the ladder afterwards.
    pub face_left: Amount,
}

/// Applies one shock to a copy of the ladder.
pub fn shock(ladder: &Ladder, supply: Amount, fee: Ratio, share: Ratio) -> Result<ShockResult> {
    if share.is_negative() || share > Ratio::ONE {
        return Err(OrbError::Invalid("shock must lie in [0, 1]".into()));
    }
    if !supply.is_positive() {
        return Err(OrbError::Invalid("supply must be positive".into()));
    }
    let requested = supply.mul_ratio(share, Rounding::Floor)?;
    let mut copy = ladder.clone();
    if requested.is_zero() {
        return Ok(ShockResult {
            shock: share,
            requested,
            fill: Ratio::ONE,
            paid: Amount::ZERO,
            fees: Amount::ZERO,
            deferred: Amount::ZERO,
            deepest_tier: None,
            discount_cost: Amount::ZERO,
            face_left: copy.face(),
        });
    }
    let mut window = Window::new(fee)?;
    window.submit(AccountId(0), requested)?;
    let closed = window.close(&mut copy)?;
    Ok(ShockResult {
        shock: share,
        requested,
        fill: closed.fill,
        paid: closed.total_paid(),
        fees: closed.total_fees(),
        deferred: closed.outcomes.iter().map(|o| o.deferred).sum(),
        deepest_tier: closed.draw.deepest_tier(),
        discount_cost: closed.draw.discount_cost(),
        face_left: copy.face(),
    })
}

/// Applies each shock in `shares` to a fresh copy of the ladder.
pub fn sweep(
    ladder: &Ladder,
    supply: Amount,
    fee: Ratio,
    shares: &[Ratio],
) -> Result<Vec<ShockResult>> {
    shares
        .iter()
        .map(|s| shock(ladder, supply, fee, *s))
        .collect()
}

/// Evenly spaced shocks from `1/steps` to 1.
pub fn grid(steps: u32) -> Result<Vec<Ratio>> {
    if steps == 0 {
        return Err(OrbError::Invalid("grid needs at least one step".into()));
    }
    (1..=steps)
        .map(|i| Ratio::new(i as i128, steps as i128))
        .collect()
}

/// The smallest shock, in basis points of supply, that is not filled in
/// full. `None` if even a redemption of all supply is met.
///
/// The fill is monotone in the shock (a larger request against the same
/// ladder is never filled at a higher rate), so a binary search is valid.
pub fn first_shortfall(ladder: &Ladder, supply: Amount, fee: Ratio) -> Result<Option<u32>> {
    let filled = |bps: u32| -> Result<bool> {
        Ok(shock(ladder, supply, fee, Ratio::from_bps(bps as i64))?.fill == Ratio::ONE)
    };
    if filled(10_000)? {
        return Ok(None);
    }
    let (mut lo, mut hi) = (0u32, 10_000u32); // filled(lo) holds, filled(hi) fails
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if filled(mid)? {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok(Some(hi))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 100 at par, 200 at a 2% discount, 400 at a 10% discount: 656 on sale.
    fn ladder() -> Ladder {
        let mut l = Ladder::new();
        l.add(
            "settlement balances",
            0,
            Amount::from_units(100),
            Ratio::ZERO,
        )
        .unwrap();
        l.add(
            "short bills",
            1,
            Amount::from_units(200),
            Ratio::from_percent(2),
        )
        .unwrap();
        l.add(
            "forward contracts",
            2,
            Amount::from_units(400),
            Ratio::from_percent(10),
        )
        .unwrap();
        l
    }

    #[test]
    fn small_shocks_cost_nothing() {
        let r = shock(
            &ladder(),
            Amount::from_units(1_000),
            Ratio::ZERO,
            Ratio::from_percent(10),
        )
        .unwrap();
        assert_eq!(r.fill, Ratio::ONE);
        assert_eq!(r.deepest_tier, Some(0));
        assert_eq!(r.discount_cost, Amount::ZERO);
        assert_eq!(r.face_left, Amount::from_units(600));
    }

    #[test]
    fn cost_rises_with_depth() {
        let results = sweep(
            &ladder(),
            Amount::from_units(1_000),
            Ratio::ZERO,
            &grid(10).unwrap(),
        )
        .unwrap();
        let tiers: Vec<Option<u8>> = results.iter().map(|r| r.deepest_tier).collect();
        assert_eq!(tiers[0], Some(0));
        assert_eq!(tiers[1], Some(1));
        assert_eq!(tiers[2], Some(2));
        for pair in results.windows(2) {
            assert!(pair[1].discount_cost >= pair[0].discount_cost);
            assert!(pair[1].fill <= pair[0].fill);
        }
        // A redemption of everything is filled at 656/1000.
        assert_eq!(results[9].fill, Ratio::new(656, 1000).unwrap());
        assert_eq!(results[9].face_left, Amount::ZERO);
    }

    #[test]
    fn the_first_shortfall_is_just_past_the_liquidation_value() {
        // 656 of 1000 can be paid, so 65.60% is met and 65.61% is not.
        let bps = first_shortfall(&ladder(), Amount::from_units(1_000), Ratio::ZERO).unwrap();
        assert_eq!(bps, Some(6_561));
        // With supply no larger than the liquidation value nothing falls short.
        assert_eq!(
            first_shortfall(&ladder(), Amount::from_units(600), Ratio::ZERO).unwrap(),
            None
        );
    }

    #[test]
    fn a_fee_stretches_the_ladder() {
        let without = first_shortfall(&ladder(), Amount::from_units(1_000), Ratio::ZERO)
            .unwrap()
            .unwrap();
        let with = first_shortfall(&ladder(), Amount::from_units(1_000), Ratio::from_percent(2))
            .unwrap()
            .unwrap();
        assert!(with > without);
    }

    #[test]
    fn the_ladder_is_not_modified() {
        let l = ladder();
        sweep(
            &l,
            Amount::from_units(1_000),
            Ratio::ZERO,
            &grid(4).unwrap(),
        )
        .unwrap();
        assert_eq!(l.face(), Amount::from_units(700));
    }

    #[test]
    fn bad_inputs() {
        assert!(shock(&ladder(), Amount::ZERO, Ratio::ZERO, Ratio::ONE).is_err());
        assert!(shock(
            &ladder(),
            Amount::from_units(1),
            Ratio::ZERO,
            Ratio::from_int(2)
        )
        .is_err());
        assert!(grid(0).is_err());
    }
}
