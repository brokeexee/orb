//! Jobs: terms and states.

use orb_core::{AccountId, Amount, Digest, Duration, Instant, JobId, OrbError, Result};

/// What the customer and the worker agreed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terms {
    /// Paid to the worker on acceptance.
    pub price: Amount,
    /// Latest moment at which a delivery counts.
    pub deadline: Instant,
    /// Time the customer has to accept or dispute after delivery. Silence
    /// for the whole window counts as acceptance.
    pub review_window: Duration,
}

impl Terms {
    pub fn validate(&self) -> Result<()> {
        if !self.price.is_positive() {
            return Err(OrbError::Invalid("job price must be positive".into()));
        }
        if self.review_window.is_zero() {
            return Err(OrbError::Invalid("review window must be positive".into()));
        }
        Ok(())
    }
}

/// Where a job stands.
///
/// ```text
/// Posted --fund--> Funded --deliver--> Delivered --accept / silence--> Settled
///    |               |                     |
///    |               | deadline passes     +--dispute--> Disputed --rule--> Settled
///    +--cancel       v
///    v            Refunded
/// Cancelled
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Terms recorded, nothing paid in.
    Posted,
    /// The price is in escrow.
    Funded,
    /// The worker has handed over a result; the review window is running.
    Delivered,
    /// The customer contested the result inside the review window.
    Disputed,
    /// Escrow has been paid out. Terminal.
    Settled,
    /// Escrow went back to the customer because nothing arrived in time. Terminal.
    Refunded,
    /// Withdrawn before funding. Terminal.
    Cancelled,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Posted => "posted",
            State::Funded => "funded",
            State::Delivered => "delivered",
            State::Disputed => "disputed",
            State::Settled => "settled",
            State::Refunded => "refunded",
            State::Cancelled => "cancelled",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, State::Settled | State::Refunded | State::Cancelled)
    }
}

/// A job and everything recorded about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub id: JobId,
    pub customer: AccountId,
    pub worker: AccountId,
    pub escrow: AccountId,
    pub terms: Terms,
    pub state: State,
    pub delivered_at: Option<Instant>,
    /// Commitment to the delivered result.
    pub deliverable: Option<Digest>,
    /// What the worker finally received.
    pub paid_to_worker: Amount,
    /// What went back to the customer.
    pub returned_to_customer: Amount,
}

impl Job {
    /// End of the review window, once delivered.
    pub fn review_ends(&self) -> Option<Instant> {
        self.delivered_at.map(|d| d.plus(self.terms.review_window))
    }

    pub(crate) fn expect(&self, wanted: State) -> Result<()> {
        if self.state == wanted {
            Ok(())
        } else {
            Err(OrbError::InvalidState {
                expected: wanted.name(),
                found: self.state.name().to_string(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terms_are_validated() {
        let ok = Terms {
            price: Amount::from_units(18),
            deadline: Instant::from_secs(100),
            review_window: Duration::from_minutes(30),
        };
        assert!(ok.validate().is_ok());
        assert!(Terms {
            price: Amount::ZERO,
            ..ok
        }
        .validate()
        .is_err());
        assert!(Terms {
            review_window: Duration::ZERO,
            ..ok
        }
        .validate()
        .is_err());
    }

    #[test]
    fn terminal_states() {
        assert!(State::Settled.is_terminal());
        assert!(State::Refunded.is_terminal());
        assert!(!State::Disputed.is_terminal());
    }
}
