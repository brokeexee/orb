//! Agreement between two independent checkers.
//!
//! When two reviewers label the same items, raw agreement overstates how
//! much they confirm each other, because some agreement happens by chance.
//! Cohen's kappa removes the chance part:
//!
//! ```text
//! kappa = (p_o - p_e) / (1 - p_e)
//! ```
//!
//! where `p_o` is the observed share of matching labels and `p_e` is the
//! share expected if each reviewer labelled independently at their own
//! marginal rates. Everything here is an exact fraction.

use orb_core::{OrbError, Ratio, Result};

/// A square table of counts: `cell[i][j]` items were labelled `i` by the
/// first reviewer and `j` by the second.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confusion {
    k: usize,
    cells: Vec<u64>,
}

impl Confusion {
    /// An empty table for `k` labels.
    pub fn new(k: usize) -> Result<Confusion> {
        if k < 2 {
            return Err(OrbError::Invalid("need at least two labels".into()));
        }
        Ok(Confusion {
            k,
            cells: vec![0; k * k],
        })
    }

    /// Builds a table from rows of counts.
    pub fn from_rows(rows: &[&[u64]]) -> Result<Confusion> {
        let mut t = Confusion::new(rows.len())?;
        for (i, row) in rows.iter().enumerate() {
            if row.len() != t.k {
                return Err(OrbError::Invalid("table is not square".into()));
            }
            for (j, v) in row.iter().enumerate() {
                t.cells[i * t.k + j] = *v;
            }
        }
        Ok(t)
    }

    /// Records one item labelled `first` and `second`.
    pub fn record(&mut self, first: usize, second: usize) -> Result<()> {
        if first >= self.k || second >= self.k {
            return Err(OrbError::Invalid("label out of range".into()));
        }
        self.cells[first * self.k + second] += 1;
        Ok(())
    }

    pub fn labels(&self) -> usize {
        self.k
    }

    pub fn cell(&self, i: usize, j: usize) -> u64 {
        self.cells[i * self.k + j]
    }

    pub fn total(&self) -> u64 {
        self.cells.iter().sum()
    }

    fn row_sum(&self, i: usize) -> u64 {
        (0..self.k).map(|j| self.cell(i, j)).sum()
    }

    fn col_sum(&self, j: usize) -> u64 {
        (0..self.k).map(|i| self.cell(i, j)).sum()
    }

    /// Observed agreement: the diagonal over the total.
    pub fn observed(&self) -> Result<Ratio> {
        let diag: u64 = (0..self.k).map(|i| self.cell(i, i)).sum();
        Ratio::new(diag as i128, self.total() as i128)
    }

    /// Agreement expected by chance from the two sets of marginals.
    pub fn expected(&self) -> Result<Ratio> {
        let n = self.total() as i128;
        let mut sum = 0i128;
        for i in 0..self.k {
            sum = sum
                .checked_add(self.row_sum(i) as i128 * self.col_sum(i) as i128)
                .ok_or(OrbError::Overflow)?;
        }
        Ratio::new(sum, n.checked_mul(n).ok_or(OrbError::Overflow)?)
    }

    /// Cohen's kappa. Undefined (an error) when chance agreement is total,
    /// that is when both reviewers used a single label throughout.
    pub fn kappa(&self) -> Result<Ratio> {
        let po = self.observed()?;
        let pe = self.expected()?;
        let room = pe.complement()?;
        if room.is_zero() {
            return Err(OrbError::DivisionByZero);
        }
        po.checked_sub(pe)?.checked_div(room)
    }

    /// Share of items on which the reviewers disagreed.
    pub fn disagreement(&self) -> Result<Ratio> {
        self.observed()?.complement()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textbook_two_by_two() {
        // 20 and 15 on the diagonal, 5 and 10 off it.
        let t = Confusion::from_rows(&[&[20, 5], &[10, 15]]).unwrap();
        assert_eq!(t.total(), 50);
        assert_eq!(t.observed().unwrap(), Ratio::new(7, 10).unwrap());
        // (25*30 + 25*20) / 2500
        assert_eq!(t.expected().unwrap(), Ratio::new(1, 2).unwrap());
        assert_eq!(t.kappa().unwrap(), Ratio::new(2, 5).unwrap());
        assert_eq!(t.disagreement().unwrap(), Ratio::new(3, 10).unwrap());
    }

    #[test]
    fn perfect_agreement_is_one() {
        let t = Confusion::from_rows(&[&[12, 0, 0], &[0, 7, 0], &[0, 0, 9]]).unwrap();
        assert_eq!(t.kappa().unwrap(), Ratio::ONE);
    }

    #[test]
    fn chance_level_agreement_is_zero() {
        // Independent labelling at 50/50 marginals.
        let t = Confusion::from_rows(&[&[25, 25], &[25, 25]]).unwrap();
        assert_eq!(t.kappa().unwrap(), Ratio::ZERO);
    }

    #[test]
    fn high_raw_agreement_can_mean_little() {
        // 90% raw agreement, but almost everything is one label.
        let t = Confusion::from_rows(&[&[90, 5], &[5, 0]]).unwrap();
        assert_eq!(t.observed().unwrap(), Ratio::from_percent(90));
        assert!(t.kappa().unwrap().is_negative());
    }

    #[test]
    fn recording_matches_the_table() {
        let mut t = Confusion::new(2).unwrap();
        for _ in 0..3 {
            t.record(0, 0).unwrap();
        }
        t.record(1, 0).unwrap();
        assert_eq!(t.cell(1, 0), 1);
        assert!(t.record(2, 0).is_err());
        assert!(Confusion::new(1).is_err());
        let one_label = Confusion::from_rows(&[&[10, 0], &[0, 0]]).unwrap();
        assert!(one_label.kappa().is_err());
    }
}
