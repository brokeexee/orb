//! Money as a signed count of micro-units.

use crate::error::{OrbError, Result};
use crate::ratio::{div_round, Ratio, Rounding};
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};
use std::str::FromStr;

/// An amount of the Orb unit, stored as micro-units (one millionth of 1 ∅).
///
/// The operator impls (`+`, `-`) panic on overflow; code that handles
/// untrusted magnitudes uses the `checked_*` methods instead. With `i128`
/// and six decimals the representable range is about ±1.7e32 ∅.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Amount(i128);

impl Amount {
    /// Micro-units in one whole unit.
    pub const SCALE: i128 = 1_000_000;
    pub const ZERO: Amount = Amount(0);

    pub const fn from_micro(micro: i128) -> Amount {
        Amount(micro)
    }

    pub const fn from_units(units: i64) -> Amount {
        Amount(units as i128 * Self::SCALE)
    }

    /// Hundredths of a unit: `from_cents(1800)` is 18.00 ∅.
    pub const fn from_cents(cents: i64) -> Amount {
        Amount(cents as i128 * (Self::SCALE / 100))
    }

    pub const fn micro(self) -> i128 {
        self.0
    }

    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    pub const fn is_positive(self) -> bool {
        self.0 > 0
    }

    pub fn abs(self) -> Amount {
        Amount(self.0.abs())
    }

    pub fn checked_add(self, o: Amount) -> Result<Amount> {
        self.0
            .checked_add(o.0)
            .map(Amount)
            .ok_or(OrbError::Overflow)
    }

    pub fn checked_sub(self, o: Amount) -> Result<Amount> {
        self.0
            .checked_sub(o.0)
            .map(Amount)
            .ok_or(OrbError::Overflow)
    }

    /// Multiplies by a whole number of items.
    pub fn times(self, k: i128) -> Result<Amount> {
        self.0.checked_mul(k).map(Amount).ok_or(OrbError::Overflow)
    }

    /// Multiplies by a fraction and rounds once, at the end.
    pub fn mul_ratio(self, r: Ratio, mode: Rounding) -> Result<Amount> {
        let n = self.0.checked_mul(r.num()).ok_or(OrbError::Overflow)?;
        Ok(Amount(div_round(n, r.den(), mode)))
    }

    /// Divides by a fraction and rounds once, at the end.
    pub fn div_ratio(self, r: Ratio, mode: Rounding) -> Result<Amount> {
        self.mul_ratio(r.recip()?, mode)
    }

    /// `self / other` as an exact fraction.
    pub fn ratio_to(self, other: Amount) -> Result<Ratio> {
        Ratio::new(self.0, other.0)
    }

    /// Splits the amount in proportion to `weights` so that the parts sum to
    /// the whole exactly (largest-remainder method; earlier parts win ties).
    pub fn split(self, weights: &[u64]) -> Result<Vec<Amount>> {
        let total: i128 = weights.iter().map(|w| *w as i128).sum();
        if total == 0 {
            return Err(OrbError::Invalid("weights sum to zero".into()));
        }
        if self.0 < 0 {
            return Err(OrbError::Invalid("cannot split a negative amount".into()));
        }
        let mut parts = Vec::with_capacity(weights.len());
        let mut rems = Vec::with_capacity(weights.len());
        let mut given = 0i128;
        for (i, w) in weights.iter().enumerate() {
            let n = self.0.checked_mul(*w as i128).ok_or(OrbError::Overflow)?;
            let q = n / total;
            parts.push(q);
            rems.push((n % total, i));
            given += q;
        }
        rems.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut left = self.0 - given;
        for (_, i) in rems {
            if left == 0 {
                break;
            }
            parts[i] += 1;
            left -= 1;
        }
        Ok(parts.into_iter().map(Amount).collect())
    }

    /// For reports only.
    pub fn to_f64(self) -> f64 {
        self.0 as f64 / Self::SCALE as f64
    }

    /// Decimal text without the unit sign: at least two decimals, at most six.
    pub fn to_plain(self) -> String {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        let scale = Self::SCALE as u128;
        let whole = abs / scale;
        let mut frac = format!("{:06}", abs % scale);
        while frac.len() > 2 && frac.ends_with('0') {
            frac.pop();
        }
        format!("{sign}{whole}.{frac}")
    }

    /// Like [`Amount::to_plain`] with an explicit sign, for net figures.
    pub fn to_signed(self) -> String {
        if self.0 > 0 {
            format!("+{}", self.to_plain())
        } else {
            self.to_plain()
        }
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.to_plain(), crate::UNIT)
    }
}

impl FromStr for Amount {
    type Err = OrbError;

    /// Reads `18`, `18.00`, `-0.000001` or `18.00 ∅`.
    fn from_str(s: &str) -> Result<Amount> {
        let t = s.trim().trim_end_matches(crate::UNIT).trim();
        let bad = || OrbError::Parse(format!("amount {s:?}"));
        let (neg, body) = match t.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, t.strip_prefix('+').unwrap_or(t)),
        };
        let (whole, frac) = body.split_once('.').unwrap_or((body, ""));
        if whole.is_empty() || frac.len() > 6 {
            return Err(bad());
        }
        if !whole.bytes().all(|b| b.is_ascii_digit()) || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        let w: i128 = whole.parse().map_err(|_| bad())?;
        let padded = format!("{frac:0<6}");
        let fr: i128 = padded.parse().map_err(|_| bad())?;
        let micro = w
            .checked_mul(Self::SCALE)
            .and_then(|v| v.checked_add(fr))
            .ok_or(OrbError::Overflow)?;
        Ok(Amount(if neg { -micro } else { micro }))
    }
}

impl Add for Amount {
    type Output = Amount;
    fn add(self, o: Amount) -> Amount {
        self.checked_add(o).expect("amount overflow")
    }
}

impl Sub for Amount {
    type Output = Amount;
    fn sub(self, o: Amount) -> Amount {
        self.checked_sub(o).expect("amount overflow")
    }
}

impl Neg for Amount {
    type Output = Amount;
    fn neg(self) -> Amount {
        Amount(self.0.checked_neg().expect("amount overflow"))
    }
}

impl AddAssign for Amount {
    fn add_assign(&mut self, o: Amount) {
        *self = *self + o;
    }
}

impl SubAssign for Amount {
    fn sub_assign(&mut self, o: Amount) {
        *self = *self - o;
    }
}

impl Sum for Amount {
    fn sum<I: Iterator<Item = Amount>>(iter: I) -> Amount {
        iter.fold(Amount::ZERO, |a, b| a + b)
    }
}

impl<'a> Sum<&'a Amount> for Amount {
    fn sum<I: Iterator<Item = &'a Amount>>(iter: I) -> Amount {
        iter.fold(Amount::ZERO, |a, b| a + *b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_and_parses() {
        let a = Amount::from_cents(1800);
        assert_eq!(a.to_string(), "18.00 \u{2205}");
        assert_eq!("18.00 \u{2205}".parse::<Amount>().unwrap(), a);
        assert_eq!("-0.000001".parse::<Amount>().unwrap().micro(), -1);
        assert_eq!(Amount::from_micro(1_234_500).to_plain(), "1.2345");
        assert_eq!(Amount::from_cents(166).to_signed(), "+1.66");
        assert!("1.0000001".parse::<Amount>().is_err());
        assert!("abc".parse::<Amount>().is_err());
    }

    #[test]
    fn ratio_multiplication_rounds_once() {
        let a = Amount::from_units(10);
        let third = Ratio::new(1, 3).unwrap();
        assert_eq!(
            a.mul_ratio(third, Rounding::Floor).unwrap().micro(),
            3_333_333
        );
        assert_eq!(
            a.mul_ratio(third, Rounding::Ceil).unwrap().micro(),
            3_333_334
        );
    }

    #[test]
    fn split_conserves_the_total() {
        let a = Amount::from_micro(100);
        let parts = a.split(&[1, 1, 1]).unwrap();
        assert_eq!(parts.iter().sum::<Amount>(), a);
        assert_eq!(parts[0].micro(), 34);
        assert_eq!(parts[2].micro(), 33);
        assert!(a.split(&[0, 0]).is_err());
    }
}
