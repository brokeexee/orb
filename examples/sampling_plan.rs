//! How much checking, and how large a deposit?
//!
//! A provider delivers 120 GPU-hours. The verifier can re-measure only some
//! of them. This example tabulates, for several sample sizes, the chance of
//! catching a provider who shorts 6 of the hours, and the deposit that makes
//! shorting unprofitable. It then sizes a review panel.
//!
//! ```sh
//! cargo run -p orb-examples --bin sampling_plan
//! ```

use orb_audit::{deterrence, replication, sampling};
use orb_core::{Amount, Ratio, Result};

fn main() -> Result<()> {
    let (delivered, shorted) = (120u64, 6u64);
    let rate = Amount::from_cents(160);
    let gain = rate.times(shorted as i128)?;
    println!(
        "{delivered} GPU-hours delivered, {shorted} of them not real; the provider gains {gain}\n"
    );

    println!("sample  detection  deposit needed");
    for sample in [5u64, 10, 20, 30, 40, 60] {
        let p = sampling::detection_probability(delivered, shorted, sample)?;
        let deposit = deterrence::min_penalty(gain, p)?;
        println!(
            "{sample:>6}  {:>9}  {:>14}",
            p.to_decimal(4),
            deposit.to_plain()
        );
    }

    for percent in [90i64, 95, 99] {
        let target = Ratio::from_percent(percent);
        let k = sampling::min_sample(delivered, shorted, target)?.expect("there are defects");
        println!("smallest sample for {percent}% detection: {k} of {delivered}");
    }

    println!("\nreview panels (each reviewer right 85% of the time, 3.00 per review)");
    let q = Ratio::from_percent(85);
    let fee = Amount::from_cents(300);
    println!("panel  majority right     cost");
    for r in [1u32, 3, 5, 7, 9] {
        println!(
            "{r:>5}  {:>14}  {:>7}",
            replication::majority_correct(r, q)?.to_decimal(5),
            replication::cost(r, fee)?.to_plain()
        );
    }
    let target = Ratio::from_percent(99);
    match replication::min_replicas(q, target, 21)? {
        Some(r) => println!("smallest panel for 99%: {r} reviewers"),
        None => println!("no panel of up to 21 reviewers reaches 99%"),
    }
    Ok(())
}
