//! How much may be in issue.
//!
//! Supply is bounded by two independent limits, and the tighter one binds:
//!
//! * **Collateral limit.** Supply may not exceed the collateral value of
//!   verified commitments, after a per-provider concentration cap.
//! * **Liquidity limit.** Liquid reserves must cover at least a set fraction
//!   of supply, so `supply <= liquid / min_liquid_cover`.

use crate::commitment::{Commitment, Status};
use orb_core::{AccountId, Amount, CommitmentId, Instant, OrbError, Ratio, Result, Rounding};
use std::collections::BTreeMap;

/// Issuance rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// Liquid reserves required per unit of supply, for example 1/4.
    pub min_liquid_cover: Ratio,
    /// Largest share of counted collateral that one provider may supply.
    pub provider_cap: Ratio,
}

impl Policy {
    pub fn new(min_liquid_cover: Ratio, provider_cap: Ratio) -> Result<Policy> {
        if min_liquid_cover.is_negative() || min_liquid_cover.is_zero() {
            return Err(OrbError::Invalid("liquid cover must be positive".into()));
        }
        if provider_cap.is_negative() || provider_cap.is_zero() || provider_cap > Ratio::ONE {
            return Err(OrbError::Invalid("provider cap must lie in (0, 1]".into()));
        }
        Ok(Policy {
            min_liquid_cover,
            provider_cap,
        })
    }
}

/// The two limits and the room left under each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Headroom {
    pub collateral_limit: Amount,
    pub liquidity_limit: Amount,
    pub supply: Amount,
    /// Room under the binding limit; negative when supply is over it.
    pub available: Amount,
    /// True when the collateral limit is the tighter of the two.
    pub collateral_binds: bool,
}

/// The issuer's book: commitments, liquid reserves and units in issue.
#[derive(Debug, Clone)]
pub struct Book {
    policy: Policy,
    commitments: BTreeMap<CommitmentId, Commitment>,
    liquid: Amount,
    supply: Amount,
    next_id: u64,
}

impl Book {
    pub fn new(policy: Policy) -> Book {
        Book {
            policy,
            commitments: BTreeMap::new(),
            liquid: Amount::ZERO,
            supply: Amount::ZERO,
            next_id: 1,
        }
    }

    pub fn policy(&self) -> Policy {
        self.policy
    }

    pub fn liquid(&self) -> Amount {
        self.liquid
    }

    pub fn supply(&self) -> Amount {
        self.supply
    }

    pub fn commitments(&self) -> impl Iterator<Item = &Commitment> {
        self.commitments.values()
    }

    pub fn commitment(&self, id: CommitmentId) -> Result<&Commitment> {
        self.commitments.get(&id).ok_or(OrbError::Unknown {
            kind: "commitment",
            id: id.raw(),
        })
    }

    fn commitment_mut(&mut self, id: CommitmentId) -> Result<&mut Commitment> {
        self.commitments.get_mut(&id).ok_or(OrbError::Unknown {
            kind: "commitment",
            id: id.raw(),
        })
    }

    /// Registers a pending commitment and returns its identifier.
    #[allow(clippy::too_many_arguments)]
    pub fn register(
        &mut self,
        provider: AccountId,
        resource: orb_core::Resource,
        quantity: u64,
        unit_value: Amount,
        haircut: Ratio,
        expires: Instant,
    ) -> Result<CommitmentId> {
        let id = CommitmentId(self.next_id);
        let c = Commitment::new(
            id, provider, resource, quantity, unit_value, haircut, expires,
        )?;
        self.commitments.insert(id, c);
        self.next_id += 1;
        Ok(id)
    }

    pub fn verify(&mut self, id: CommitmentId, at: Instant) -> Result<()> {
        self.commitment_mut(id)?.verify(at)
    }

    pub fn deliver(&mut self, id: CommitmentId, units: u64) -> Result<()> {
        self.commitment_mut(id)?.deliver(units)
    }

    /// Marks a commitment as defaulted and returns the resulting shortfall
    /// of collateral against supply (zero if supply is still covered).
    pub fn default(&mut self, id: CommitmentId) -> Result<Amount> {
        self.commitment_mut(id)?.default()?;
        let limit = self.collateral_limit()?;
        Ok(if self.supply > limit {
            self.supply - limit
        } else {
            Amount::ZERO
        })
    }

    /// Expires everything that is due. Returns the identifiers affected.
    pub fn expire_due(&mut self, at: Instant) -> Vec<CommitmentId> {
        self.commitments
            .values_mut()
            .filter_map(|c| c.expire_if_due(at).then_some(c.id))
            .collect()
    }

    pub fn add_liquid(&mut self, amount: Amount) -> Result<()> {
        if amount.is_negative() {
            return Err(OrbError::Invalid("negative deposit".into()));
        }
        self.liquid = self.liquid.checked_add(amount)?;
        Ok(())
    }

    /// Removes liquid reserves, for example to pay a redemption.
    pub fn remove_liquid(&mut self, amount: Amount) -> Result<()> {
        if amount.is_negative() || amount > self.liquid {
            return Err(OrbError::LimitExceeded(format!(
                "cannot remove {amount} from liquid reserves of {}",
                self.liquid
            )));
        }
        self.liquid -= amount;
        Ok(())
    }

    /// Collateral value per provider, before the concentration cap.
    pub fn collateral_by_provider(&self) -> Result<BTreeMap<AccountId, Amount>> {
        let mut by = BTreeMap::new();
        for c in self.commitments.values() {
            if c.status == Status::Verified {
                let v = c.collateral_value()?;
                let slot = by.entry(c.provider).or_insert(Amount::ZERO);
                *slot = slot.checked_add(v)?;
            }
        }
        Ok(by)
    }

    /// Counted collateral after the concentration cap.
    ///
    /// A provider may supply at most `cap` of the counted total. Clipping one
    /// provider lowers the total, which can push another over the cap, so the
    /// clipping is repeated until it changes nothing. With `k` uncapped
    /// providers summing to `u` and `m` capped ones, the fixed point is
    /// `total = u / (1 - m * cap)`.
    pub fn collateral_limit(&self) -> Result<Amount> {
        let cap = self.policy.provider_cap;
        let mut values: Vec<Amount> = self.collateral_by_provider()?.into_values().collect();
        values.sort();
        values.reverse();
        let n = values.len();
        if n == 0 {
            return Ok(Amount::ZERO);
        }
        // Try capping the m largest providers, smallest m first.
        for m in 0..=n {
            let share_left =
                Ratio::ONE.checked_sub(cap.checked_mul(Ratio::from_int(m as i128))?)?;
            let uncapped: Amount = values[m..].iter().sum();
            if share_left.is_zero() || share_left.is_negative() {
                // Too few providers for the cap to be satisfiable at all:
                // only the uncapped remainder can be counted.
                continue;
            }
            let total = uncapped.div_ratio(share_left, Rounding::Floor)?;
            let ceiling = total.mul_ratio(cap, Rounding::Floor)?;
            let capped_ok = values[..m].iter().all(|v| *v >= ceiling);
            let uncapped_ok = values[m..].iter().all(|v| *v <= ceiling);
            if capped_ok && uncapped_ok {
                return Ok(total);
            }
        }
        Ok(Amount::ZERO)
    }

    /// Supply that the liquid reserves can support.
    pub fn liquidity_limit(&self) -> Result<Amount> {
        self.liquid
            .div_ratio(self.policy.min_liquid_cover, Rounding::Floor)
    }

    pub fn headroom(&self) -> Result<Headroom> {
        let collateral_limit = self.collateral_limit()?;
        let liquidity_limit = self.liquidity_limit()?;
        let collateral_binds = collateral_limit <= liquidity_limit;
        let binding = collateral_limit.min(liquidity_limit);
        Ok(Headroom {
            collateral_limit,
            liquidity_limit,
            supply: self.supply,
            available: binding - self.supply,
            collateral_binds,
        })
    }

    /// Liquid reserves over supply; `None` when nothing is in issue.
    pub fn liquid_cover(&self) -> Result<Option<Ratio>> {
        if self.supply.is_zero() {
            return Ok(None);
        }
        Ok(Some(self.liquid.ratio_to(self.supply)?))
    }

    /// Puts `amount` into issue if both limits allow it.
    pub fn issue(&mut self, amount: Amount) -> Result<()> {
        if !amount.is_positive() {
            return Err(OrbError::Invalid("issue amount must be positive".into()));
        }
        let h = self.headroom()?;
        if amount > h.available {
            let which = if h.collateral_binds {
                "collateral"
            } else {
                "liquidity"
            };
            return Err(OrbError::LimitExceeded(format!(
                "issue of {amount} exceeds {which} headroom of {}",
                h.available
            )));
        }
        self.supply = self.supply.checked_add(amount)?;
        Ok(())
    }

    /// Takes `amount` out of issue.
    pub fn retire(&mut self, amount: Amount) -> Result<()> {
        if amount.is_negative() || amount > self.supply {
            return Err(OrbError::Invalid(format!(
                "cannot retire {amount} from a supply of {}",
                self.supply
            )));
        }
        self.supply -= amount;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orb_core::Resource;

    fn policy(cap_percent: i64) -> Policy {
        Policy::new(Ratio::from_percent(25), Ratio::from_percent(cap_percent)).unwrap()
    }

    fn add(book: &mut Book, provider: u64, units: u64) -> CommitmentId {
        let id = book
            .register(
                AccountId(provider),
                Resource::Compute,
                units,
                Amount::from_units(1),
                Ratio::ZERO,
                Instant::from_secs(10_000),
            )
            .unwrap();
        book.verify(id, Instant::from_secs(1)).unwrap();
        id
    }

    #[test]
    fn tighter_limit_binds() {
        let mut book = Book::new(policy(100));
        add(&mut book, 1, 1_000);
        book.add_liquid(Amount::from_units(100)).unwrap();
        let h = book.headroom().unwrap();
        assert_eq!(h.collateral_limit, Amount::from_units(1_000));
        assert_eq!(h.liquidity_limit, Amount::from_units(400));
        assert!(!h.collateral_binds);
        assert!(book.issue(Amount::from_units(401)).is_err());
        book.issue(Amount::from_units(400)).unwrap();
        assert_eq!(book.headroom().unwrap().available, Amount::ZERO);
        assert_eq!(book.liquid_cover().unwrap(), Some(Ratio::from_percent(25)));
    }

    #[test]
    fn concentration_cap_reaches_a_fixed_point() {
        // 600, 300 and 100 under a 50% cap: the largest is clipped to the sum
        // of the others, so 400 + 400 = 800 counts.
        let mut book = Book::new(policy(50));
        add(&mut book, 1, 600);
        add(&mut book, 2, 300);
        add(&mut book, 3, 100);
        assert_eq!(book.collateral_limit().unwrap(), Amount::from_units(800));
    }

    #[test]
    fn cap_does_nothing_when_nobody_exceeds_it() {
        let mut book = Book::new(policy(50));
        add(&mut book, 1, 300);
        add(&mut book, 2, 300);
        add(&mut book, 3, 300);
        assert_eq!(book.collateral_limit().unwrap(), Amount::from_units(900));
    }

    #[test]
    fn a_single_provider_cannot_back_supply_under_a_cap() {
        let mut book = Book::new(policy(50));
        add(&mut book, 1, 600);
        assert_eq!(book.collateral_limit().unwrap(), Amount::ZERO);
    }

    #[test]
    fn default_reports_the_shortfall() {
        let mut book = Book::new(policy(100));
        let a = add(&mut book, 1, 300);
        add(&mut book, 2, 200);
        book.add_liquid(Amount::from_units(1_000)).unwrap();
        book.issue(Amount::from_units(450)).unwrap();
        assert_eq!(book.default(a).unwrap(), Amount::from_units(250));
        assert!(book.headroom().unwrap().available.is_negative());
        book.retire(Amount::from_units(250)).unwrap();
        assert_eq!(book.headroom().unwrap().available, Amount::ZERO);
    }
}
