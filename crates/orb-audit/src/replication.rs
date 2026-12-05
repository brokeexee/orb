//! Replicated checks and majority voting.

use crate::sampling::binomial;
use orb_core::{Amount, OrbError, Ratio, Result};

fn pow(base: Ratio, exp: u32) -> Result<Ratio> {
    let mut acc = Ratio::ONE;
    for _ in 0..exp {
        acc = acc.checked_mul(base)?;
    }
    Ok(acc)
}

fn check_probability(q: Ratio) -> Result<()> {
    if q.is_negative() || q > Ratio::ONE {
        return Err(OrbError::Invalid("probability must lie in [0, 1]".into()));
    }
    Ok(())
}

/// Probability that exactly `j` of `r` independent checkers are right when
/// each is right with probability `q`.
pub fn exactly_correct(r: u32, j: u32, q: Ratio) -> Result<Ratio> {
    check_probability(q)?;
    if j > r {
        return Ok(Ratio::ZERO);
    }
    let ways = Ratio::from_int(binomial(r as u64, j as u64)?);
    ways.checked_mul(pow(q, j)?)?
        .checked_mul(pow(q.complement()?, r - j)?)
}

/// Probability that a strict majority of `r` checkers is right. `r` must be
/// odd so that a majority always exists.
pub fn majority_correct(r: u32, q: Ratio) -> Result<Ratio> {
    if r == 0 || r % 2 == 0 {
        return Err(OrbError::Invalid("need an odd number of checkers".into()));
    }
    let mut p = Ratio::ZERO;
    for j in (r / 2 + 1)..=r {
        p = p.checked_add(exactly_correct(r, j, q)?)?;
    }
    Ok(p)
}

/// The smallest odd number of checkers, up to `limit`, whose majority is
/// right with probability at least `target`. `None` if `limit` is not enough,
/// which is always the case when `q <= 1/2`: adding checkers who are no
/// better than a coin does not help.
pub fn min_replicas(q: Ratio, target: Ratio, limit: u32) -> Result<Option<u32>> {
    check_probability(q)?;
    check_probability(target)?;
    let mut r = 1;
    while r <= limit {
        if majority_correct(r, q)? >= target {
            return Ok(Some(r));
        }
        r += 2;
    }
    Ok(None)
}

/// Cost of `r` checks at `fee` each.
pub fn cost(r: u32, fee: Amount) -> Result<Amount> {
    fee.times(r as i128)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_checker_is_just_q() {
        let q = Ratio::from_percent(90);
        assert_eq!(majority_correct(1, q).unwrap(), q);
    }

    #[test]
    fn three_checkers_at_ninety_percent() {
        // 3 q^2 (1 - q) + q^3 = 0.243 + 0.729 = 0.972
        let q = Ratio::from_percent(90);
        assert_eq!(
            majority_correct(3, q).unwrap(),
            Ratio::new(972, 1000).unwrap()
        );
    }

    #[test]
    fn the_distribution_sums_to_one() {
        let q = Ratio::new(7, 10).unwrap();
        let mut sum = Ratio::ZERO;
        for j in 0..=5 {
            sum = sum.checked_add(exactly_correct(5, j, q).unwrap()).unwrap();
        }
        assert_eq!(sum, Ratio::ONE);
    }

    #[test]
    fn replication_helps_only_above_one_half() {
        let good = Ratio::from_percent(80);
        assert!(majority_correct(5, good).unwrap() > majority_correct(3, good).unwrap());
        let coin = Ratio::new(1, 2).unwrap();
        assert_eq!(majority_correct(9, coin).unwrap(), coin);
        let bad = Ratio::from_percent(40);
        assert!(majority_correct(5, bad).unwrap() < bad);
    }

    #[test]
    fn smallest_panel_for_a_target() {
        let q = Ratio::from_percent(80);
        let target = Ratio::from_percent(95);
        // 3 checkers give 0.896, 5 give 0.94208, 7 give 0.966656.
        assert_eq!(min_replicas(q, target, 15).unwrap(), Some(7));
        assert_eq!(min_replicas(q, target, 5).unwrap(), None);
        assert_eq!(
            min_replicas(Ratio::new(1, 2).unwrap(), target, 31).unwrap(),
            None
        );
        assert_eq!(
            cost(7, Amount::from_cents(300)).unwrap(),
            Amount::from_units(21)
        );
    }

    #[test]
    fn even_panels_are_refused() {
        assert!(majority_correct(4, Ratio::from_percent(90)).is_err());
        assert!(majority_correct(3, Ratio::from_percent(101)).is_err());
    }
}
