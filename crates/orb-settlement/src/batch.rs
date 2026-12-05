//! Uniform-price batch clearing.
//!
//! Orders for one resource are collected over an interval and cleared
//! together. Every matched unit trades at the same price, so nobody gains by
//! being a moment earlier than someone else in the same batch.
//!
//! The rule: sort bids from highest limit to lowest and offers from lowest
//! to highest, match units while the bid limit is at least the offer limit,
//! and set the price halfway between the last matched bid and the last
//! matched offer. Every matched buyer pays no more than their limit and
//! every matched seller receives no less than theirs.

use orb_core::{AccountId, Amount, OrbError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Buy,
    Sell,
}

/// A limit order for whole counting units of one resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    pub account: AccountId,
    pub side: Side,
    pub quantity: u64,
    /// Highest acceptable price for a buy, lowest for a sell.
    pub limit: Amount,
}

/// What one order received.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fill {
    pub account: AccountId,
    pub side: Side,
    pub quantity: u64,
    /// `quantity * price`.
    pub value: Amount,
}

/// The result of clearing a batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clearing {
    /// `None` when no bid met any offer.
    pub price: Option<Amount>,
    pub volume: u64,
    pub fills: Vec<Fill>,
    /// Units asked for at or above the clearing price that were not served.
    pub unfilled_demand: u64,
    /// Units offered at or below the clearing price that were not taken.
    pub unfilled_supply: u64,
}

impl Clearing {
    /// Gain of matched buyers against their limits, summed.
    pub fn buyer_surplus(&self, orders: &[Order]) -> Result<Amount> {
        self.surplus(orders, Side::Buy)
    }

    /// Gain of matched sellers against their limits, summed.
    pub fn seller_surplus(&self, orders: &[Order]) -> Result<Amount> {
        self.surplus(orders, Side::Sell)
    }

    fn surplus(&self, orders: &[Order], side: Side) -> Result<Amount> {
        let Some(price) = self.price else {
            return Ok(Amount::ZERO);
        };
        let mut total = Amount::ZERO;
        for f in self.fills.iter().filter(|f| f.side == side) {
            // A fill belongs to the first order of that account and side.
            let order = orders
                .iter()
                .find(|o| o.account == f.account && o.side == side)
                .ok_or(OrbError::Invalid("fill without an order".into()))?;
            let edge = match side {
                Side::Buy => order.limit - price,
                Side::Sell => price - order.limit,
            };
            total = total.checked_add(edge.times(f.quantity as i128)?)?;
        }
        Ok(total)
    }
}

/// Clears one batch. Orders are not modified.
///
/// Ties at the same limit are served in the order given, which callers
/// should make arrival order.
pub fn clear(orders: &[Order]) -> Result<Clearing> {
    for o in orders {
        if o.quantity == 0 || !o.limit.is_positive() {
            return Err(OrbError::Invalid(
                "orders need a positive quantity and limit".into(),
            ));
        }
    }
    let mut bids: Vec<(usize, Order)> = orders
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, o)| o.side == Side::Buy)
        .collect();
    let mut asks: Vec<(usize, Order)> = orders
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, o)| o.side == Side::Sell)
        .collect();
    bids.sort_by(|a, b| b.1.limit.cmp(&a.1.limit).then(a.0.cmp(&b.0)));
    asks.sort_by(|a, b| a.1.limit.cmp(&b.1.limit).then(a.0.cmp(&b.0)));

    let mut bought = vec![0u64; bids.len()];
    let mut sold = vec![0u64; asks.len()];
    let (mut i, mut j) = (0usize, 0usize);
    let mut marginal: Option<(Amount, Amount)> = None;
    let mut volume = 0u64;
    while i < bids.len() && j < asks.len() && bids[i].1.limit >= asks[j].1.limit {
        let want = bids[i].1.quantity - bought[i];
        let have = asks[j].1.quantity - sold[j];
        let q = want.min(have);
        bought[i] += q;
        sold[j] += q;
        volume += q;
        marginal = Some((bids[i].1.limit, asks[j].1.limit));
        if bought[i] == bids[i].1.quantity {
            i += 1;
        }
        if sold[j] == asks[j].1.quantity {
            j += 1;
        }
    }

    let Some((last_bid, last_ask)) = marginal else {
        return Ok(Clearing {
            price: None,
            volume: 0,
            fills: Vec::new(),
            unfilled_demand: 0,
            unfilled_supply: 0,
        });
    };
    // Midpoint, rounded down to a micro-unit. It lies in [last_ask, last_bid].
    let price = Amount::from_micro((last_bid.micro() + last_ask.micro()).div_euclid(2));

    let mut fills = Vec::new();
    let mut unfilled_demand = 0u64;
    let mut unfilled_supply = 0u64;
    for (k, (_, o)) in bids.iter().enumerate() {
        if bought[k] > 0 {
            fills.push(Fill {
                account: o.account,
                side: Side::Buy,
                quantity: bought[k],
                value: price.times(bought[k] as i128)?,
            });
        }
        if o.limit >= price {
            unfilled_demand += o.quantity - bought[k];
        }
    }
    for (k, (_, o)) in asks.iter().enumerate() {
        if sold[k] > 0 {
            fills.push(Fill {
                account: o.account,
                side: Side::Sell,
                quantity: sold[k],
                value: price.times(sold[k] as i128)?,
            });
        }
        if o.limit <= price {
            unfilled_supply += o.quantity - sold[k];
        }
    }
    Ok(Clearing {
        price: Some(price),
        volume,
        fills,
        unfilled_demand,
        unfilled_supply,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buy(acct: u64, q: u64, cents: i64) -> Order {
        Order {
            account: AccountId(acct),
            side: Side::Buy,
            quantity: q,
            limit: Amount::from_cents(cents),
        }
    }

    fn sell(acct: u64, q: u64, cents: i64) -> Order {
        Order {
            account: AccountId(acct),
            side: Side::Sell,
            quantity: q,
            limit: Amount::from_cents(cents),
        }
    }

    #[test]
    fn one_price_for_the_whole_batch() {
        let orders = [
            buy(1, 10, 180),
            buy(2, 10, 165),
            buy(3, 10, 150),
            sell(11, 12, 140),
            sell(12, 12, 160),
            sell(13, 12, 175),
        ];
        let c = clear(&orders).unwrap();
        // 10 @180 x 140, 2 @165 x 140, 8 @165 x 160; then 150 < 160 stops.
        assert_eq!(c.volume, 20);
        assert_eq!(c.price, Some(Amount::from_micro(1_625_000)));
        let bought: u64 = c
            .fills
            .iter()
            .filter(|f| f.side == Side::Buy)
            .map(|f| f.quantity)
            .sum();
        let sold: u64 = c
            .fills
            .iter()
            .filter(|f| f.side == Side::Sell)
            .map(|f| f.quantity)
            .sum();
        assert_eq!((bought, sold), (20, 20));
        let paid: Amount = c
            .fills
            .iter()
            .filter(|f| f.side == Side::Buy)
            .map(|f| f.value)
            .sum();
        let received: Amount = c
            .fills
            .iter()
            .filter(|f| f.side == Side::Sell)
            .map(|f| f.value)
            .sum();
        assert_eq!(paid, received);
        assert_eq!(c.unfilled_demand, 0);
        assert_eq!(c.unfilled_supply, 4);
    }

    #[test]
    fn nobody_trades_through_their_limit() {
        let orders = [
            buy(1, 5, 200),
            buy(2, 7, 170),
            sell(11, 6, 120),
            sell(12, 9, 165),
        ];
        let c = clear(&orders).unwrap();
        let price = c.price.unwrap();
        for f in &c.fills {
            let o = orders.iter().find(|o| o.account == f.account).unwrap();
            match f.side {
                Side::Buy => assert!(price <= o.limit),
                Side::Sell => assert!(price >= o.limit),
            }
        }
        assert!(!c.buyer_surplus(&orders).unwrap().is_negative());
        assert!(!c.seller_surplus(&orders).unwrap().is_negative());
    }

    #[test]
    fn no_cross_no_trade() {
        let c = clear(&[buy(1, 5, 100), sell(2, 5, 101)]).unwrap();
        assert_eq!(c.price, None);
        assert_eq!(c.volume, 0);
        assert!(c.fills.is_empty());
    }

    #[test]
    fn ties_are_served_in_arrival_order() {
        let orders = [buy(1, 4, 150), buy(2, 4, 150), sell(11, 5, 150)];
        let c = clear(&orders).unwrap();
        let first = c.fills.iter().find(|f| f.account == AccountId(1)).unwrap();
        let second = c.fills.iter().find(|f| f.account == AccountId(2)).unwrap();
        assert_eq!((first.quantity, second.quantity), (4, 1));
        assert_eq!(c.unfilled_demand, 3);
    }

    #[test]
    fn malformed_orders() {
        assert!(clear(&[buy(1, 0, 100)]).is_err());
        assert!(clear(&[sell(1, 1, 0)]).is_err());
    }
}
