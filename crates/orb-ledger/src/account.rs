//! Accounts and who may hold them.

use crate::policy::SpendPolicy;
use orb_core::{AccountId, Amount};

/// What kind of participant owns an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A person holding their own keys.
    Human,
    /// A company or merchant.
    Business,
    /// An autonomous software agent acting under a spending policy.
    Agent,
    /// A supplier of energy or compute.
    Provider,
    /// Funds held between two parties until a condition is met.
    Escrow,
    /// The issuer's contra account. Its balance is minus the supply, and it
    /// is the only kind allowed below zero.
    Issuance,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Human => "human",
            Kind::Business => "business",
            Kind::Agent => "agent",
            Kind::Provider => "provider",
            Kind::Escrow => "escrow",
            Kind::Issuance => "issuance",
        }
    }

    /// Whether the balance may be negative.
    pub fn may_overdraw(self) -> bool {
        matches!(self, Kind::Issuance)
    }
}

/// A ledger account.
#[derive(Debug, Clone)]
pub struct Account {
    pub id: AccountId,
    pub kind: Kind,
    pub label: String,
    pub balance: Amount,
    /// Optional spending rules checked on every debit.
    pub policy: Option<SpendPolicy>,
    /// Number of entries that have touched the account.
    pub activity: u64,
}

impl Account {
    pub fn new(id: AccountId, kind: Kind, label: &str) -> Account {
        Account {
            id,
            kind,
            label: label.to_string(),
            balance: Amount::ZERO,
            policy: None,
            activity: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_issuance_overdraws() {
        for k in [
            Kind::Human,
            Kind::Business,
            Kind::Agent,
            Kind::Provider,
            Kind::Escrow,
        ] {
            assert!(!k.may_overdraw(), "{}", k.name());
        }
        assert!(Kind::Issuance.may_overdraw());
    }
}
