//! Random walks through the settlement engine.
//!
//! Many jobs are driven by random actions, valid or not, at random times.
//! After every step the engine's audit and the ledger's verification must
//! pass, and at the end every funded job must have reached a terminal state
//! on its own once the clock has run far enough, unless it is in dispute.

use orb_core::{sha256, AccountId, Amount, Duration, Instant, JobId, Ratio};
use orb_ledger::{Kind, Ledger};
use orb_settlement::{Engine, State, Terms};
use orb_test_support::{for_seeds, Rng};

struct World {
    ledger: Ledger,
    engine: Engine,
    customers: Vec<AccountId>,
    workers: Vec<AccountId>,
    jobs: Vec<JobId>,
    clock: u64,
}

fn world(rng: &mut Rng) -> World {
    let mut ledger = Ledger::new();
    let customers: Vec<AccountId> = (0..3)
        .map(|i| {
            ledger
                .open(Kind::Business, &format!("customer {i}"))
                .unwrap()
        })
        .collect();
    let workers: Vec<AccountId> = (0..3)
        .map(|i| ledger.open(Kind::Agent, &format!("worker {i}")).unwrap())
        .collect();
    for c in &customers {
        // Some customers are deliberately short of funds.
        let float = rng.cents(0, 6_000);
        if float.is_positive() {
            ledger
                .mint(Instant::from_secs(0), *c, float, "float")
                .unwrap();
        }
    }
    World {
        ledger,
        engine: Engine::new(),
        customers,
        workers,
        jobs: Vec::new(),
        clock: 0,
    }
}

fn step(w: &mut World, rng: &mut Rng) {
    w.clock += rng.range(0, 400);
    let at = Instant::from_secs(w.clock);
    let job = (!w.jobs.is_empty()).then(|| *rng.pick(&w.jobs));
    // Every action may fail; a failure must leave the books consistent.
    match (rng.below(9), job) {
        (0 | 1, _) | (_, None) => {
            let terms = Terms {
                price: rng.cents(1, 3_000),
                deadline: at.plus(Duration::from_secs(rng.range(0, 3_000))),
                review_window: Duration::from_secs(rng.range(1, 1_500)),
            };
            let customer = *rng.pick(&w.customers);
            let worker = *rng.pick(&w.workers);
            if let Ok(id) = w.engine.post(&mut w.ledger, customer, worker, terms) {
                w.jobs.push(id);
            }
        }
        (2, Some(id)) => {
            let _ = w.engine.fund(&mut w.ledger, at, id);
        }
        (3, Some(id)) => {
            let _ = w.engine.deliver(at, id, sha256(&id.raw().to_be_bytes()));
        }
        (4, Some(id)) => {
            let _ = w.engine.accept(&mut w.ledger, at, id);
        }
        (5, Some(id)) => {
            let _ = w.engine.dispute(at, id);
        }
        (6, Some(id)) => {
            let share = Ratio::new(rng.range(0, 7) as i128, 7).unwrap();
            let _ = w.engine.rule(&mut w.ledger, at, id, share);
        }
        (7, Some(id)) => {
            let _ = w.engine.cancel(id);
        }
        (_, Some(_)) => {
            w.engine.tick(&mut w.ledger, at).unwrap();
        }
    }
}

#[test]
fn the_books_stay_consistent_whatever_the_parties_do() {
    for_seeds(80, |seed, rng| {
        let mut w = world(rng);
        let supply = w.ledger.supply();
        for i in 0..300 {
            step(&mut w, rng);
            w.engine
                .audit(&w.ledger)
                .unwrap_or_else(|e| panic!("seed {seed}, step {i}: {e}"));
            assert_eq!(
                w.ledger.trial_balance(),
                Amount::ZERO,
                "seed {seed}, step {i}"
            );
            assert_eq!(
                w.ledger.supply(),
                supply,
                "seed {seed}: settlement created value"
            );
        }
        w.ledger.verify().unwrap();
    });
}

#[test]
fn every_undisputed_job_finishes_without_help() {
    for_seeds(80, |seed, rng| {
        let mut w = world(rng);
        for _ in 0..200 {
            step(&mut w, rng);
        }
        // Nobody acts any more; only time passes.
        let far = Instant::from_secs(w.clock + 10_000);
        w.engine.tick(&mut w.ledger, far).unwrap();
        for job in w.engine.jobs() {
            match job.state {
                State::Settled | State::Refunded | State::Cancelled => {}
                // Never funded: no money is at stake.
                State::Posted => {}
                // Waiting for a ruling is the one state time cannot resolve.
                State::Disputed => {}
                other => panic!("seed {seed}: {} is stuck in {}", job.id, other.name()),
            }
        }
        w.engine.audit(&w.ledger).unwrap();
    });
}

#[test]
fn parties_end_with_what_the_jobs_say() {
    for_seeds(80, |seed, rng| {
        let mut w = world(rng);
        let opening: Vec<Amount> = w
            .customers
            .iter()
            .chain(&w.workers)
            .map(|a| w.ledger.balance(*a).unwrap())
            .collect();
        for _ in 0..250 {
            step(&mut w, rng);
        }
        w.engine
            .tick(&mut w.ledger, Instant::from_secs(w.clock + 10_000))
            .unwrap();
        // Rebuild each balance from the job records alone.
        for (i, account) in w.customers.iter().chain(&w.workers).enumerate() {
            let mut expected = opening[i];
            for job in w.engine.jobs() {
                let funded = !matches!(job.state, State::Posted | State::Cancelled);
                if job.customer == *account && funded {
                    expected -= job.terms.price;
                    expected += job.returned_to_customer;
                }
                if job.worker == *account {
                    expected += job.paid_to_worker;
                }
            }
            assert_eq!(
                w.ledger.balance(*account).unwrap(),
                expected,
                "seed {seed}: {account}"
            );
        }
    });
}
