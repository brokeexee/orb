//! Bilateral index numbers between a base and a current observation.
//!
//! * Laspeyres prices the *base* bundle at both dates.
//! * Paasche prices the *current* bundle at both dates.
//! * Fisher is the geometric mean of the two.
//!
//! [`contributions`] decomposes a Laspeyres move by resource. It exists
//! because an index can stand still while its parts move in opposite
//! directions; the decomposition makes that visible.

use crate::basket::{Basket, Prices};
use orb_core::{OrbError, Ratio, Resource, Result};

/// Cost of the base bundle now, over its cost at base prices.
pub fn laspeyres(base: &Basket, p0: &Prices, p1: &Prices) -> Result<Ratio> {
    let before = base.cost_exact(p0)?;
    if before.is_zero() {
        return Err(OrbError::DivisionByZero);
    }
    base.cost_exact(p1)?.checked_div(before)
}

/// Cost of the current bundle now, over its cost at base prices.
pub fn paasche(current: &Basket, p0: &Prices, p1: &Prices) -> Result<Ratio> {
    laspeyres(current, p0, p1)
}

/// Geometric mean of Laspeyres and Paasche. Report use only.
pub fn fisher(base: &Basket, current: &Basket, p0: &Prices, p1: &Prices) -> Result<f64> {
    let l = laspeyres(base, p0, p1)?.to_f64();
    let p = paasche(current, p0, p1)?.to_f64();
    Ok((l * p).sqrt())
}

/// One resource's part in an index move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contribution {
    pub resource: Resource,
    /// The resource's own price relative, `p1 / p0`.
    pub relative: Ratio,
    /// Its expenditure share at base prices.
    pub base_share: Ratio,
    /// `base_share * (relative - 1)`: index points added or removed.
    pub points: Ratio,
}

/// Splits `laspeyres - 1` into one term per resource. The `points` sum to the
/// index change exactly.
pub fn contributions(base: &Basket, p0: &Prices, p1: &Prices) -> Result<Vec<Contribution>> {
    let shares = base.shares(p0)?;
    let mut out = Vec::with_capacity(shares.len());
    for (resource, base_share) in shares {
        let relative = p1.get(resource)?.ratio_to(p0.get(resource)?)?;
        let points = base_share.checked_mul(relative.checked_sub(Ratio::ONE)?)?;
        out.push(Contribution {
            resource,
            relative,
            base_share,
            points,
        });
    }
    Ok(out)
}

/// Largest absolute move among the price relatives, as a fraction.
/// A flat index with a large spread is the case worth flagging.
pub fn spread(parts: &[Contribution]) -> Result<Ratio> {
    let mut worst = Ratio::ZERO;
    for c in parts {
        let d = c.relative.checked_sub(Ratio::ONE)?;
        let abs = if d.is_negative() {
            Ratio::ZERO.checked_sub(d)?
        } else {
            d
        };
        if abs > worst {
            worst = abs;
        }
    }
    Ok(worst)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basket::fixtures::base;
    use orb_core::Amount;

    #[test]
    fn unchanged_prices_give_one() {
        let (basket, prices) = base();
        assert_eq!(laspeyres(&basket, &prices, &prices).unwrap(), Ratio::ONE);
    }

    #[test]
    fn contributions_add_up_to_the_move() {
        let (basket, p0) = base();
        let p1 = p0
            .shocked(Resource::Energy, Ratio::from_percent(150))
            .unwrap()
            .shocked(Resource::Compute, Ratio::from_percent(90))
            .unwrap();
        let l = laspeyres(&basket, &p0, &p1).unwrap();
        let parts = contributions(&basket, &p0, &p1).unwrap();
        let mut sum = Ratio::ZERO;
        for c in &parts {
            sum = sum.checked_add(c.points).unwrap();
        }
        assert_eq!(sum, l.checked_sub(Ratio::ONE).unwrap());
    }

    #[test]
    fn a_flat_index_can_hide_a_shock() {
        // Energy triples, adding 0.80 to the bundle; work falls by 0.40 a task,
        // removing 0.80. The index does not move at all.
        let (basket, p0) = base();
        let mut p1 = p0.clone();
        p1.set(Resource::Energy, Amount::from_cents(60)).unwrap(); // +0.80
        p1.set(Resource::Work, Amount::from_cents(260)).unwrap(); // -0.80
        assert_eq!(laspeyres(&basket, &p0, &p1).unwrap(), Ratio::ONE);
        let parts = contributions(&basket, &p0, &p1).unwrap();
        assert_eq!(spread(&parts).unwrap(), Ratio::from_int(2));
    }

    #[test]
    fn paasche_uses_the_current_bundle() {
        let (b0, p0) = base();
        let b1 = Basket::from_units(3, 5, 2).unwrap();
        let p1 = p0
            .shocked(Resource::Energy, Ratio::from_percent(200))
            .unwrap();
        let l = laspeyres(&b0, &p0, &p1).unwrap();
        let p = paasche(&b1, &p0, &p1).unwrap();
        assert!(p > l, "the new bundle holds more of the dearer resource");
        let f = fisher(&b0, &b1, &p0, &p1).unwrap();
        assert!(l.to_f64() < f && f < p.to_f64());
    }
}
