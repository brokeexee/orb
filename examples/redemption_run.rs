//! A reserve under redemption pressure and provider default.
//!
//! Builds a book and a ladder, then asks two questions: how large a
//! redemption can be met in full, and what does the failure of each provider
//! leave uncovered?
//!
//! ```sh
//! cargo run -p orb-examples --bin redemption_run
//! ```

use orb_core::{AccountId, Amount, Instant, Ratio, Resource, Result};
use orb_reserve::{Book, Ladder, Policy};
use orb_stress::{default, redemption};

fn main() -> Result<()> {
    // ---- the book -------------------------------------------------------
    let mut book = Book::new(Policy::new(
        Ratio::from_percent(20),
        Ratio::from_percent(50),
    )?);
    let horizon = Instant::from_secs(90 * 86_400);
    let commitments = [
        (
            1u64,
            "solar farm",
            Resource::Energy,
            30_000u64,
            20i64,
            10i64,
        ),
        (2, "GPU operator A", Resource::Compute, 4_000, 160, 20),
        (3, "GPU operator B", Resource::Compute, 2_500, 160, 20),
        (4, "review pool", Resource::Work, 400, 300, 25),
    ];
    for (provider, _, resource, quantity, cents, haircut) in commitments {
        let id = book.register(
            AccountId(provider),
            resource,
            quantity,
            Amount::from_cents(cents),
            Ratio::from_percent(haircut),
            horizon,
        )?;
        book.verify(id, Instant::from_secs(1))?;
    }
    book.add_liquid(Amount::from_units(2_400))?;
    let h = book.headroom()?;
    println!("collateral limit  {}", h.collateral_limit);
    println!("liquidity limit   {}", h.liquidity_limit);
    let supply = Amount::from_units(9_000);
    book.issue(supply)?;
    println!(
        "in issue          {}  (headroom left {})\n",
        supply,
        book.headroom()?.available
    );

    // ---- the ladder -----------------------------------------------------
    let mut ladder = Ladder::new();
    ladder.add(
        "settlement balances",
        0,
        Amount::from_units(2_400),
        Ratio::ZERO,
    )?;
    ladder.add(
        "short bills",
        1,
        Amount::from_units(3_000),
        Ratio::from_percent(1),
    )?;
    ladder.add(
        "forward energy",
        2,
        Amount::from_units(2_500),
        Ratio::from_percent(6),
    )?;
    ladder.add(
        "forward compute",
        3,
        Amount::from_units(2_500),
        Ratio::from_percent(12),
    )?;
    println!(
        "ladder face {}, liquidation value {}\n",
        ladder.face(),
        ladder.liquidation_value()?
    );

    // ---- redemption shocks ----------------------------------------------
    let fee = Ratio::from_bps(25);
    println!("shock  requested      paid  fill     tier  discount cost");
    for r in redemption::sweep(&ladder, supply, fee, &redemption::grid(10)?)? {
        println!(
            "{:>4}%  {:>9}  {:>8}  {:<7}  {:>4}  {:>13}",
            r.shock.checked_mul(Ratio::from_int(100))?.to_decimal(0),
            r.requested.to_plain(),
            r.paid.to_plain(),
            r.fill.to_decimal(4),
            r.deepest_tier.map_or("-".to_string(), |t| t.to_string()),
            r.discount_cost.to_plain()
        );
    }
    match redemption::first_shortfall(&ladder, supply, fee)? {
        Some(bps) => println!(
            "\nfirst redemption not met in full: {}.{:02}% of supply",
            bps / 100,
            bps % 100
        ),
        None => println!("\nevery redemption up to the whole supply is met in full"),
    }

    // ---- provider defaults ------------------------------------------------
    println!("\nprovider         collateral after   shortfall  uncovered");
    for r in default::provider_defaults(&book)? {
        let name = commitments
            .iter()
            .find(|c| AccountId(c.0) == r.provider)
            .map_or("?", |c| c.1);
        println!(
            "{:<16} {:>16}  {:>10}  {:>8}%",
            name,
            r.collateral_after.to_plain(),
            r.shortfall.to_plain(),
            r.uncovered_share
                .checked_mul(Ratio::from_int(100))?
                .to_decimal(2)
        );
    }
    println!(
        "\nsupply that survives any single default: {}",
        default::single_default_safe_supply(&book)?
    );
    Ok(())
}
