//! A provider's promise to deliver a resource, valued as collateral.

use orb_core::{
    AccountId, Amount, CommitmentId, Instant, OrbError, Ratio, Resource, Result, Rounding,
};

/// Life cycle of a commitment.
///
/// ```text
/// Pending -> Verified -> Delivered
///               |  \
///               |   -> Defaulted
///               -> Expired
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Registered, not yet checked. Counts for nothing.
    Pending,
    /// Checked by an independent verifier. Counts as collateral.
    Verified,
    /// Fully delivered. No longer collateral: the promise has been used up.
    Delivered,
    /// The provider failed to deliver.
    Defaulted,
    /// Reached its expiry without being called.
    Expired,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Pending => "pending",
            Status::Verified => "verified",
            Status::Delivered => "delivered",
            Status::Defaulted => "defaulted",
            Status::Expired => "expired",
        }
    }
}

/// A quantity of a resource promised at a stated unit value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commitment {
    pub id: CommitmentId,
    pub provider: AccountId,
    pub resource: Resource,
    /// Whole counting units promised (kWh, GPU-h, tasks).
    pub quantity: u64,
    /// Units already delivered against the promise.
    pub delivered: u64,
    /// Valuation per counting unit.
    pub unit_value: Amount,
    /// Fraction of gross value disregarded as a safety margin.
    pub haircut: Ratio,
    pub expires: Instant,
    pub status: Status,
}

impl Commitment {
    pub fn new(
        id: CommitmentId,
        provider: AccountId,
        resource: Resource,
        quantity: u64,
        unit_value: Amount,
        haircut: Ratio,
        expires: Instant,
    ) -> Result<Commitment> {
        if quantity == 0 {
            return Err(OrbError::Invalid("commitment of zero quantity".into()));
        }
        if !unit_value.is_positive() {
            return Err(OrbError::Invalid("unit value must be positive".into()));
        }
        if haircut.is_negative() || haircut > Ratio::ONE {
            return Err(OrbError::Invalid("haircut must lie in [0, 1]".into()));
        }
        Ok(Commitment {
            id,
            provider,
            resource,
            quantity,
            delivered: 0,
            unit_value,
            haircut,
            expires,
            status: Status::Pending,
        })
    }

    /// Units still owed.
    pub fn outstanding(&self) -> u64 {
        self.quantity - self.delivered
    }

    /// Value of the undelivered part before the haircut.
    pub fn gross_value(&self) -> Result<Amount> {
        self.unit_value.times(self.outstanding() as i128)
    }

    /// Value that counts toward issuance: zero unless verified, otherwise
    /// gross value less the haircut, rounded down.
    pub fn collateral_value(&self) -> Result<Amount> {
        if self.status != Status::Verified {
            return Ok(Amount::ZERO);
        }
        self.gross_value()?
            .mul_ratio(self.haircut.complement()?, Rounding::Floor)
    }

    fn expect(&self, wanted: Status) -> Result<()> {
        if self.status == wanted {
            Ok(())
        } else {
            Err(OrbError::InvalidState {
                expected: wanted.name(),
                found: self.status.name().to_string(),
            })
        }
    }

    pub fn verify(&mut self, at: Instant) -> Result<()> {
        self.expect(Status::Pending)?;
        if at >= self.expires {
            return Err(OrbError::Invalid("commitment already expired".into()));
        }
        self.status = Status::Verified;
        Ok(())
    }

    /// Records delivery of `units`. The commitment closes when nothing is owed.
    pub fn deliver(&mut self, units: u64) -> Result<()> {
        self.expect(Status::Verified)?;
        if units > self.outstanding() {
            return Err(OrbError::Invalid(format!(
                "delivery of {units} exceeds the {} outstanding",
                self.outstanding()
            )));
        }
        self.delivered += units;
        if self.outstanding() == 0 {
            self.status = Status::Delivered;
        }
        Ok(())
    }

    pub fn default(&mut self) -> Result<()> {
        self.expect(Status::Verified)?;
        self.status = Status::Defaulted;
        Ok(())
    }

    /// Expires the commitment if its date has passed. Returns whether it did.
    pub fn expire_if_due(&mut self, at: Instant) -> bool {
        let due = at >= self.expires && matches!(self.status, Status::Pending | Status::Verified);
        if due {
            self.status = Status::Expired;
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Commitment {
        Commitment::new(
            CommitmentId(1),
            AccountId(10),
            Resource::Compute,
            500,
            Amount::from_cents(160),
            Ratio::from_percent(20),
            Instant::from_secs(1_000),
        )
        .unwrap()
    }

    #[test]
    fn pending_commitments_are_worth_nothing() {
        let c = sample();
        assert_eq!(c.gross_value().unwrap(), Amount::from_units(800));
        assert_eq!(c.collateral_value().unwrap(), Amount::ZERO);
    }

    #[test]
    fn haircut_applies_after_verification() {
        let mut c = sample();
        c.verify(Instant::from_secs(1)).unwrap();
        assert_eq!(c.collateral_value().unwrap(), Amount::from_units(640));
    }

    #[test]
    fn delivery_uses_up_collateral() {
        let mut c = sample();
        c.verify(Instant::from_secs(1)).unwrap();
        c.deliver(125).unwrap();
        assert_eq!(c.collateral_value().unwrap(), Amount::from_units(480));
        assert!(c.deliver(376).is_err());
        c.deliver(375).unwrap();
        assert_eq!(c.status, Status::Delivered);
        assert_eq!(c.collateral_value().unwrap(), Amount::ZERO);
    }

    #[test]
    fn state_machine_refuses_wrong_moves() {
        let mut c = sample();
        assert!(c.deliver(1).is_err());
        assert!(c.default().is_err());
        assert!(!c.expire_if_due(Instant::from_secs(999)));
        assert!(c.expire_if_due(Instant::from_secs(1_000)));
        assert!(c.verify(Instant::from_secs(1_001)).is_err());
    }
}
