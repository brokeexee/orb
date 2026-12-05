//! A bundle of resource quantities and a table of unit prices.

use orb_core::{Amount, OrbError, Ratio, Resource, Result, Rounding};
use std::collections::BTreeMap;

/// One line of the basket: how much of a resource the bundle contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Component {
    pub resource: Resource,
    /// Quantity in the resource's own counting unit (kWh, GPU-h, task).
    pub quantity: Ratio,
}

/// Unit prices, one per resource, in ∅ per counting unit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Prices(BTreeMap<Resource, Amount>);

impl Prices {
    pub fn new() -> Prices {
        Prices(BTreeMap::new())
    }

    /// Builder-style insert. Prices must be positive.
    pub fn with(mut self, resource: Resource, price: Amount) -> Result<Prices> {
        self.set(resource, price)?;
        Ok(self)
    }

    pub fn set(&mut self, resource: Resource, price: Amount) -> Result<()> {
        if !price.is_positive() {
            return Err(OrbError::Invalid(format!(
                "price of {resource} must be positive"
            )));
        }
        self.0.insert(resource, price);
        Ok(())
    }

    pub fn get(&self, resource: Resource) -> Result<Amount> {
        self.0
            .get(&resource)
            .copied()
            .ok_or_else(|| OrbError::Invalid(format!("no price for {resource}")))
    }

    pub fn iter(&self) -> impl Iterator<Item = (Resource, Amount)> + '_ {
        self.0.iter().map(|(r, a)| (*r, *a))
    }

    /// A copy with one price multiplied by `factor` (half-even).
    pub fn shocked(&self, resource: Resource, factor: Ratio) -> Result<Prices> {
        let mut next = self.clone();
        let p = self.get(resource)?.mul_ratio(factor, Rounding::HalfEven)?;
        next.set(resource, p)?;
        Ok(next)
    }
}

/// The reference bundle. At most one component per resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Basket {
    components: Vec<Component>,
}

impl Basket {
    pub fn new(components: Vec<Component>) -> Result<Basket> {
        if components.is_empty() {
            return Err(OrbError::Invalid("basket is empty".into()));
        }
        for (i, c) in components.iter().enumerate() {
            if c.quantity.is_negative() {
                return Err(OrbError::Invalid(format!(
                    "negative quantity of {}",
                    c.resource
                )));
            }
            if components[..i].iter().any(|d| d.resource == c.resource) {
                return Err(OrbError::Invalid(format!("{} listed twice", c.resource)));
            }
        }
        if components.iter().all(|c| c.quantity.is_zero()) {
            return Err(OrbError::Invalid("basket has no quantity".into()));
        }
        Ok(Basket { components })
    }

    /// Convenience constructor from whole quantities.
    pub fn from_units(energy: i128, compute: i128, work: i128) -> Result<Basket> {
        Basket::new(vec![
            Component {
                resource: Resource::Energy,
                quantity: Ratio::from_int(energy),
            },
            Component {
                resource: Resource::Compute,
                quantity: Ratio::from_int(compute),
            },
            Component {
                resource: Resource::Work,
                quantity: Ratio::from_int(work),
            },
        ])
    }

    pub fn components(&self) -> &[Component] {
        &self.components
    }

    pub fn quantity(&self, resource: Resource) -> Ratio {
        self.components
            .iter()
            .find(|c| c.resource == resource)
            .map(|c| c.quantity)
            .unwrap_or(Ratio::ZERO)
    }

    /// Cost of one line at the given prices, as an exact fraction of micro-units.
    pub fn line_cost(&self, c: &Component, prices: &Prices) -> Result<Ratio> {
        Ratio::from_int(prices.get(c.resource)?.micro()).checked_mul(c.quantity)
    }

    /// Cost of the whole bundle as an exact fraction of micro-units.
    pub fn cost_exact(&self, prices: &Prices) -> Result<Ratio> {
        let mut total = Ratio::ZERO;
        for c in &self.components {
            total = total.checked_add(self.line_cost(c, prices)?)?;
        }
        Ok(total)
    }

    /// Cost of the whole bundle, rounded half-even to a micro-unit.
    pub fn cost(&self, prices: &Prices) -> Result<Amount> {
        Ok(Amount::from_micro(
            self.cost_exact(prices)?.round(Rounding::HalfEven),
        ))
    }

    /// Expenditure shares at the given prices. They sum to exactly one.
    pub fn shares(&self, prices: &Prices) -> Result<Vec<(Resource, Ratio)>> {
        let total = self.cost_exact(prices)?;
        if total.is_zero() {
            return Err(OrbError::DivisionByZero);
        }
        self.components
            .iter()
            .map(|c| Ok((c.resource, self.line_cost(c, prices)?.checked_div(total)?)))
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;

    /// 2 kWh, 6 GPU-h and 2 tasks at 0.20, 1.60 and 3.00.
    pub fn base() -> (Basket, Prices) {
        let basket = Basket::from_units(2, 6, 2).unwrap();
        let prices = Prices::new()
            .with(Resource::Energy, Amount::from_cents(20))
            .unwrap()
            .with(Resource::Compute, Amount::from_cents(160))
            .unwrap()
            .with(Resource::Work, Amount::from_cents(300))
            .unwrap();
        (basket, prices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_is_the_sum_of_lines() {
        let (basket, prices) = fixtures::base();
        // 2 * 0.20 + 6 * 1.60 + 2 * 3.00 = 16.00
        assert_eq!(basket.cost(&prices).unwrap(), Amount::from_cents(1600));
    }

    #[test]
    fn shares_sum_to_one() {
        let (basket, prices) = fixtures::base();
        let shares = basket.shares(&prices).unwrap();
        let mut sum = Ratio::ZERO;
        for (_, s) in &shares {
            sum = sum.checked_add(*s).unwrap();
        }
        assert_eq!(sum, Ratio::ONE);
        assert_eq!(shares[1].1, Ratio::new(3, 5).unwrap());
    }

    #[test]
    fn rejects_malformed_baskets() {
        assert!(Basket::new(vec![]).is_err());
        assert!(Basket::from_units(0, 0, 0).is_err());
        let twice = vec![
            Component {
                resource: Resource::Energy,
                quantity: Ratio::ONE,
            },
            Component {
                resource: Resource::Energy,
                quantity: Ratio::ONE,
            },
        ];
        assert!(Basket::new(twice).is_err());
        assert!(Prices::new().with(Resource::Work, Amount::ZERO).is_err());
    }
}
