//! One batch of GPU-hour orders cleared at a single price.
//!
//! ```sh
//! cargo run -p orb-examples --bin batch_auction
//! ```

use orb_core::{AccountId, Amount, Result};
use orb_settlement::{clear, Order, Side};

fn main() -> Result<()> {
    let book = [
        ("research agent", Side::Buy, 40u64, 185i64),
        ("render studio", Side::Buy, 25, 172),
        ("university lab", Side::Buy, 60, 165),
        ("hobbyist", Side::Buy, 10, 150),
        ("operator north", Side::Sell, 50, 148),
        ("operator south", Side::Sell, 45, 160),
        ("spot reseller", Side::Sell, 30, 168),
        ("idle cluster", Side::Sell, 40, 180),
    ];
    let orders: Vec<Order> = book
        .iter()
        .enumerate()
        .map(|(i, (_, side, quantity, cents))| Order {
            account: AccountId(i as u64),
            side: *side,
            quantity: *quantity,
            limit: Amount::from_cents(*cents),
        })
        .collect();

    println!("orders (GPU-hours, limit per hour)");
    for (name, side, quantity, cents) in book {
        let side = if side == Side::Buy { "buy " } else { "sell" };
        println!(
            "  {side} {quantity:>3} @ {:>5}  {name}",
            Amount::from_cents(cents).to_plain()
        );
    }

    let c = clear(&orders)?;
    let Some(price) = c.price else {
        println!("\nno bid meets any offer; nothing trades");
        return Ok(());
    };
    println!("\nclearing price {}, volume {} GPU-hours", price, c.volume);
    for f in &c.fills {
        let name = book[f.account.raw() as usize].0;
        let side = if f.side == Side::Buy {
            "pays    "
        } else {
            "receives"
        };
        println!(
            "  {name:<15} {:>3} h  {side} {:>8}",
            f.quantity,
            f.value.to_plain()
        );
    }
    println!(
        "\nunserved at this price: {} h of demand, {} h of supply",
        c.unfilled_demand, c.unfilled_supply
    );
    println!(
        "gain against limits: buyers {}, sellers {}",
        c.buyer_surplus(&orders)?,
        c.seller_surplus(&orders)?
    );
    Ok(())
}
