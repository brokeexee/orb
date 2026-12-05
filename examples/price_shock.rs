//! From price reports to an index move.
//!
//! Five reporters state prices for the three resources, twice. One of them
//! misreports compute in the second round. The feed drops that report, the
//! basket is repriced, and the move is decomposed by resource.
//!
//! ```sh
//! cargo run -p orb-examples --bin price_shock
//! ```

use orb_basket::{contributions, laspeyres, Basket, ChainIndex, Prices};
use orb_core::{AccountId, Amount, Duration, Instant, Ratio, Resource, Result};
use orb_oracle::{aggregate, Config, Report};

fn round(at: u64, prices: &[(Resource, [i64; 5])]) -> Vec<Report> {
    let mut reports = Vec::new();
    for (resource, cents) in prices {
        for (i, c) in cents.iter().enumerate() {
            reports.push(Report {
                reporter: AccountId(i as u64 + 1),
                resource: *resource,
                price: Amount::from_cents(*c),
                weight: [3, 2, 2, 1, 1][i],
                at: Instant::from_secs(at),
            });
        }
    }
    reports
}

fn table(reports: &[Report], now: Instant, config: &Config) -> Result<Prices> {
    let mut prices = Prices::new();
    for resource in Resource::ALL {
        let a = aggregate(reports, resource, now, config)?;
        println!(
            "  {:<8} {:>6}  from {} reports, range {}..{}{}",
            resource.name(),
            a.price.to_plain(),
            a.used.len(),
            a.low.to_plain(),
            a.high.to_plain(),
            if a.outliers.is_empty() {
                String::new()
            } else {
                format!(
                    ", dropped {:?}",
                    a.outliers.iter().map(|r| r.to_string()).collect::<Vec<_>>()
                )
            }
        );
        prices.set(resource, a.price)?;
    }
    Ok(prices)
}

fn main() -> Result<()> {
    let config = Config {
        max_age: Duration::from_minutes(15),
        quorum: 3,
        max_deviation: Ratio::from_percent(15),
    };

    println!("round 1");
    let first = round(
        600,
        &[
            (Resource::Energy, [20, 20, 21, 19, 20]),
            (Resource::Compute, [160, 158, 161, 160, 163]),
            (Resource::Work, [300, 300, 305, 295, 300]),
        ],
    );
    let p0 = table(&first, Instant::from_secs(700), &config)?;

    println!("round 2: energy is up, reporter 5 misstates compute");
    let second = round(
        1500,
        &[
            (Resource::Energy, [26, 27, 26, 25, 26]),
            (Resource::Compute, [159, 160, 158, 161, 40]),
            (Resource::Work, [300, 302, 300, 298, 300]),
        ],
    );
    let p1 = table(&second, Instant::from_secs(1600), &config)?;

    let basket = Basket::from_units(2, 6, 2)?;
    let level = laspeyres(&basket, &p0, &p1)?;
    println!(
        "\nbundle cost {} -> {}, index {}",
        basket.cost(&p0)?.to_plain(),
        basket.cost(&p1)?.to_plain(),
        level.to_decimal(5)
    );
    for c in contributions(&basket, &p0, &p1)? {
        println!(
            "  {:<8} share {}  relative {}  points {}",
            c.resource.name(),
            c.base_share.to_decimal(4),
            c.relative.to_decimal(4),
            c.points.to_decimal(5)
        );
    }

    let mut chain = ChainIndex::start(basket, p0)?;
    chain.observe(Instant::from_secs(1600), p1)?;
    println!(
        "\n100.00 at the start buys what {} buys now",
        chain.restate(Amount::from_units(100))?.to_plain()
    );
    Ok(())
}
