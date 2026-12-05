//! Order statistics on amounts.

use orb_core::{div_round, Amount, OrbError, Ratio, Result, Rounding};

fn midpoint(a: Amount, b: Amount) -> Amount {
    Amount::from_micro(div_round(a.micro() + b.micro(), 2, Rounding::HalfEven))
}

/// The median. With an even count, the midpoint of the two middle values
/// (half-even to a micro-unit).
pub fn median(values: &[Amount]) -> Result<Amount> {
    if values.is_empty() {
        return Err(OrbError::Invalid("median of nothing".into()));
    }
    let mut v = values.to_vec();
    v.sort();
    let n = v.len();
    Ok(if n % 2 == 1 {
        v[n / 2]
    } else {
        midpoint(v[n / 2 - 1], v[n / 2])
    })
}

/// The weighted median: the value at which the cumulative weight first
/// reaches half of the total. If the cumulative weight lands exactly on
/// half, the result is the midpoint of that value and the next one, which
/// makes the unweighted median a special case.
pub fn weighted_median(values: &[(Amount, u64)]) -> Result<Amount> {
    let mut v: Vec<(Amount, u64)> = values.iter().copied().filter(|(_, w)| *w > 0).collect();
    if v.is_empty() {
        return Err(OrbError::Invalid("no positive weight".into()));
    }
    v.sort();
    let total: u128 = v.iter().map(|(_, w)| *w as u128).sum();
    let mut running: u128 = 0;
    for (i, (value, weight)) in v.iter().enumerate() {
        running += *weight as u128;
        if running * 2 > total {
            return Ok(*value);
        }
        if running * 2 == total {
            return Ok(midpoint(*value, v[i + 1].0));
        }
    }
    unreachable!("cumulative weight reaches the total")
}

/// The mean after discarding the lowest and highest `trim` share of the
/// values (by count, rounded down on each side). Half-even to a micro-unit.
pub fn trimmed_mean(values: &[Amount], trim: Ratio) -> Result<Amount> {
    if values.is_empty() {
        return Err(OrbError::Invalid("mean of nothing".into()));
    }
    if trim.is_negative() || trim >= Ratio::new(1, 2)? {
        return Err(OrbError::Invalid("trim must lie in [0, 1/2)".into()));
    }
    let mut v = values.to_vec();
    v.sort();
    let n = v.len() as i128;
    let cut = Ratio::from_int(n).checked_mul(trim)?.round(Rounding::Floor) as usize;
    let kept = &v[cut..v.len() - cut];
    let mut sum = Amount::ZERO;
    for a in kept {
        sum = sum.checked_add(*a)?;
    }
    Ok(Amount::from_micro(div_round(
        sum.micro(),
        kept.len() as i128,
        Rounding::HalfEven,
    )))
}

/// Median absolute deviation from the median: a spread measure that a few
/// extreme values cannot inflate.
pub fn mad(values: &[Amount]) -> Result<Amount> {
    let m = median(values)?;
    let deviations: Vec<Amount> = values.iter().map(|v| (*v - m).abs()).collect();
    median(&deviations)
}

/// `(value - centre) / centre` as an exact fraction, without the sign.
pub fn relative_distance(value: Amount, centre: Amount) -> Result<Ratio> {
    (value - centre).abs().ratio_to(centre)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(cents: i64) -> Amount {
        Amount::from_cents(cents)
    }

    #[test]
    fn median_of_odd_and_even_counts() {
        assert_eq!(median(&[c(160), c(150), c(170)]).unwrap(), c(160));
        assert_eq!(median(&[c(150), c(160), c(170), c(200)]).unwrap(), c(165));
        assert!(median(&[]).is_err());
    }

    #[test]
    fn weighted_median_reduces_to_the_median() {
        let values = [c(150), c(160), c(170), c(200)];
        let weighted: Vec<(Amount, u64)> = values.iter().map(|v| (*v, 1)).collect();
        assert_eq!(
            weighted_median(&weighted).unwrap(),
            median(&values).unwrap()
        );
    }

    #[test]
    fn weight_pulls_the_median() {
        let v = [(c(150), 1), (c(160), 1), (c(200), 5)];
        assert_eq!(weighted_median(&v).unwrap(), c(200));
        let v = [(c(150), 3), (c(160), 1), (c(200), 2)];
        // Cumulative weight 3 of 6 lands exactly on half: midpoint of 150 and 160.
        assert_eq!(weighted_median(&v).unwrap(), c(155));
        assert!(weighted_median(&[(c(1), 0)]).is_err());
    }

    #[test]
    fn trimming_removes_the_tails() {
        let v = [c(100), c(158), c(160), c(162), c(900)];
        assert_eq!(trimmed_mean(&v, Ratio::ZERO).unwrap(), c(296));
        assert_eq!(trimmed_mean(&v, Ratio::from_percent(20)).unwrap(), c(160));
        assert!(trimmed_mean(&v, Ratio::from_percent(50)).is_err());
    }

    #[test]
    fn mad_ignores_one_wild_value() {
        let tight = [c(158), c(159), c(160), c(161), c(162)];
        let wild = [c(158), c(159), c(160), c(161), c(9_000)];
        assert_eq!(mad(&tight).unwrap(), c(1));
        assert_eq!(mad(&wild).unwrap(), c(1));
    }

    #[test]
    fn relative_distance_is_unsigned() {
        assert_eq!(
            relative_distance(c(110), c(100)).unwrap(),
            Ratio::from_percent(10)
        );
        assert_eq!(
            relative_distance(c(90), c(100)).unwrap(),
            Ratio::from_percent(10)
        );
    }
}
