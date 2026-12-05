//! One error type for the whole workspace.

use std::fmt;

/// Result alias used across the workspace.
pub type Result<T> = std::result::Result<T, OrbError>;

/// Everything that can go wrong in the model.
///
/// Amounts are carried as raw micro-units so that this module does not depend
/// on [`crate::Amount`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrbError {
    /// An integer operation left the range of `i128`.
    Overflow,
    /// A ratio or a division had a zero denominator.
    DivisionByZero,
    /// Text could not be read as a number, amount or identifier.
    Parse(String),
    /// A debit would take a non-issuance account below zero.
    InsufficientFunds {
        account: u64,
        needed_micro: i128,
        available_micro: i128,
    },
    /// The postings of a journal entry do not sum to zero.
    Unbalanced { residue_micro: i128 },
    /// A reference to something that does not exist.
    Unknown { kind: &'static str, id: u64 },
    /// An operation was attempted in a state that does not allow it.
    InvalidState {
        expected: &'static str,
        found: String,
    },
    /// A spending rule attached to an account refused the debit.
    PolicyViolation(String),
    /// A system-wide limit (issuance, cover, concentration) would be broken.
    LimitExceeded(String),
    /// The stored history fails verification.
    Corrupt(String),
    /// An argument is outside its domain.
    Invalid(String),
}

impl fmt::Display for OrbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrbError::Overflow => write!(f, "integer overflow"),
            OrbError::DivisionByZero => write!(f, "division by zero"),
            OrbError::Parse(s) => write!(f, "cannot parse: {s}"),
            OrbError::InsufficientFunds {
                account,
                needed_micro,
                available_micro,
            } => write!(
                f,
                "account {account} needs {needed_micro} micro-units, holds {available_micro}"
            ),
            OrbError::Unbalanced { residue_micro } => {
                write!(
                    f,
                    "entry does not balance, residue {residue_micro} micro-units"
                )
            }
            OrbError::Unknown { kind, id } => write!(f, "unknown {kind} {id}"),
            OrbError::InvalidState { expected, found } => {
                write!(f, "invalid state: expected {expected}, found {found}")
            }
            OrbError::PolicyViolation(s) => write!(f, "policy violation: {s}"),
            OrbError::LimitExceeded(s) => write!(f, "limit exceeded: {s}"),
            OrbError::Corrupt(s) => write!(f, "history corrupt: {s}"),
            OrbError::Invalid(s) => write!(f, "invalid argument: {s}"),
        }
    }
}

impl std::error::Error for OrbError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_name_the_account() {
        let e = OrbError::InsufficientFunds {
            account: 7,
            needed_micro: 10,
            available_micro: 3,
        };
        assert!(e.to_string().contains("account 7"));
    }
}
