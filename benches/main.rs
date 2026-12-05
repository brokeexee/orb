//! A small timing harness.
//!
//! Standard library only: each case is run for a fixed number of iterations
//! and the wall-clock time is reported. The figures depend on the machine
//! and the build profile; they are for comparing one change against another
//! on the same machine, and are not published anywhere as results.
//!
//! ```sh
//! cargo run --release -p orb-bench
//! cargo run --release -p orb-bench -- ledger     # cases whose name contains "ledger"
//! ```

use orb_core::{sha256, AccountId, Amount, Instant, Ratio, Rounding};
use orb_ledger::{Kind, Ledger};
use orb_reserve::{Ladder, Window};
use orb_settlement::{clear, Order, Side};
use orb_sim::cluster::Contract;
use std::hint::black_box;
use std::time::Instant as WallClock;

struct Case {
    name: &'static str,
    /// What one iteration does, for the report.
    unit: &'static str,
    iterations: u64,
    run: fn(u64) -> u64,
}

/// A cheap deterministic sequence so that inputs vary between iterations.
fn mix(i: u64) -> u64 {
    let mut z = i.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z ^ (z >> 27)
}

fn bench_sha256(iterations: u64) -> u64 {
    let block = [0xA5u8; 4096];
    let mut acc = 0u64;
    for _ in 0..iterations {
        acc ^= sha256(black_box(&block)).as_bytes()[0] as u64;
    }
    acc
}

fn bench_ratio(iterations: u64) -> u64 {
    let mut acc = Ratio::ZERO;
    for i in 0..iterations {
        let r = Ratio::new((mix(i) % 997) as i128 + 1, (mix(i + 1) % 991) as i128 + 1).unwrap();
        acc = acc.checked_add(r).unwrap();
        if i % 8 == 7 {
            // Keep the denominator from growing without bound.
            acc = Ratio::from_int(acc.round(Rounding::Floor));
        }
    }
    acc.num() as u64
}

fn bench_mul_ratio(iterations: u64) -> u64 {
    let rate = Ratio::new(17, 20).unwrap();
    let mut acc = Amount::ZERO;
    for i in 0..iterations {
        let a = Amount::from_micro((mix(i) % 1_000_000_000) as i128);
        acc += a.mul_ratio(black_box(rate), Rounding::HalfEven).unwrap();
    }
    acc.micro() as u64
}

fn bench_ledger_post(iterations: u64) -> u64 {
    let mut ledger = Ledger::new();
    let accounts: Vec<AccountId> = (0..16)
        .map(|i| ledger.open(Kind::Business, &format!("a{i}")).unwrap())
        .collect();
    for a in &accounts {
        ledger
            .mint(
                Instant::from_secs(0),
                *a,
                Amount::from_units(1_000_000),
                "float",
            )
            .unwrap();
    }
    for i in 0..iterations {
        let from = accounts[(mix(i) % 16) as usize];
        let to = accounts[((mix(i) % 15 + 1 + mix(i) % 16) % 16) as usize];
        if from != to {
            ledger
                .transfer(
                    Instant::from_secs(i),
                    from,
                    to,
                    Amount::from_cents(1),
                    "pay",
                )
                .unwrap();
        }
    }
    ledger.journal().len() as u64
}

fn bench_ledger_verify(iterations: u64) -> u64 {
    let mut ledger = Ledger::new();
    let a = ledger.open(Kind::Human, "a").unwrap();
    let b = ledger.open(Kind::Human, "b").unwrap();
    ledger
        .mint(
            Instant::from_secs(0),
            a,
            Amount::from_units(1_000_000),
            "float",
        )
        .unwrap();
    for i in 0..2_000u64 {
        ledger
            .transfer(Instant::from_secs(i), a, b, Amount::from_cents(1), "pay")
            .unwrap();
    }
    let mut ok = 0;
    for _ in 0..iterations {
        ok += black_box(&ledger).verify().is_ok() as u64;
    }
    ok
}

fn bench_batch_clear(iterations: u64) -> u64 {
    let orders: Vec<Order> = (0..200u64)
        .map(|i| Order {
            account: AccountId(i),
            side: if i % 2 == 0 { Side::Buy } else { Side::Sell },
            quantity: mix(i) % 50 + 1,
            limit: Amount::from_cents((mix(i + 7) % 120 + 100) as i64),
        })
        .collect();
    let mut volume = 0;
    for _ in 0..iterations {
        volume += clear(black_box(&orders)).unwrap().volume;
    }
    volume
}

fn bench_redemption(iterations: u64) -> u64 {
    let mut base = Ladder::new();
    for tier in 0..4u8 {
        base.add(
            &format!("tier {tier}"),
            tier,
            Amount::from_units(250_000),
            Ratio::from_percent(tier as i64 * 3),
        )
        .unwrap();
    }
    let mut paid = Amount::ZERO;
    for i in 0..iterations {
        let mut ladder = base.clone();
        let mut window = Window::new(Ratio::from_bps(50)).unwrap();
        for h in 0..50u64 {
            window
                .submit(
                    AccountId(h),
                    Amount::from_units((mix(i + h) % 30_000 + 1) as i64),
                )
                .unwrap();
        }
        paid += window.close(&mut ladder).unwrap().total_paid();
    }
    paid.micro() as u64
}

fn bench_cluster_table(iterations: u64) -> u64 {
    let contract = Contract::reference();
    let groups: Vec<u32> = (1..=64).collect();
    let mut covered = 0;
    for _ in 0..iterations {
        covered += contract
            .table(black_box(&groups))
            .unwrap()
            .iter()
            .filter(|r| r.covers_cost)
            .count() as u64;
    }
    covered
}

fn bench_scenario(iterations: u64) -> u64 {
    let mut entries = 0;
    for i in 0..iterations {
        entries += orb_sim::run(4 + (i % 5) as u32).unwrap().journal_entries as u64;
    }
    entries
}

const CASES: &[Case] = &[
    Case {
        name: "sha256/4KiB",
        unit: "4 KiB block",
        iterations: 20_000,
        run: bench_sha256,
    },
    Case {
        name: "ratio/add",
        unit: "addition",
        iterations: 500_000,
        run: bench_ratio,
    },
    Case {
        name: "amount/mul_ratio",
        unit: "multiplication",
        iterations: 2_000_000,
        run: bench_mul_ratio,
    },
    Case {
        name: "ledger/transfer",
        unit: "posted entry",
        iterations: 100_000,
        run: bench_ledger_post,
    },
    Case {
        name: "ledger/verify-2000",
        unit: "full verification",
        iterations: 200,
        run: bench_ledger_verify,
    },
    Case {
        name: "batch/clear-200",
        unit: "batch of 200 orders",
        iterations: 5_000,
        run: bench_batch_clear,
    },
    Case {
        name: "reserve/window-50",
        unit: "window of 50 requests",
        iterations: 5_000,
        run: bench_redemption,
    },
    Case {
        name: "sim/cluster-64",
        unit: "table of 64 rows",
        iterations: 5_000,
        run: bench_cluster_table,
    },
    Case {
        name: "sim/scenario",
        unit: "end-to-end run",
        iterations: 2_000,
        run: bench_scenario,
    },
];

fn human(nanos: f64) -> String {
    if nanos < 1_000.0 {
        format!("{nanos:.0} ns")
    } else if nanos < 1_000_000.0 {
        format!("{:.2} us", nanos / 1_000.0)
    } else {
        format!("{:.2} ms", nanos / 1_000_000.0)
    }
}

fn main() {
    let filter: Option<String> = std::env::args().nth(1);
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    println!("profile: {profile}");
    if cfg!(debug_assertions) {
        println!("note: debug timings are not meaningful; use --release");
    }
    let head = ["case", "iterations", "per iteration", "one iteration is"];
    println!(
        "{:<22} {:>12} {:>14}  {}",
        head[0], head[1], head[2], head[3]
    );
    println!("{}", "-".repeat(76));
    for case in CASES {
        if let Some(f) = &filter {
            if !case.name.contains(f.as_str()) {
                continue;
            }
        }
        // One short warm-up pass, then the measured pass.
        black_box((case.run)(case.iterations / 20 + 1));
        let started = WallClock::now();
        black_box((case.run)(case.iterations));
        let elapsed = started.elapsed();
        let per = elapsed.as_nanos() as f64 / case.iterations as f64;
        println!(
            "{:<22} {:>12} {:>14}  {}",
            case.name,
            case.iterations,
            human(per),
            case.unit
        );
    }
}
