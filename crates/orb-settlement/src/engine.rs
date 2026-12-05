//! The settlement engine.
//!
//! Invariant: for every job, `escrow balance + paid_to_worker +
//! returned_to_customer` equals the price from the moment it is funded, and
//! the escrow balance is zero in every terminal state.

use crate::job::{Job, State, Terms};
use orb_core::{AccountId, Amount, Digest, Instant, JobId, OrbError, Ratio, Result, Rounding};
use orb_ledger::{Kind, Ledger};
use std::collections::BTreeMap;

/// What [`Engine::tick`] did on its own initiative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The review window passed in silence; the worker was paid.
    AutoAccepted { job: JobId, paid: Amount },
    /// The deadline passed with no delivery; the customer was refunded.
    Refunded { job: JobId, returned: Amount },
}

/// All jobs.
#[derive(Debug, Clone, Default)]
pub struct Engine {
    jobs: BTreeMap<JobId, Job>,
    next: u64,
}

impl Engine {
    pub fn new() -> Engine {
        Engine {
            jobs: BTreeMap::new(),
            next: 1,
        }
    }

    pub fn job(&self, id: JobId) -> Result<&Job> {
        self.jobs.get(&id).ok_or(OrbError::Unknown {
            kind: "job",
            id: id.raw(),
        })
    }

    fn job_mut(&mut self, id: JobId) -> Result<&mut Job> {
        self.jobs.get_mut(&id).ok_or(OrbError::Unknown {
            kind: "job",
            id: id.raw(),
        })
    }

    pub fn jobs(&self) -> impl Iterator<Item = &Job> {
        self.jobs.values()
    }

    /// Records the terms and opens the job's escrow account.
    pub fn post(
        &mut self,
        ledger: &mut Ledger,
        customer: AccountId,
        worker: AccountId,
        terms: Terms,
    ) -> Result<JobId> {
        terms.validate()?;
        if customer == worker {
            return Err(OrbError::Invalid("customer and worker are the same".into()));
        }
        ledger.account(customer)?;
        ledger.account(worker)?;
        let id = JobId(self.next);
        let escrow = ledger.open(Kind::Escrow, &format!("escrow for {id}"))?;
        self.next += 1;
        self.jobs.insert(
            id,
            Job {
                id,
                customer,
                worker,
                escrow,
                terms,
                state: State::Posted,
                delivered_at: None,
                deliverable: None,
                paid_to_worker: Amount::ZERO,
                returned_to_customer: Amount::ZERO,
            },
        );
        Ok(id)
    }

    /// Withdraws a job that has not been funded.
    pub fn cancel(&mut self, id: JobId) -> Result<()> {
        let job = self.job_mut(id)?;
        job.expect(State::Posted)?;
        job.state = State::Cancelled;
        Ok(())
    }

    /// Moves the price from the customer into escrow.
    pub fn fund(&mut self, ledger: &mut Ledger, at: Instant, id: JobId) -> Result<()> {
        let job = self.job_mut(id)?;
        job.expect(State::Posted)?;
        if at > job.terms.deadline {
            return Err(OrbError::Invalid("deadline has already passed".into()));
        }
        ledger.transfer(
            at,
            job.customer,
            job.escrow,
            job.terms.price,
            &format!("{id}: fund"),
        )?;
        job.state = State::Funded;
        Ok(())
    }

    /// Records a delivery. A delivery after the deadline is refused; the job
    /// stays funded and will be refunded by the next [`Engine::tick`].
    pub fn deliver(&mut self, at: Instant, id: JobId, deliverable: Digest) -> Result<()> {
        let job = self.job_mut(id)?;
        job.expect(State::Funded)?;
        if at > job.terms.deadline {
            return Err(OrbError::Invalid(format!(
                "delivery at {at} is after the deadline {}",
                job.terms.deadline
            )));
        }
        job.delivered_at = Some(at);
        job.deliverable = Some(deliverable);
        job.state = State::Delivered;
        Ok(())
    }

    fn pay_out(
        ledger: &mut Ledger,
        at: Instant,
        job: &mut Job,
        to_worker: Amount,
        memo: &str,
    ) -> Result<()> {
        let to_customer = job.terms.price - to_worker;
        if to_worker.is_positive() {
            ledger.transfer(
                at,
                job.escrow,
                job.worker,
                to_worker,
                &format!("{}: {memo}", job.id),
            )?;
        }
        if to_customer.is_positive() {
            ledger.transfer(
                at,
                job.escrow,
                job.customer,
                to_customer,
                &format!("{}: {memo}, returned", job.id),
            )?;
        }
        job.paid_to_worker = to_worker;
        job.returned_to_customer = to_customer;
        Ok(())
    }

    /// The customer accepts the result; the worker is paid in full.
    pub fn accept(&mut self, ledger: &mut Ledger, at: Instant, id: JobId) -> Result<Amount> {
        let job = self.job_mut(id)?;
        job.expect(State::Delivered)?;
        let price = job.terms.price;
        Self::pay_out(ledger, at, job, price, "accepted")?;
        job.state = State::Settled;
        Ok(price)
    }

    /// The customer contests the result. Only possible inside the review window.
    pub fn dispute(&mut self, at: Instant, id: JobId) -> Result<()> {
        let job = self.job_mut(id)?;
        job.expect(State::Delivered)?;
        let ends = job
            .review_ends()
            .expect("delivered jobs have a delivery time");
        if at >= ends {
            return Err(OrbError::Invalid(format!("review window closed at {ends}")));
        }
        job.state = State::Disputed;
        Ok(())
    }

    /// Applies a ruling: `worker_share` of the price goes to the worker
    /// (rounded down to a micro-unit), the remainder back to the customer.
    pub fn rule(
        &mut self,
        ledger: &mut Ledger,
        at: Instant,
        id: JobId,
        worker_share: Ratio,
    ) -> Result<(Amount, Amount)> {
        if worker_share.is_negative() || worker_share > Ratio::ONE {
            return Err(OrbError::Invalid("share must lie in [0, 1]".into()));
        }
        let job = self.job_mut(id)?;
        job.expect(State::Disputed)?;
        let to_worker = job.terms.price.mul_ratio(worker_share, Rounding::Floor)?;
        Self::pay_out(ledger, at, job, to_worker, "ruling")?;
        job.state = State::Settled;
        Ok((job.paid_to_worker, job.returned_to_customer))
    }

    /// Applies every timeout that is due at `at`, in job order.
    pub fn tick(&mut self, ledger: &mut Ledger, at: Instant) -> Result<Vec<Event>> {
        let mut events = Vec::new();
        for job in self.jobs.values_mut() {
            match job.state {
                State::Delivered => {
                    let ends = job
                        .review_ends()
                        .expect("delivered jobs have a delivery time");
                    if at >= ends {
                        let price = job.terms.price;
                        Self::pay_out(ledger, at, job, price, "accepted by silence")?;
                        job.state = State::Settled;
                        events.push(Event::AutoAccepted {
                            job: job.id,
                            paid: price,
                        });
                    }
                }
                State::Funded => {
                    if at > job.terms.deadline {
                        Self::pay_out(ledger, at, job, Amount::ZERO, "deadline missed")?;
                        job.state = State::Refunded;
                        events.push(Event::Refunded {
                            job: job.id,
                            returned: job.terms.price,
                        });
                    }
                }
                _ => {}
            }
        }
        Ok(events)
    }

    /// Checks the escrow invariant for every job.
    pub fn audit(&self, ledger: &Ledger) -> Result<()> {
        for job in self.jobs.values() {
            let held = ledger.balance(job.escrow)?;
            let expected = match job.state {
                State::Posted | State::Cancelled => Amount::ZERO,
                State::Funded | State::Delivered | State::Disputed => job.terms.price,
                State::Settled | State::Refunded => Amount::ZERO,
            };
            if held != expected {
                return Err(OrbError::Corrupt(format!(
                    "{} is {} but its escrow holds {held}, expected {expected}",
                    job.id,
                    job.state.name()
                )));
            }
            if job.state.is_terminal()
                && job.state != State::Cancelled
                && job.paid_to_worker + job.returned_to_customer != job.terms.price
            {
                return Err(OrbError::Corrupt(format!(
                    "{} did not pay out its price",
                    job.id
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orb_core::{sha256, Duration};

    fn t(s: u64) -> Instant {
        Instant::from_secs(s)
    }

    struct World {
        ledger: Ledger,
        engine: Engine,
        customer: AccountId,
        worker: AccountId,
        job: JobId,
    }

    fn world() -> World {
        let mut ledger = Ledger::new();
        let customer = ledger.open(Kind::Business, "customer").unwrap();
        let worker = ledger.open(Kind::Agent, "agent").unwrap();
        ledger
            .mint(t(0), customer, Amount::from_units(100), "issue")
            .unwrap();
        let mut engine = Engine::new();
        let terms = Terms {
            price: Amount::from_units(18),
            deadline: t(7200),
            review_window: Duration::from_minutes(30),
        };
        let job = engine.post(&mut ledger, customer, worker, terms).unwrap();
        World {
            ledger,
            engine,
            customer,
            worker,
            job,
        }
    }

    #[test]
    fn happy_path() {
        let mut w = world();
        w.engine.fund(&mut w.ledger, t(10), w.job).unwrap();
        assert_eq!(
            w.ledger.balance(w.customer).unwrap(),
            Amount::from_units(82)
        );
        w.engine.deliver(t(6000), w.job, sha256(b"report")).unwrap();
        w.engine.audit(&w.ledger).unwrap();
        w.engine.accept(&mut w.ledger, t(6100), w.job).unwrap();
        assert_eq!(w.ledger.balance(w.worker).unwrap(), Amount::from_units(18));
        assert_eq!(w.engine.job(w.job).unwrap().state, State::Settled);
        w.engine.audit(&w.ledger).unwrap();
        w.ledger.verify().unwrap();
    }

    #[test]
    fn silence_is_acceptance() {
        let mut w = world();
        w.engine.fund(&mut w.ledger, t(10), w.job).unwrap();
        w.engine.deliver(t(6000), w.job, sha256(b"report")).unwrap();
        assert!(w.engine.tick(&mut w.ledger, t(7799)).unwrap().is_empty());
        let events = w.engine.tick(&mut w.ledger, t(7800)).unwrap();
        assert_eq!(
            events,
            vec![Event::AutoAccepted {
                job: w.job,
                paid: Amount::from_units(18)
            }]
        );
        assert_eq!(w.ledger.balance(w.worker).unwrap(), Amount::from_units(18));
    }

    #[test]
    fn the_answer_that_never_arrived() {
        let mut w = world();
        w.engine.fund(&mut w.ledger, t(10), w.job).unwrap();
        assert!(w.engine.tick(&mut w.ledger, t(7200)).unwrap().is_empty());
        assert!(w.engine.deliver(t(7201), w.job, sha256(b"late")).is_err());
        let events = w.engine.tick(&mut w.ledger, t(7201)).unwrap();
        assert_eq!(
            events,
            vec![Event::Refunded {
                job: w.job,
                returned: Amount::from_units(18)
            }]
        );
        assert_eq!(
            w.ledger.balance(w.customer).unwrap(),
            Amount::from_units(100)
        );
        assert_eq!(w.ledger.balance(w.worker).unwrap(), Amount::ZERO);
        w.engine.audit(&w.ledger).unwrap();
    }

    #[test]
    fn a_ruling_splits_the_escrow_exactly() {
        let mut w = world();
        w.engine.fund(&mut w.ledger, t(10), w.job).unwrap();
        w.engine
            .deliver(t(6000), w.job, sha256(b"partial"))
            .unwrap();
        w.engine.dispute(t(6500), w.job).unwrap();
        // Disputed jobs are not auto-accepted.
        assert!(w.engine.tick(&mut w.ledger, t(90_000)).unwrap().is_empty());
        let (worker, customer) = w
            .engine
            .rule(&mut w.ledger, t(90_000), w.job, Ratio::new(1, 3).unwrap())
            .unwrap();
        assert_eq!(worker, Amount::from_units(6));
        assert_eq!(customer, Amount::from_units(12));
        assert_eq!(worker + customer, Amount::from_units(18));
        w.engine.audit(&w.ledger).unwrap();
        assert_eq!(w.ledger.trial_balance(), Amount::ZERO);
    }

    #[test]
    fn disputes_must_be_timely() {
        let mut w = world();
        w.engine.fund(&mut w.ledger, t(10), w.job).unwrap();
        w.engine.deliver(t(6000), w.job, sha256(b"report")).unwrap();
        assert!(w.engine.dispute(t(7800), w.job).is_err());
        assert!(w.engine.dispute(t(7799), w.job).is_ok());
    }

    #[test]
    fn wrong_order_is_refused() {
        let mut w = world();
        assert!(w.engine.deliver(t(1), w.job, sha256(b"x")).is_err());
        assert!(w.engine.accept(&mut w.ledger, t(1), w.job).is_err());
        w.engine.cancel(w.job).unwrap();
        assert!(w.engine.fund(&mut w.ledger, t(2), w.job).is_err());
        assert!(w.engine.job(JobId(99)).is_err());
    }
}
