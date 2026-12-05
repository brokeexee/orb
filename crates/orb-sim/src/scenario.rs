//! One research job, end to end.
//!
//! The scenario follows an autonomous research company through a single
//! commission:
//!
//! 1. An energy producer and a GPU operator register commitments; a verifier
//!    confirms them.
//! 2. The issuer puts units into circulation, inside both issuance limits.
//! 3. A customer posts a job and funds its escrow.
//! 4. The agent rents a group of GPUs through a usage stream, pays for the
//!    electricity it drew according to a meter series, and pays a human
//!    reviewer.
//! 5. The agent delivers. The customer says nothing, and the review window
//!    settles the job.
//!
//! At the end every invariant is checked: the journal verifies, balances sum
//! to zero, escrows are empty, supply on the ledger equals supply on the
//! issuer's book and stays inside the limits.

use crate::cluster::{Contract, Row};
use orb_basket::{Basket, Component, Prices};
use orb_core::{
    AccountId, Amount, Digest, Duration, Hasher, Instant, MeterId, OrbError, Ratio, Resource,
    Result, Rounding,
};
use orb_ledger::{Kind, Ledger, SpendPolicy, StreamBook};
use orb_meter::Series;
use orb_reserve::{Book, Headroom, Policy};
use orb_settlement::{Engine, Event, State, Terms};

/// Energy is registered in lots of 100 Wh so that 2.7 kWh is a whole number.
const ENERGY_LOT_WH: u64 = 100;

/// One participant's position at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Position {
    pub label: String,
    pub kind: Kind,
    pub opening: Amount,
    pub closing: Amount,
}

impl Position {
    pub fn change(&self) -> Amount {
        self.closing - self.opening
    }
}

/// Everything the run produced.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub contract: Contract,
    /// The closed-form figures for the chosen group size.
    pub row: Row,
    /// What happened, in order, as `(time, text)`.
    pub log: Vec<(Instant, String)>,
    pub positions: Vec<Position>,
    /// The agent's change in balance over the run.
    pub agent_net: Amount,
    /// Cost of the job's inputs at list prices, without billing overhead.
    pub input_cost: Amount,
    pub supply: Amount,
    pub headroom: Headroom,
    pub journal_entries: usize,
    pub journal_head: Digest,
    pub meter_commitment: Digest,
}

struct Cast {
    customer: AccountId,
    agent: AccountId,
    energy: AccountId,
    compute: AccountId,
    reviewer: AccountId,
}

/// Runs the reference contract with a group of `gpus`.
pub fn run(gpus: u32) -> Result<Outcome> {
    run_with(Contract::reference(), gpus)
}

/// Runs any contract with a group of `gpus`.
pub fn run_with(contract: Contract, gpus: u32) -> Result<Outcome> {
    let row = contract.row(gpus)?;
    let mut log: Vec<(Instant, String)> = Vec::new();
    let mut ledger = Ledger::new();
    let mut streams = StreamBook::new();
    let mut engine = Engine::new();

    let cast = Cast {
        customer: ledger.open(Kind::Business, "research customer")?,
        agent: ledger.open(Kind::Agent, "autonomous research company")?,
        energy: ledger.open(Kind::Provider, "energy producer")?,
        compute: ledger.open(Kind::Provider, "GPU operator")?,
        reviewer: ledger.open(Kind::Human, "human reviewer")?,
    };

    // ---- 1. commitments -------------------------------------------------
    let opening = contract
        .start
        .since(Instant::from_secs(0))?
        .secs()
        .checked_sub(3600)
        .map(Instant::from_secs)
        .ok_or_else(|| OrbError::Invalid("contract starts too early in the day".into()))?;
    let horizon = contract.start.plus(Duration::from_hours(24 * 30));
    let mut book = Book::new(Policy::new(
        Ratio::from_percent(25),
        Ratio::from_percent(60),
    )?);

    let lot_value = contract
        .tariff_per_kwh
        .mul_ratio(Ratio::new(ENERGY_LOT_WH as i128, 1000)?, Rounding::HalfEven)?;
    let energy_cmt = book.register(
        cast.energy,
        Resource::Energy,
        20_000,
        lot_value,
        Ratio::from_percent(10),
        horizon,
    )?;
    let period_rate = contract.rate_per_period()?;
    let compute_cmt = book.register(
        cast.compute,
        Resource::Compute,
        800,
        period_rate,
        Ratio::from_percent(20),
        horizon,
    )?;
    book.verify(energy_cmt, opening)?;
    book.verify(compute_cmt, opening)?;
    log.push((
        opening,
        format!(
            "commitments verified: energy {} and compute {} of collateral",
            book.commitment(energy_cmt)?.collateral_value()?,
            book.commitment(compute_cmt)?.collateral_value()?
        ),
    ));

    // ---- 2. issuance ----------------------------------------------------
    book.add_liquid(Amount::from_units(60))?;
    // Working balances. The reference contract fits in 100 and 30; a larger
    // contract gets what it needs, and issuance refuses it if that is too much.
    let group_rate = period_rate.times(gpus as i128)?;
    let deposit = group_rate.times(row.periods as i128 + 1)?;
    let agent_outlay = deposit + contract.review_fee + row.energy;
    let customer_float = Amount::from_units(100).max(contract.price);
    let agent_float = Amount::from_units(30).max(agent_outlay);
    for (to, amount, who) in [
        (cast.customer, customer_float, "customer"),
        (cast.agent, agent_float, "agent"),
    ] {
        book.issue(amount)?;
        ledger.mint(opening, to, amount, &format!("issue to {who}"))?;
    }
    let h = book.headroom()?;
    log.push((
        opening,
        format!(
            "issued {}; collateral limit {}, liquidity limit {}, {} binds",
            book.supply(),
            h.collateral_limit,
            h.liquidity_limit,
            if h.collateral_binds {
                "collateral"
            } else {
                "liquidity"
            }
        ),
    ));

    // The agent's account is programmable: a cap per payment and a daily budget.
    ledger.set_policy(
        cast.agent,
        SpendPolicy::new()
            .per_payment(Amount::from_units(26).max(deposit))
            .budget(agent_float, Duration::from_hours(24)),
    )?;

    // ---- 3. the commission ----------------------------------------------
    let posted = opening.plus(Duration::from_minutes(30));
    let deadline = contract.start.plus(contract.review_after);
    let review_window = Duration::from_minutes(30);
    let job = engine.post(
        &mut ledger,
        cast.customer,
        cast.agent,
        Terms {
            price: contract.price,
            deadline,
            review_window,
        },
    )?;
    engine.fund(&mut ledger, posted, job)?;
    log.push((
        posted,
        format!("{job} funded: {} in escrow, due {deadline}", contract.price),
    ));

    // ---- 4. the work ----------------------------------------------------
    let stream = streams.open(
        &mut ledger,
        contract.start,
        cast.agent,
        cast.compute,
        group_rate,
        contract.period,
        deposit,
    )?;
    log.push((
        contract.start,
        format!(
            "{stream} opened: {gpus} GPUs at {group_rate} per {} min, deposit {deposit}",
            contract.period.secs() / 60
        ),
    ));

    let released = contract.start.plus(Duration::from_secs(
        row.ready_after.round(Rounding::Ceil) as u64
    ));
    let (rent, refund) = streams.close(&mut ledger, released, stream)?;
    book.deliver(compute_cmt, row.gpu_periods)?;
    log.push((
        released,
        format!(
            "{stream} closed: {} periods billed, rent {rent}, {refund} returned",
            row.periods
        ),
    ));

    // The energy meter: one reading at the start, one at release.
    let watt_hours = contract.active_gpu_hours as u64 * contract.watts_per_gpu as u64;
    let mut meter = Series::new(MeterId(1));
    meter.push(contract.start, 0)?;
    meter.push(released, watt_hours)?;
    let kwh = Ratio::new(meter.total() as i128, 1000)?;
    let energy_due = contract.tariff_per_kwh.mul_ratio(kwh, Rounding::HalfEven)?;
    ledger.transfer(
        released,
        cast.agent,
        cast.energy,
        energy_due,
        "energy by meter",
    )?;
    book.deliver(energy_cmt, meter.total().div_ceil(ENERGY_LOT_WH))?;
    let meter_commitment = meter.commit();
    log.push((
        released,
        format!(
            "meter {} read {} Wh, charge {energy_due}, series {}",
            meter.meter(),
            meter.total(),
            meter_commitment.short()
        ),
    ));

    ledger.transfer(
        released,
        cast.agent,
        cast.reviewer,
        contract.review_fee,
        "review",
    )?;
    log.push((released, format!("reviewer paid {}", contract.review_fee)));

    // ---- 5. delivery and settlement -------------------------------------
    let mut h = Hasher::new();
    h.update(b"orb/sim/deliverable/v1");
    h.u64(job.raw());
    h.update(meter_commitment.as_bytes());
    let deliverable = h.finish();
    engine.deliver(released, job, deliverable)?;
    log.push((
        released,
        format!("{job} delivered, result {}", deliverable.short()),
    ));

    let closes = released.plus(review_window);
    for event in engine.tick(&mut ledger, closes)? {
        match event {
            Event::AutoAccepted { job, paid } => {
                log.push((
                    closes,
                    format!("{job} accepted by silence, {paid} to the agent"),
                ));
            }
            Event::Refunded { job, returned } => {
                log.push((
                    closes,
                    format!("{job} refunded, {returned} to the customer"),
                ));
            }
        }
    }
    if engine.job(job)?.state != State::Settled {
        return Err(OrbError::InvalidState {
            expected: "settled",
            found: engine.job(job)?.state.name().to_string(),
        });
    }

    // ---- audit ------------------------------------------------------------
    ledger.verify()?;
    engine.audit(&ledger)?;
    if !ledger.trial_balance().is_zero() {
        return Err(OrbError::Corrupt("balances do not sum to zero".into()));
    }
    if ledger.supply() != book.supply() {
        return Err(OrbError::Corrupt(format!(
            "ledger supply {} differs from book supply {}",
            ledger.supply(),
            book.supply()
        )));
    }
    let headroom = book.headroom()?;
    if headroom.available.is_negative() {
        return Err(OrbError::LimitExceeded("supply is over its limit".into()));
    }

    let opening_of = |id: AccountId| -> Amount {
        if id == cast.customer {
            customer_float
        } else if id == cast.agent {
            agent_float
        } else {
            Amount::ZERO
        }
    };
    let mut positions = Vec::new();
    for id in [
        cast.customer,
        cast.agent,
        cast.compute,
        cast.energy,
        cast.reviewer,
    ] {
        let a = ledger.account(id)?;
        positions.push(Position {
            label: a.label.clone(),
            kind: a.kind,
            opening: opening_of(id),
            closing: a.balance,
        });
    }
    let agent_net = ledger.balance(cast.agent)? - agent_float;

    Ok(Outcome {
        contract,
        row,
        log,
        positions,
        agent_net,
        input_cost: input_basket_cost(&contract)?,
        supply: ledger.supply(),
        headroom,
        journal_entries: ledger.journal().len(),
        journal_head: ledger.head(),
        meter_commitment,
    })
}

/// Prices the job's inputs as a basket: the electricity actually drawn, the
/// active GPU-hours and one review.
pub fn input_basket_cost(contract: &Contract) -> Result<Amount> {
    let kwh = Ratio::new(
        contract.active_gpu_hours as i128 * contract.watts_per_gpu as i128,
        1000,
    )?;
    let basket = Basket::new(vec![
        Component {
            resource: Resource::Energy,
            quantity: kwh,
        },
        Component {
            resource: Resource::Compute,
            quantity: Ratio::from_int(contract.active_gpu_hours as i128),
        },
        Component {
            resource: Resource::Work,
            quantity: Ratio::ONE,
        },
    ])?;
    let prices = Prices::new()
        .with(Resource::Energy, contract.tariff_per_kwh)?
        .with(Resource::Compute, contract.rate_per_gpu_hour)?
        .with(Resource::Work, contract.review_fee)?;
    basket.cost(&prices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ledger_agrees_with_the_closed_form() {
        for gpus in crate::cluster::REFERENCE_GROUPS {
            let out = run(gpus).unwrap();
            assert_eq!(out.agent_net, out.row.net, "{gpus} GPUs");
        }
    }

    #[test]
    fn money_only_changes_hands() {
        let out = run(6).unwrap();
        let total: Amount = out.positions.iter().map(|p| p.change()).sum();
        assert_eq!(total, Amount::ZERO);
        assert_eq!(out.supply, Amount::from_units(130));
        let customer = &out.positions[0];
        assert_eq!(customer.change(), -Amount::from_units(18));
    }

    #[test]
    fn inputs_cost_thirteen_fourteen() {
        let out = run(4).unwrap();
        assert_eq!(out.input_cost, Amount::from_cents(1314));
        assert_eq!(out.contract.price - out.input_cost, Amount::from_cents(486));
    }

    #[test]
    fn runs_are_reproducible() {
        let a = run(5).unwrap();
        let b = run(5).unwrap();
        assert_eq!(a.journal_head, b.journal_head);
        assert_eq!(a.log, b.log);
        assert_ne!(a.journal_head, run(6).unwrap().journal_head);
    }

    #[test]
    fn issuance_stays_inside_both_limits() {
        let out = run(8).unwrap();
        assert!(out.supply <= out.headroom.collateral_limit);
        assert!(out.supply <= out.headroom.liquidity_limit);
        assert!(!out.headroom.collateral_binds);
    }
}
