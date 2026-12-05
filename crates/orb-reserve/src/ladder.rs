//! The reserve ladder: which assets are sold first, and what they fetch.
//!
//! Reserve assets are grouped into rungs by how quickly they turn into
//! payment. Rung 0 is held at face value. Higher rungs can only be sold at a
//! discount, so a claim that reaches them costs the reserve more face value
//! than it pays out. [`Ladder::draw`] reports that cost explicitly.

use orb_core::{Amount, OrbError, Ratio, Result, Rounding};

/// One class of reserve asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rung {
    pub label: String,
    /// Sale order; lower tiers are used first.
    pub tier: u8,
    /// Face value still held.
    pub face: Amount,
    /// Fraction of face value lost when the asset is sold on demand.
    pub sale_discount: Ratio,
}

/// What was taken from one rung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sale {
    pub label: String,
    pub tier: u8,
    pub face_sold: Amount,
    pub proceeds: Amount,
}

/// The result of raising an amount from the ladder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draw {
    pub requested: Amount,
    pub raised: Amount,
    pub sales: Vec<Sale>,
    /// Part of the request the whole ladder could not meet.
    pub shortfall: Amount,
}

impl Draw {
    /// Face value given up in total.
    pub fn face_sold(&self) -> Amount {
        self.sales.iter().map(|s| s.face_sold).sum()
    }

    /// Face value lost to sale discounts.
    pub fn discount_cost(&self) -> Amount {
        self.face_sold() - self.raised
    }

    /// The highest tier that had to be touched, if any.
    pub fn deepest_tier(&self) -> Option<u8> {
        self.sales.iter().map(|s| s.tier).max()
    }
}

/// Reserve assets in sale order.
#[derive(Debug, Clone, Default)]
pub struct Ladder {
    rungs: Vec<Rung>,
}

impl Ladder {
    pub fn new() -> Ladder {
        Ladder { rungs: Vec::new() }
    }

    /// Adds a rung, keeping the ladder ordered by tier (stable within a tier).
    pub fn add(&mut self, label: &str, tier: u8, face: Amount, sale_discount: Ratio) -> Result<()> {
        if face.is_negative() {
            return Err(OrbError::Invalid("negative face value".into()));
        }
        if sale_discount.is_negative() || sale_discount >= Ratio::ONE {
            return Err(OrbError::Invalid("sale discount must lie in [0, 1)".into()));
        }
        let at = self
            .rungs
            .iter()
            .position(|r| r.tier > tier)
            .unwrap_or(self.rungs.len());
        self.rungs.insert(
            at,
            Rung {
                label: label.to_string(),
                tier,
                face,
                sale_discount,
            },
        );
        Ok(())
    }

    pub fn rungs(&self) -> &[Rung] {
        &self.rungs
    }

    /// Total face value held.
    pub fn face(&self) -> Amount {
        self.rungs.iter().map(|r| r.face).sum()
    }

    /// What the whole ladder would fetch if sold today.
    pub fn liquidation_value(&self) -> Result<Amount> {
        let mut total = Amount::ZERO;
        for r in &self.rungs {
            total = total.checked_add(
                r.face
                    .mul_ratio(r.sale_discount.complement()?, Rounding::Floor)?,
            )?;
        }
        Ok(total)
    }

    /// Works out a draw without changing the ladder.
    pub fn plan(&self, amount: Amount) -> Result<Draw> {
        if amount.is_negative() {
            return Err(OrbError::Invalid("negative draw".into()));
        }
        let mut need = amount;
        let mut sales = Vec::new();
        for r in &self.rungs {
            if need.is_zero() {
                break;
            }
            if r.face.is_zero() {
                continue;
            }
            let keep = r.sale_discount.complement()?;
            let rung_proceeds = r.face.mul_ratio(keep, Rounding::Floor)?;
            let (face_sold, proceeds) = if rung_proceeds <= need {
                (r.face, rung_proceeds)
            } else {
                // Sell just enough face to raise `need`; round the face up so
                // the claim is met in full, never by a micro-unit short.
                let face = need.div_ratio(keep, Rounding::Ceil)?.min(r.face);
                (face, need)
            };
            if proceeds.is_zero() {
                continue;
            }
            need -= proceeds;
            sales.push(Sale {
                label: r.label.clone(),
                tier: r.tier,
                face_sold,
                proceeds,
            });
        }
        Ok(Draw {
            requested: amount,
            raised: amount - need,
            sales,
            shortfall: need,
        })
    }

    /// Carries out a draw and removes the face value sold.
    pub fn draw(&mut self, amount: Amount) -> Result<Draw> {
        let draw = self.plan(amount)?;
        for sale in &draw.sales {
            let rung = self
                .rungs
                .iter_mut()
                .find(|r| r.label == sale.label && r.tier == sale.tier && r.face >= sale.face_sold)
                .expect("planned sale refers to an existing rung");
            rung.face -= sale.face_sold;
        }
        Ok(draw)
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;

    /// 100 at par, 200 at a 2% discount, 400 at a 10% discount.
    pub fn three_rungs() -> Ladder {
        let mut l = Ladder::new();
        l.add(
            "forward contracts",
            2,
            Amount::from_units(400),
            Ratio::from_percent(10),
        )
        .unwrap();
        l.add(
            "settlement balances",
            0,
            Amount::from_units(100),
            Ratio::ZERO,
        )
        .unwrap();
        l.add(
            "short bills",
            1,
            Amount::from_units(200),
            Ratio::from_percent(2),
        )
        .unwrap();
        l
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::three_rungs;
    use super::*;

    #[test]
    fn rungs_are_kept_in_tier_order() {
        let l = three_rungs();
        let tiers: Vec<u8> = l.rungs().iter().map(|r| r.tier).collect();
        assert_eq!(tiers, vec![0, 1, 2]);
        assert_eq!(l.face(), Amount::from_units(700));
        // 100 + 196 + 360
        assert_eq!(l.liquidation_value().unwrap(), Amount::from_units(656));
    }

    #[test]
    fn a_small_claim_stays_on_the_first_rung() {
        let mut l = three_rungs();
        let d = l.draw(Amount::from_units(60)).unwrap();
        assert_eq!(d.deepest_tier(), Some(0));
        assert_eq!(d.discount_cost(), Amount::ZERO);
        assert_eq!(l.rungs()[0].face, Amount::from_units(40));
    }

    #[test]
    fn a_larger_claim_pays_the_discount() {
        let mut l = three_rungs();
        // 100 from tier 0, 196 from tier 1 (all 200 face), 54 from tier 2
        // which costs 60 face.
        let d = l.draw(Amount::from_units(350)).unwrap();
        assert_eq!(d.shortfall, Amount::ZERO);
        assert_eq!(d.deepest_tier(), Some(2));
        assert_eq!(d.face_sold(), Amount::from_units(360));
        assert_eq!(d.discount_cost(), Amount::from_units(10));
        assert_eq!(l.rungs()[2].face, Amount::from_units(340));
    }

    #[test]
    fn the_ladder_can_run_out() {
        let mut l = three_rungs();
        let d = l.draw(Amount::from_units(700)).unwrap();
        assert_eq!(d.raised, Amount::from_units(656));
        assert_eq!(d.shortfall, Amount::from_units(44));
        assert_eq!(l.face(), Amount::ZERO);
    }

    #[test]
    fn planning_changes_nothing() {
        let l = three_rungs();
        let before = l.face();
        l.plan(Amount::from_units(500)).unwrap();
        assert_eq!(l.face(), before);
    }
}
