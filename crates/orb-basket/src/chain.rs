//! A chained index that survives reweighting.
//!
//! Between reweightings the level moves with the cost of the current bundle.
//! When the bundle changes, the level is carried over unchanged and the new
//! bundle takes over from that point (a chain link). Without the link, a
//! change of composition would show up as a price move that never happened.

use crate::basket::{Basket, Prices};
use orb_core::{Amount, Instant, OrbError, Ratio, Result, Rounding};

/// What happened at one step of the chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// Prices were observed; the level moved by `factor`.
    Prices { at: Instant, factor: Ratio },
    /// The bundle was replaced; the level did not move.
    Reweight { at: Instant },
}

/// Index level with its history.
#[derive(Debug, Clone)]
pub struct ChainIndex {
    level: Ratio,
    basket: Basket,
    prices: Prices,
    links: Vec<Link>,
}

impl ChainIndex {
    /// Starts the chain at level 1 with the given bundle and prices.
    pub fn start(basket: Basket, prices: Prices) -> Result<ChainIndex> {
        if basket.cost_exact(&prices)?.is_zero() {
            return Err(OrbError::Invalid("bundle costs nothing".into()));
        }
        Ok(ChainIndex {
            level: Ratio::ONE,
            basket,
            prices,
            links: Vec::new(),
        })
    }

    pub fn level(&self) -> Ratio {
        self.level
    }

    pub fn basket(&self) -> &Basket {
        &self.basket
    }

    pub fn prices(&self) -> &Prices {
        &self.prices
    }

    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// Records a new price observation and returns the step factor.
    pub fn observe(&mut self, at: Instant, prices: Prices) -> Result<Ratio> {
        let before = self.basket.cost_exact(&self.prices)?;
        let after = self.basket.cost_exact(&prices)?;
        let factor = after.checked_div(before)?;
        self.level = self.level.checked_mul(factor)?;
        self.prices = prices;
        self.links.push(Link::Prices { at, factor });
        Ok(factor)
    }

    /// Replaces the bundle. The level is unchanged by construction.
    pub fn reweight(&mut self, at: Instant, basket: Basket) -> Result<()> {
        if basket.cost_exact(&self.prices)?.is_zero() {
            return Err(OrbError::Invalid("new bundle costs nothing".into()));
        }
        self.basket = basket;
        self.links.push(Link::Reweight { at });
        Ok(())
    }

    /// How many reference bundles one unit bought at the start, over how many
    /// it buys now: the reciprocal of the level.
    pub fn purchasing_power(&self) -> Result<Ratio> {
        self.level.recip()
    }

    /// The nominal amount that buys today what `base_amount` bought at the
    /// start of the chain.
    pub fn restate(&self, base_amount: Amount) -> Result<Amount> {
        base_amount.mul_ratio(self.level, Rounding::HalfEven)
    }

    /// Relative gap between an observed market quote for one bundle and the
    /// model cost of that bundle: `(quote - cost) / cost`.
    pub fn deviation(&self, market_quote: Amount) -> Result<Ratio> {
        let cost = self.basket.cost_exact(&self.prices)?;
        Ratio::from_int(market_quote.micro())
            .checked_sub(cost)?
            .checked_div(cost)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basket::fixtures::base;
    use orb_core::Resource;

    #[test]
    fn reweighting_does_not_move_the_level() {
        let (basket, p0) = base();
        let mut chain = ChainIndex::start(basket, p0.clone()).unwrap();
        let p1 = p0
            .shocked(Resource::Compute, Ratio::from_percent(110))
            .unwrap();
        chain.observe(Instant::from_secs(1), p1.clone()).unwrap();
        let before = chain.level();
        // 16.96 / 16.00
        assert_eq!(before, Ratio::new(1696, 1600).unwrap());
        chain
            .reweight(Instant::from_secs(2), Basket::from_units(3, 5, 2).unwrap())
            .unwrap();
        assert_eq!(chain.level(), before);
        // The next move is measured on the new bundle.
        let p2 = p1.shocked(Resource::Energy, Ratio::from_int(2)).unwrap();
        let factor = chain.observe(Instant::from_secs(3), p2).unwrap();
        // New bundle at p1: 0.60 + 8.80 + 6.00 = 15.40; at p2: 16.00.
        assert_eq!(factor, Ratio::new(1600, 1540).unwrap());
        assert_eq!(chain.links().len(), 3);
    }

    #[test]
    fn purchasing_power_is_the_reciprocal() {
        let (basket, p0) = base();
        let mut chain = ChainIndex::start(basket, p0.clone()).unwrap();
        let p1 = p0
            .shocked(Resource::Work, Ratio::from_percent(125))
            .unwrap();
        chain.observe(Instant::from_secs(1), p1).unwrap();
        let pp = chain.purchasing_power().unwrap();
        assert_eq!(pp.checked_mul(chain.level()).unwrap(), Ratio::ONE);
        assert_eq!(
            chain.restate(Amount::from_units(16)).unwrap(),
            Amount::from_cents(1750)
        );
    }

    #[test]
    fn deviation_from_a_market_quote() {
        let (basket, p0) = base();
        let chain = ChainIndex::start(basket, p0).unwrap();
        let d = chain.deviation(Amount::from_cents(1632)).unwrap();
        assert_eq!(d, Ratio::from_percent(2));
    }
}
