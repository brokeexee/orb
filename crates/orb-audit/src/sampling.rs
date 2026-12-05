//! Acceptance sampling without replacement (hypergeometric).

use orb_core::{OrbError, Ratio, Result};

/// The binomial coefficient `C(n, k)`, checked against overflow.
pub fn binomial(n: u64, k: u64) -> Result<i128> {
    if k > n {
        return Ok(0);
    }
    let k = k.min(n - k);
    let mut acc: i128 = 1;
    for i in 0..k {
        // acc * (n - i) / (i + 1) is always an integer at this point.
        acc = acc.checked_mul((n - i) as i128).ok_or(OrbError::Overflow)? / (i as i128 + 1);
    }
    Ok(acc)
}

fn check(population: u64, defects: u64, sample: u64) -> Result<()> {
    if defects > population {
        return Err(OrbError::Invalid("more defects than items".into()));
    }
    if sample > population {
        return Err(OrbError::Invalid(
            "sample larger than the population".into(),
        ));
    }
    Ok(())
}

/// Probability that a sample of `sample` items, drawn without replacement
/// from `population` items of which `defects` are bad, contains none of the
/// bad ones:
///
/// ```text
/// C(N - d, k) / C(N, k)  =  prod_{i=0}^{k-1} (N - d - i) / (N - i)
/// ```
///
/// The result is exact. Its reduced numerator and denominator must fit in
/// `i128`, which holds for populations of a few hundred; beyond that the
/// function returns [`OrbError::Overflow`] instead of a rounded answer, and
/// [`miss_probability_approx`] is available for reports.
pub fn miss_probability(population: u64, defects: u64, sample: u64) -> Result<Ratio> {
    check(population, defects, sample)?;
    let good = population - defects;
    if sample > good {
        return Ok(Ratio::ZERO);
    }
    let mut p = Ratio::ONE;
    for i in 0..sample {
        p = p.checked_mul(Ratio::new((good - i) as i128, (population - i) as i128)?)?;
    }
    Ok(p)
}

/// Floating-point version of [`miss_probability`] for populations too large
/// for the exact one. Report use only.
pub fn miss_probability_approx(population: u64, defects: u64, sample: u64) -> Result<f64> {
    check(population, defects, sample)?;
    let good = population - defects;
    if sample > good {
        return Ok(0.0);
    }
    Ok((0..sample)
        .map(|i| (good - i) as f64 / (population - i) as f64)
        .product())
}

/// Probability that the sample contains at least one bad item.
pub fn detection_probability(population: u64, defects: u64, sample: u64) -> Result<Ratio> {
    miss_probability(population, defects, sample)?.complement()
}

/// Probability that the sample contains exactly `found` bad items.
pub fn exactly(population: u64, defects: u64, sample: u64, found: u64) -> Result<Ratio> {
    check(population, defects, sample)?;
    if found > defects || found > sample || sample - found > population - defects {
        return Ok(Ratio::ZERO);
    }
    let ways = binomial(defects, found)?
        .checked_mul(binomial(population - defects, sample - found)?)
        .ok_or(OrbError::Overflow)?;
    Ratio::new(ways, binomial(population, sample)?)
}

/// Expected number of bad items in the sample: `k * d / N`.
pub fn expected_found(population: u64, defects: u64, sample: u64) -> Result<Ratio> {
    check(population, defects, sample)?;
    Ratio::new(sample as i128 * defects as i128, population as i128)
}

/// The smallest sample that detects at least one of `defects` bad items with
/// probability at least `target`. `None` if there is nothing to detect.
pub fn min_sample(population: u64, defects: u64, target: Ratio) -> Result<Option<u64>> {
    check(population, defects, 0)?;
    if target.is_negative() || target > Ratio::ONE {
        return Err(OrbError::Invalid("target must lie in [0, 1]".into()));
    }
    if defects == 0 {
        return Ok(if target.is_zero() { Some(0) } else { None });
    }
    let allowed_miss = target.complement()?;
    let good = population - defects;
    let mut miss = Ratio::ONE;
    for k in 0..=population {
        if miss <= allowed_miss {
            return Ok(Some(k));
        }
        if k >= good {
            // The next draw must hit a bad item.
            return Ok(Some(k + 1));
        }
        miss = miss.checked_mul(Ratio::new((good - k) as i128, (population - k) as i128)?)?;
    }
    Ok(Some(population))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binomial_values() {
        assert_eq!(binomial(5, 2).unwrap(), 10);
        assert_eq!(binomial(52, 5).unwrap(), 2_598_960);
        assert_eq!(binomial(10, 0).unwrap(), 1);
        assert_eq!(binomial(3, 4).unwrap(), 0);
        assert_eq!(
            binomial(100, 50).unwrap(),
            100_891_344_545_564_193_334_812_497_256
        );
    }

    #[test]
    fn product_form_matches_the_coefficients() {
        for (n, d, k) in [(20u64, 3u64, 5u64), (50, 10, 7), (12, 12, 1), (30, 0, 30)] {
            let by_product = miss_probability(n, d, k).unwrap();
            let by_coefficients =
                Ratio::new(binomial(n - d, k).unwrap(), binomial(n, k).unwrap()).unwrap();
            assert_eq!(by_product, by_coefficients, "N={n} d={d} k={k}");
        }
    }

    #[test]
    fn a_worked_case() {
        // 20 items, 3 bad, inspect 5: miss = C(17,5)/C(20,5) = 6188/15504 = 91/228.
        assert_eq!(
            miss_probability(20, 3, 5).unwrap(),
            Ratio::new(91, 228).unwrap()
        );
        assert_eq!(
            detection_probability(20, 3, 5).unwrap(),
            Ratio::new(137, 228).unwrap()
        );
        assert_eq!(expected_found(20, 3, 5).unwrap(), Ratio::new(3, 4).unwrap());
    }

    #[test]
    fn the_distribution_sums_to_one() {
        let (n, d, k) = (30u64, 7u64, 10u64);
        let mut sum = Ratio::ZERO;
        for found in 0..=k {
            sum = sum.checked_add(exactly(n, d, k, found).unwrap()).unwrap();
        }
        assert_eq!(sum, Ratio::ONE);
        assert_eq!(
            exactly(n, d, k, 0).unwrap(),
            miss_probability(n, d, k).unwrap()
        );
    }

    #[test]
    fn smallest_sufficient_sample() {
        let target = Ratio::from_percent(95);
        let k = min_sample(100, 5, target).unwrap().unwrap();
        assert!(detection_probability(100, 5, k).unwrap() >= target);
        assert!(detection_probability(100, 5, k - 1).unwrap() < target);
        assert_eq!(k, 45);
        // Certainty needs every good item plus one.
        assert_eq!(min_sample(100, 5, Ratio::ONE).unwrap(), Some(96));
        assert_eq!(min_sample(100, 0, target).unwrap(), None);
    }

    #[test]
    fn large_populations_overflow_loudly() {
        // The exact fraction does not fit; the function says so.
        assert_eq!(
            detection_probability(10_000, 100, 60),
            Err(OrbError::Overflow)
        );
        let miss = miss_probability_approx(10_000, 100, 60).unwrap();
        assert!((0.54..0.55).contains(&miss), "{miss}");
        // Where both exist they agree.
        let exact = miss_probability(100, 5, 45).unwrap().to_f64();
        let approx = miss_probability_approx(100, 5, 45).unwrap();
        assert!((exact - approx).abs() < 1e-12);
    }

    #[test]
    fn impossible_inputs() {
        assert!(miss_probability(10, 11, 1).is_err());
        assert!(miss_probability(10, 1, 11).is_err());
    }
}
