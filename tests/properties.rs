//! Properties that must hold for any input, checked on generated inputs.
//!
//! Each test draws a few hundred cases from a seeded generator. The
//! assertions are the invariants listed in `docs/architecture.md`.

use orb_core::{AccountId, Amount, Instant, Ratio, Rounding};
use orb_ledger::{Kind, Ledger};
use orb_oracle::weighted_median;
use orb_reserve::{Ladder, Window};
use orb_settlement::{clear, Order, Side};
use orb_test_support::{for_seeds, Rng};

fn small_ratio(rng: &mut Rng) -> Ratio {
    Ratio::new(rng.range(0, 40) as i128 - 20, rng.range(1, 12) as i128).unwrap()
}

#[test]
fn ratio_arithmetic_obeys_the_field_laws() {
    for_seeds(300, |seed, rng| {
        let (a, b, c) = (small_ratio(rng), small_ratio(rng), small_ratio(rng));
        let add = |x: Ratio, y: Ratio| x.checked_add(y).unwrap();
        let mul = |x: Ratio, y: Ratio| x.checked_mul(y).unwrap();
        assert_eq!(add(a, b), add(b, a), "seed {seed}");
        assert_eq!(add(add(a, b), c), add(a, add(b, c)), "seed {seed}");
        assert_eq!(mul(a, b), mul(b, a), "seed {seed}");
        assert_eq!(mul(mul(a, b), c), mul(a, mul(b, c)), "seed {seed}");
        assert_eq!(mul(a, add(b, c)), add(mul(a, b), mul(a, c)), "seed {seed}");
        assert_eq!(a.checked_sub(a).unwrap(), Ratio::ZERO, "seed {seed}");
        if !a.is_zero() {
            assert_eq!(mul(a, a.recip().unwrap()), Ratio::ONE, "seed {seed}");
        }
    });
}

#[test]
fn rounding_modes_bracket_the_exact_value() {
    for_seeds(300, |seed, rng| {
        let amount = rng.micro(0, 10_000_000);
        let r = Ratio::new(rng.range(0, 1_000) as i128, rng.range(1, 1_000) as i128).unwrap();
        let floor = amount.mul_ratio(r, Rounding::Floor).unwrap();
        let ceil = amount.mul_ratio(r, Rounding::Ceil).unwrap();
        let even = amount.mul_ratio(r, Rounding::HalfEven).unwrap();
        assert!(floor <= even && even <= ceil, "seed {seed}");
        assert!((ceil - floor).micro() <= 1, "seed {seed}");
        let exact = Ratio::from_int(amount.micro()).checked_mul(r).unwrap();
        assert!(Ratio::from_int(floor.micro()) <= exact, "seed {seed}");
        assert!(Ratio::from_int(ceil.micro()) >= exact, "seed {seed}");
    });
}

#[test]
fn split_conserves_and_is_fair_to_a_micro_unit() {
    for_seeds(300, |seed, rng| {
        let amount = rng.micro(0, 5_000_000_000);
        let n = rng.range(1, 9) as usize;
        let mut weights: Vec<u64> = (0..n).map(|_| rng.range(0, 50)).collect();
        if weights.iter().all(|w| *w == 0) {
            weights[0] = 1;
        }
        let parts = amount.split(&weights).unwrap();
        assert_eq!(parts.iter().sum::<Amount>(), amount, "seed {seed}");
        let total: u64 = weights.iter().sum();
        for (part, weight) in parts.iter().zip(&weights) {
            let exact = Ratio::new(amount.micro() * *weight as i128, total as i128).unwrap();
            let low = exact.round(Rounding::Floor);
            assert!(
                part.micro() == low || part.micro() == low + 1,
                "seed {seed}: part {part} for weight {weight}"
            );
        }
    });
}

#[test]
fn the_ledger_conserves_value_under_random_traffic() {
    for_seeds(60, |seed, rng| {
        let mut ledger = Ledger::new();
        let kinds = [Kind::Human, Kind::Business, Kind::Agent, Kind::Provider];
        let accounts: Vec<AccountId> = (0..6)
            .map(|i| ledger.open(*rng.pick(&kinds), &format!("a{i}")).unwrap())
            .collect();
        let mut clock = 0u64;
        let mut issued = Amount::ZERO;
        let mut accepted = 0u32;
        for _ in 0..200 {
            clock += rng.range(0, 30);
            let at = Instant::from_secs(clock);
            let from = *rng.pick(&accounts);
            let to = *rng.pick(&accounts);
            let amount = rng.cents(1, 5_000);
            let before = ledger.head();
            let result = match rng.below(10) {
                0 | 1 => ledger.mint(at, to, amount, "mint").map(|s| {
                    issued += amount;
                    s
                }),
                2 => ledger.burn(at, from, amount, "burn").map(|s| {
                    issued -= amount;
                    s
                }),
                _ => ledger.transfer(at, from, to, amount, "pay"),
            };
            match result {
                Ok(_) => accepted += 1,
                Err(_) => assert_eq!(
                    ledger.head(),
                    before,
                    "seed {seed}: a refusal moved the head"
                ),
            }
            assert_eq!(ledger.trial_balance(), Amount::ZERO, "seed {seed}");
            assert_eq!(ledger.supply(), issued, "seed {seed}");
        }
        for id in &accounts {
            assert!(!ledger.balance(*id).unwrap().is_negative(), "seed {seed}");
        }
        assert_eq!(ledger.journal().len() as u32, accepted, "seed {seed}");
        ledger.verify().unwrap();
    });
}

#[test]
fn any_single_altered_posting_is_detected() {
    for_seeds(40, |seed, rng| {
        let mut ledger = Ledger::new();
        let a = ledger.open(Kind::Human, "a").unwrap();
        let b = ledger.open(Kind::Business, "b").unwrap();
        ledger
            .mint(Instant::from_secs(0), a, Amount::from_units(1_000), "mint")
            .unwrap();
        for i in 1..=20u64 {
            let (from, to) = if rng.chance(1, 2) { (a, b) } else { (b, a) };
            let _ = ledger.transfer(Instant::from_secs(i), from, to, rng.cents(1, 900), "pay");
        }
        ledger.verify().unwrap();
        let victim = rng.below(ledger.journal().len() as u64) as usize;
        let entry = ledger.entry_mut_for_audit_tests(victim).unwrap();
        let which = rng.below(entry.postings.len() as u64) as usize;
        entry.postings[which].delta += Amount::from_micro(1);
        assert!(
            ledger.verify().is_err(),
            "seed {seed}: entry {victim} altered unnoticed"
        );
    });
}

fn random_orders(rng: &mut Rng) -> Vec<Order> {
    let n = rng.range(0, 14);
    (0..n)
        .map(|i| Order {
            account: AccountId(i),
            side: if rng.chance(1, 2) {
                Side::Buy
            } else {
                Side::Sell
            },
            quantity: rng.range(1, 40),
            limit: rng.cents(100, 220),
        })
        .collect()
}

#[test]
fn batch_clearing_is_balanced_and_respects_limits() {
    for_seeds(400, |seed, rng| {
        let orders = random_orders(rng);
        let c = clear(&orders).unwrap();
        let side_sum = |side: Side| -> (u64, Amount) {
            c.fills
                .iter()
                .filter(|f| f.side == side)
                .fold((0, Amount::ZERO), |(q, v), f| (q + f.quantity, v + f.value))
        };
        let (bought, paid) = side_sum(Side::Buy);
        let (sold, received) = side_sum(Side::Sell);
        assert_eq!(bought, sold, "seed {seed}");
        assert_eq!(bought, c.volume, "seed {seed}");
        assert_eq!(paid, received, "seed {seed}");
        let Some(price) = c.price else {
            assert_eq!(c.volume, 0, "seed {seed}");
            return;
        };
        for f in &c.fills {
            let o = orders.iter().find(|o| o.account == f.account).unwrap();
            assert!(f.quantity <= o.quantity, "seed {seed}");
            assert_eq!(
                f.value,
                price.times(f.quantity as i128).unwrap(),
                "seed {seed}"
            );
            match f.side {
                Side::Buy => assert!(price <= o.limit, "seed {seed}"),
                Side::Sell => assert!(price >= o.limit, "seed {seed}"),
            }
        }
        // No trade was left on the table: an unfilled buyer and an unfilled
        // seller who would both accept the price cannot coexist.
        assert!(
            c.unfilled_demand == 0 || c.unfilled_supply == 0,
            "seed {seed}"
        );
    });
}

fn random_ladder(rng: &mut Rng) -> Ladder {
    let mut ladder = Ladder::new();
    for tier in 0..rng.range(1, 4) as u8 {
        let discount = Ratio::from_bps(rng.range(0, 2_500) as i64 * tier.min(1) as i64);
        ladder
            .add(
                &format!("tier {tier}"),
                tier,
                rng.cents(0, 50_000),
                discount,
            )
            .unwrap();
    }
    ladder
}

#[test]
fn a_ladder_draw_accounts_for_every_unit() {
    for_seeds(300, |seed, rng| {
        let mut ladder = random_ladder(rng);
        let face_before = ladder.face();
        let value_before = ladder.liquidation_value().unwrap();
        let amount = rng.cents(0, 120_000);
        let draw = ladder.draw(amount).unwrap();
        assert_eq!(draw.raised + draw.shortfall, amount, "seed {seed}");
        assert!(draw.raised <= value_before, "seed {seed}");
        assert!(draw.face_sold() >= draw.raised, "seed {seed}");
        assert_eq!(ladder.face(), face_before - draw.face_sold(), "seed {seed}");
        if !draw.shortfall.is_zero() {
            assert_eq!(
                ladder.face(),
                Amount::ZERO,
                "seed {seed}: shortfall with assets left"
            );
        }
        let tiers: Vec<u8> = draw.sales.iter().map(|s| s.tier).collect();
        assert!(
            tiers.windows(2).all(|w| w[0] <= w[1]),
            "seed {seed}: sold out of order"
        );
    });
}

#[test]
fn a_redemption_window_treats_holders_alike() {
    for_seeds(300, |seed, rng| {
        let mut ladder = random_ladder(rng);
        let available = ladder.liquidation_value().unwrap();
        let fee = Ratio::from_bps(rng.range(0, 300) as i64);
        let mut window = Window::new(fee).unwrap();
        let holders = rng.range(1, 8);
        for h in 0..holders {
            window.submit(AccountId(h), rng.cents(1, 40_000)).unwrap();
        }
        let closed = window.close(&mut ladder).unwrap();
        assert!(closed.total_paid() <= available, "seed {seed}");
        for o in &closed.outcomes {
            assert_eq!(o.paid + o.fee + o.deferred, o.requested, "seed {seed}");
            assert!(
                !o.deferred.is_negative() && !o.fee.is_negative(),
                "seed {seed}"
            );
            // Each holder's redeemed share is the common fill, to a micro-unit.
            let exact = Ratio::from_int(o.requested.micro())
                .checked_mul(closed.fill)
                .unwrap();
            assert_eq!(
                o.redeemed.micro(),
                exact.round(Rounding::Floor),
                "seed {seed}"
            );
        }
        if closed.fill == Ratio::ONE {
            assert!(
                closed.outcomes.iter().all(|o| o.deferred.is_zero()),
                "seed {seed}"
            );
        }
    });
}

#[test]
fn the_weighted_median_lies_among_the_majority() {
    for_seeds(300, |seed, rng| {
        // Honest reports in 150..=170 with total weight W; hostile reports
        // anywhere with total weight strictly less than W.
        let honest: Vec<(Amount, u64)> = (0..rng.range(1, 6))
            .map(|_| (rng.cents(150, 170), rng.range(1, 20)))
            .collect();
        let honest_weight: u64 = honest.iter().map(|(_, w)| *w).sum();
        let mut all = honest.clone();
        let mut budget = honest_weight - 1;
        while budget > 0 {
            let w = rng.range(1, budget);
            all.push((rng.cents(1, 100_000), w));
            budget -= w;
        }
        let m = weighted_median(&all).unwrap();
        assert!(
            m >= Amount::from_cents(150) && m <= Amount::from_cents(170),
            "seed {seed}: median {m}"
        );
    });
}
