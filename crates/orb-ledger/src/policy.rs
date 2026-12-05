//! Spending rules for programmable accounts.

use orb_core::{AccountId, Amount, Duration, Instant, OrbError, Result};
use std::collections::{BTreeSet, VecDeque};

/// Rules checked before an account is debited.
///
/// All three rules are optional and independent:
///
/// * `per_payment` caps a single debit.
/// * `budget` caps the sum of debits inside a rolling `window`.
/// * `allow` restricts who may be paid.
#[derive(Debug, Clone, Default)]
pub struct SpendPolicy {
    pub per_payment: Option<Amount>,
    pub budget: Option<Amount>,
    pub window: Duration,
    pub allow: Option<BTreeSet<AccountId>>,
    /// Debits inside the current window, oldest first.
    history: VecDeque<(Instant, Amount)>,
}

impl SpendPolicy {
    pub fn new() -> SpendPolicy {
        SpendPolicy::default()
    }

    pub fn per_payment(mut self, cap: Amount) -> SpendPolicy {
        self.per_payment = Some(cap);
        self
    }

    /// At most `budget` in any span of length `window`.
    pub fn budget(mut self, budget: Amount, window: Duration) -> SpendPolicy {
        self.budget = Some(budget);
        self.window = window;
        self
    }

    pub fn allow(mut self, payees: impl IntoIterator<Item = AccountId>) -> SpendPolicy {
        self.allow = Some(payees.into_iter().collect());
        self
    }

    /// Sum of debits still inside the window at `at`.
    pub fn spent_in_window(&self, at: Instant) -> Amount {
        self.history
            .iter()
            .filter(|(t, _)| self.inside(*t, at))
            .map(|(_, a)| *a)
            .sum()
    }

    fn inside(&self, t: Instant, at: Instant) -> bool {
        at.saturating_since(t) < self.window
    }

    /// Budget left at `at`, if a budget is set.
    pub fn remaining(&self, at: Instant) -> Option<Amount> {
        self.budget.map(|b| b - self.spent_in_window(at))
    }

    /// Checks a debit of `amount` paid to `payees` without recording it.
    pub fn check(&self, at: Instant, amount: Amount, payees: &[AccountId]) -> Result<()> {
        if let Some(cap) = self.per_payment {
            if amount > cap {
                return Err(OrbError::PolicyViolation(format!(
                    "payment of {amount} is over the per-payment cap of {cap}"
                )));
            }
        }
        if let Some(allow) = &self.allow {
            if let Some(stranger) = payees.iter().find(|p| !allow.contains(p)) {
                return Err(OrbError::PolicyViolation(format!(
                    "{stranger} is not on the allow-list"
                )));
            }
        }
        if let Some(budget) = self.budget {
            let spent = self.spent_in_window(at);
            if spent + amount > budget {
                return Err(OrbError::PolicyViolation(format!(
                    "payment of {amount} would take window spending to {}, over the budget of {budget}",
                    spent + amount
                )));
            }
        }
        Ok(())
    }

    /// Records a debit that has been applied and drops expired history.
    pub fn record(&mut self, at: Instant, amount: Amount) {
        while let Some((t, _)) = self.history.front() {
            if self.inside(*t, at) {
                break;
            }
            self.history.pop_front();
        }
        if self.budget.is_some() {
            self.history.push_back((at, amount));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: u64) -> Instant {
        Instant::from_secs(s)
    }

    #[test]
    fn per_payment_cap() {
        let p = SpendPolicy::new().per_payment(Amount::from_units(5));
        assert!(p.check(t(0), Amount::from_units(5), &[]).is_ok());
        assert!(p.check(t(0), Amount::from_cents(501), &[]).is_err());
    }

    #[test]
    fn rolling_budget_frees_up_as_time_passes() {
        let mut p = SpendPolicy::new().budget(Amount::from_units(10), Duration::from_hours(1));
        p.check(t(0), Amount::from_units(6), &[]).unwrap();
        p.record(t(0), Amount::from_units(6));
        assert!(p.check(t(1800), Amount::from_units(5), &[]).is_err());
        p.check(t(1800), Amount::from_units(4), &[]).unwrap();
        p.record(t(1800), Amount::from_units(4));
        assert_eq!(p.remaining(t(1800)), Some(Amount::ZERO));
        // The first debit leaves the window exactly one hour after it was made.
        assert_eq!(p.remaining(t(3599)), Some(Amount::ZERO));
        assert_eq!(p.remaining(t(3600)), Some(Amount::from_units(6)));
    }

    #[test]
    fn allow_list() {
        let p = SpendPolicy::new().allow([AccountId(1), AccountId(2)]);
        assert!(p
            .check(t(0), Amount::from_units(1), &[AccountId(2)])
            .is_ok());
        let err = p
            .check(t(0), Amount::from_units(1), &[AccountId(2), AccountId(9)])
            .unwrap_err();
        assert!(err.to_string().contains("acct-0009"));
    }
}
