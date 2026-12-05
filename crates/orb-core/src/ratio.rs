//! Exact fractions and explicit rounding.

use crate::error::{OrbError, Result};
use std::cmp::Ordering;
use std::fmt;

/// How an inexact integer division is resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounding {
    /// Toward negative infinity.
    Floor,
    /// Toward positive infinity.
    Ceil,
    /// To nearest; ties go to the even quotient (banker's rounding).
    HalfEven,
}

/// Divides `n` by a positive `d` under the given rule.
///
/// # Panics
/// Panics if `d` is not positive. Callers inside this workspace always pass
/// a normalised denominator.
pub fn div_round(n: i128, d: i128, mode: Rounding) -> i128 {
    assert!(d > 0, "div_round needs a positive divisor");
    let q = n.div_euclid(d);
    let r = n.rem_euclid(d);
    match mode {
        Rounding::Floor => q,
        Rounding::Ceil => {
            if r == 0 {
                q
            } else {
                q + 1
            }
        }
        Rounding::HalfEven => {
            let twice = r * 2;
            if twice > d || (twice == d && q & 1 == 1) {
                q + 1
            } else {
                q
            }
        }
    }
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

/// A reduced fraction with a positive denominator.
///
/// Because every value is stored in lowest terms, derived equality is exact
/// equality of the rational numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ratio {
    num: i128,
    den: i128,
}

impl Ratio {
    pub const ZERO: Ratio = Ratio { num: 0, den: 1 };
    pub const ONE: Ratio = Ratio { num: 1, den: 1 };

    /// Builds `num / den` in lowest terms.
    pub fn new(num: i128, den: i128) -> Result<Ratio> {
        if den == 0 {
            return Err(OrbError::DivisionByZero);
        }
        let g = gcd(num, den).max(1);
        let sign = if den < 0 { -1 } else { 1 };
        Ok(Ratio {
            num: sign * num / g,
            den: sign * den / g,
        })
    }

    pub fn from_int(n: i128) -> Ratio {
        Ratio { num: n, den: 1 }
    }

    /// `p` percent, for example `from_percent(15)` is 3/20.
    pub fn from_percent(p: i64) -> Ratio {
        Ratio::new(p as i128, 100).expect("100 is not zero")
    }

    /// `b` basis points, one hundredth of a percent each.
    pub fn from_bps(b: i64) -> Ratio {
        Ratio::new(b as i128, 10_000).expect("10000 is not zero")
    }

    pub fn num(self) -> i128 {
        self.num
    }

    pub fn den(self) -> i128 {
        self.den
    }

    pub fn is_zero(self) -> bool {
        self.num == 0
    }

    pub fn is_negative(self) -> bool {
        self.num < 0
    }

    pub fn checked_add(self, o: Ratio) -> Result<Ratio> {
        let g = gcd(self.den, o.den);
        let l = self.den / g;
        let r = o.den / g;
        let num = self
            .num
            .checked_mul(r)
            .and_then(|a| o.num.checked_mul(l).and_then(|b| a.checked_add(b)))
            .ok_or(OrbError::Overflow)?;
        let den = l.checked_mul(o.den).ok_or(OrbError::Overflow)?;
        Ratio::new(num, den)
    }

    pub fn checked_sub(self, o: Ratio) -> Result<Ratio> {
        self.checked_add(Ratio {
            num: -o.num,
            den: o.den,
        })
    }

    pub fn checked_mul(self, o: Ratio) -> Result<Ratio> {
        // Cross-reduce first so that intermediate products stay small.
        let g1 = gcd(self.num, o.den).max(1);
        let g2 = gcd(o.num, self.den).max(1);
        let num = (self.num / g1)
            .checked_mul(o.num / g2)
            .ok_or(OrbError::Overflow)?;
        let den = (self.den / g2)
            .checked_mul(o.den / g1)
            .ok_or(OrbError::Overflow)?;
        Ratio::new(num, den)
    }

    pub fn checked_div(self, o: Ratio) -> Result<Ratio> {
        self.checked_mul(o.recip()?)
    }

    /// The reciprocal, `den / num`.
    pub fn recip(self) -> Result<Ratio> {
        Ratio::new(self.den, self.num)
    }

    /// `1 - self`. Used for haircuts: a 15% haircut keeps `complement()` = 85%.
    pub fn complement(self) -> Result<Ratio> {
        Ratio::ONE.checked_sub(self)
    }

    /// The integer nearest to the fraction under `mode`.
    pub fn round(self, mode: Rounding) -> i128 {
        div_round(self.num, self.den, mode)
    }

    /// For reports only. Never feed the result back into a balance.
    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    /// Fixed-point rendering with `places` decimals, half-even.
    pub fn to_decimal(self, places: u32) -> String {
        let scale = 10i128.pow(places);
        let scaled = match self.num.checked_mul(scale) {
            Some(n) => div_round(n, self.den, Rounding::HalfEven),
            None => return format!("{:.*}", places as usize, self.to_f64()),
        };
        let sign = if scaled < 0 { "-" } else { "" };
        let abs = scaled.abs();
        if places == 0 {
            format!("{sign}{abs}")
        } else {
            format!(
                "{sign}{}.{:0width$}",
                abs / scale,
                abs % scale,
                width = places as usize
            )
        }
    }
}

impl PartialOrd for Ratio {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ratio {
    fn cmp(&self, other: &Self) -> Ordering {
        // Denominators are positive, so cross-multiplication keeps the order.
        match (
            self.num.checked_mul(other.den),
            other.num.checked_mul(self.den),
        ) {
            (Some(a), Some(b)) => a.cmp(&b),
            _ => self
                .to_f64()
                .partial_cmp(&other.to_f64())
                .unwrap_or(Ordering::Equal),
        }
    }
}

impl fmt::Display for Ratio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduces_and_normalises_sign() {
        let r = Ratio::new(6, -8).unwrap();
        assert_eq!((r.num(), r.den()), (-3, 4));
        assert_eq!(Ratio::new(0, -5).unwrap(), Ratio::ZERO);
        assert!(Ratio::new(1, 0).is_err());
    }

    #[test]
    fn arithmetic_is_exact() {
        let third = Ratio::new(1, 3).unwrap();
        let sum = third
            .checked_add(third)
            .unwrap()
            .checked_add(third)
            .unwrap();
        assert_eq!(sum, Ratio::ONE);
        let p = Ratio::from_percent(15).complement().unwrap();
        assert_eq!(p, Ratio::new(17, 20).unwrap());
        assert_eq!(
            p.checked_div(Ratio::from_int(17)).unwrap(),
            Ratio::new(1, 20).unwrap()
        );
    }

    #[test]
    fn rounding_rules() {
        assert_eq!(div_round(7, 2, Rounding::Floor), 3);
        assert_eq!(div_round(7, 2, Rounding::Ceil), 4);
        assert_eq!(div_round(7, 2, Rounding::HalfEven), 4);
        assert_eq!(div_round(5, 2, Rounding::HalfEven), 2);
        assert_eq!(div_round(-7, 2, Rounding::Floor), -4);
        assert_eq!(div_round(-7, 2, Rounding::Ceil), -3);
        assert_eq!(div_round(-5, 2, Rounding::HalfEven), -2);
    }

    #[test]
    fn ordering_and_decimal() {
        let a = Ratio::new(2, 3).unwrap();
        let b = Ratio::new(3, 4).unwrap();
        assert!(a < b);
        assert_eq!(a.to_decimal(4), "0.6667");
        assert_eq!(Ratio::new(-1, 8).unwrap().to_decimal(2), "-0.12");
    }
}
