//! When does cheating stop paying?
//!
//! A provider who under-delivers gains `g` if not caught and loses a penalty
//! `f` (a slashed deposit) if caught, with detection probability `p`. The
//! expected gain is
//!
//! ```text
//! (1 - p) * g - p * f
//! ```
//!
//! and cheating is unprofitable when `f >= g * (1 - p) / p`. The required
//! penalty grows without bound as `p` falls, which is the quantitative
//! reason a system that checks rarely needs large deposits.

use orb_core::{Amount, OrbError, Ratio, Result, Rounding};

fn check(detection: Ratio) -> Result<()> {
    if detection.is_negative() || detection > Ratio::ONE {
        return Err(OrbError::Invalid("probability must lie in [0, 1]".into()));
    }
    Ok(())
}

/// Expected gain from cheating, rounded half-even to a micro-unit.
pub fn expected_gain(gain: Amount, penalty: Amount, detection: Ratio) -> Result<Amount> {
    check(detection)?;
    let kept = gain.mul_ratio(detection.complement()?, Rounding::HalfEven)?;
    let lost = penalty.mul_ratio(detection, Rounding::HalfEven)?;
    kept.checked_sub(lost)
}

/// The smallest penalty that makes the expected gain non-positive, rounded
/// up. An error when detection is impossible: no finite penalty deters.
pub fn min_penalty(gain: Amount, detection: Ratio) -> Result<Amount> {
    check(detection)?;
    if gain.is_negative() {
        return Err(OrbError::Invalid("gain must not be negative".into()));
    }
    if detection.is_zero() {
        return Err(OrbError::DivisionByZero);
    }
    let odds = detection.complement()?.checked_div(detection)?;
    gain.mul_ratio(odds, Rounding::Ceil)
}

/// The smallest detection probability at which a given penalty deters:
/// `p >= g / (g + f)`.
pub fn min_detection(gain: Amount, penalty: Amount) -> Result<Ratio> {
    if gain.is_negative() || penalty.is_negative() {
        return Err(OrbError::Invalid("amounts must not be negative".into()));
    }
    let total = gain.checked_add(penalty)?;
    if total.is_zero() {
        return Ok(Ratio::ZERO);
    }
    gain.ratio_to(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampling::detection_probability;

    #[test]
    fn penalty_at_the_break_even_point() {
        let gain = Amount::from_units(10);
        let p = Ratio::from_percent(20);
        // Odds against detection are 4 to 1, so the penalty must be 40.
        let f = min_penalty(gain, p).unwrap();
        assert_eq!(f, Amount::from_units(40));
        assert_eq!(expected_gain(gain, f, p).unwrap(), Amount::ZERO);
        assert!(expected_gain(gain, Amount::from_units(39), p)
            .unwrap()
            .is_positive());
    }

    #[test]
    fn rare_checks_need_large_deposits() {
        let gain = Amount::from_units(10);
        let rare = min_penalty(gain, Ratio::from_percent(1)).unwrap();
        let frequent = min_penalty(gain, Ratio::from_percent(50)).unwrap();
        assert_eq!(rare, Amount::from_units(990));
        assert_eq!(frequent, Amount::from_units(10));
        assert!(min_penalty(gain, Ratio::ZERO).is_err());
        assert_eq!(min_penalty(gain, Ratio::ONE).unwrap(), Amount::ZERO);
    }

    #[test]
    fn detection_needed_for_a_given_deposit() {
        let p = min_detection(Amount::from_units(10), Amount::from_units(40)).unwrap();
        assert_eq!(p, Ratio::from_percent(20));
    }

    #[test]
    fn sampling_feeds_deterrence() {
        // Inspect 5 of 20 items; a provider who shorts 3 of them is caught
        // with probability 137/228.
        let p = detection_probability(20, 3, 5).unwrap();
        let gain = Amount::from_cents(480); // three GPU-hours at 1.60
        let f = min_penalty(gain, p).unwrap();
        assert!(!expected_gain(gain, f, p).unwrap().is_positive());
        // 4.80 * 91 / 137, rounded up to a micro-unit.
        assert_eq!(f, Amount::from_micro(3_188_322));
    }
}
