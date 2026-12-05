//! Usage-based payment streams.
//!
//! A payer locks a deposit; the payee earns a fixed rate for every billing
//! period that has *started*, up to the deposit. Either side can settle at
//! any time, and closing returns whatever was not earned.
//!
//! Billing by started periods is a deliberate choice and it has a price: a
//! resource released one second into a period is paid for the whole period.
//! `orb-sim` uses exactly this rule to show how cluster size changes the
//! billed time.

use crate::account::Kind;
use crate::journal::Ledger;
use orb_core::{AccountId, Amount, Duration, Instant, OrbError, Result, StreamId};
use std::collections::BTreeMap;

/// One open or closed stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    pub id: StreamId,
    pub payer: AccountId,
    pub payee: AccountId,
    /// Holds the deposit while the stream is open.
    pub escrow: AccountId,
    /// Earned by the payee per started period.
    pub rate: Amount,
    pub period: Duration,
    pub opened: Instant,
    pub deposit: Amount,
    /// Already paid out to the payee.
    pub settled: Amount,
    pub closed: Option<Instant>,
}

impl Stream {
    /// Periods billed up to `at` (or up to the close, if closed).
    pub fn periods_billed(&self, at: Instant) -> Result<u64> {
        let end = self.closed.map_or(at, |c| c.min(at));
        end.saturating_since(self.opened)
            .periods_started(self.period)
    }

    /// Total earned by the payee up to `at`, capped by the deposit.
    pub fn accrued(&self, at: Instant) -> Result<Amount> {
        let gross = self.rate.times(self.periods_billed(at)? as i128)?;
        Ok(gross.min(self.deposit))
    }

    /// Earned but not yet paid out.
    pub fn owed(&self, at: Instant) -> Result<Amount> {
        Ok(self.accrued(at)? - self.settled)
    }

    /// When the deposit will be exhausted if the stream is left running.
    pub fn runs_dry(&self) -> Result<Instant> {
        if self.rate.is_zero() {
            return Err(OrbError::DivisionByZero);
        }
        // Full periods the deposit pays for; the next one would not be covered.
        let covered = (self.deposit.micro() / self.rate.micro()) as u64;
        Ok(self
            .opened
            .plus(Duration::from_secs(covered * self.period.secs())))
    }
}

/// All streams, operating on a shared ledger.
#[derive(Debug, Clone, Default)]
pub struct StreamBook {
    streams: BTreeMap<StreamId, Stream>,
    next: u64,
}

impl StreamBook {
    pub fn new() -> StreamBook {
        StreamBook {
            streams: BTreeMap::new(),
            next: 1,
        }
    }

    pub fn get(&self, id: StreamId) -> Result<&Stream> {
        self.streams.get(&id).ok_or(OrbError::Unknown {
            kind: "stream",
            id: id.raw(),
        })
    }

    /// Opens a stream and moves the deposit into a fresh escrow account.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        &mut self,
        ledger: &mut Ledger,
        at: Instant,
        payer: AccountId,
        payee: AccountId,
        rate: Amount,
        period: Duration,
        deposit: Amount,
    ) -> Result<StreamId> {
        if !rate.is_positive() || period.is_zero() {
            return Err(OrbError::Invalid(
                "stream needs a positive rate and period".into(),
            ));
        }
        if deposit < rate {
            return Err(OrbError::Invalid(
                "deposit does not cover a single period".into(),
            ));
        }
        let id = StreamId(self.next);
        let escrow = ledger.open(Kind::Escrow, &format!("escrow for {id}"))?;
        ledger.transfer(at, payer, escrow, deposit, &format!("{id}: deposit"))?;
        self.next += 1;
        self.streams.insert(
            id,
            Stream {
                id,
                payer,
                payee,
                escrow,
                rate,
                period,
                opened: at,
                deposit,
                settled: Amount::ZERO,
                closed: None,
            },
        );
        Ok(id)
    }

    /// Pays the payee everything earned so far. Returns the amount paid.
    pub fn settle(&mut self, ledger: &mut Ledger, at: Instant, id: StreamId) -> Result<Amount> {
        let s = self.streams.get_mut(&id).ok_or(OrbError::Unknown {
            kind: "stream",
            id: id.raw(),
        })?;
        let owed = s.owed(at)?;
        if owed.is_positive() {
            ledger.transfer(at, s.escrow, s.payee, owed, &format!("{id}: usage"))?;
            s.settled += owed;
        }
        Ok(owed)
    }

    /// Settles, then returns the unearned deposit to the payer.
    /// Returns `(paid_to_payee_in_total, refunded)`.
    pub fn close(
        &mut self,
        ledger: &mut Ledger,
        at: Instant,
        id: StreamId,
    ) -> Result<(Amount, Amount)> {
        if let Some(closed) = self.get(id)?.closed {
            return Err(OrbError::InvalidState {
                expected: "open stream",
                found: format!("closed at {closed}"),
            });
        }
        self.settle(ledger, at, id)?;
        let s = self.streams.get_mut(&id).expect("looked up above");
        let refund = s.deposit - s.settled;
        if refund.is_positive() {
            ledger.transfer(at, s.escrow, s.payer, refund, &format!("{id}: refund"))?;
        }
        s.closed = Some(at);
        Ok((s.settled, refund))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: u64) -> Instant {
        Instant::from_secs(s)
    }

    fn setup() -> (Ledger, StreamBook, AccountId, AccountId) {
        let mut l = Ledger::new();
        let agent = l.open(Kind::Agent, "agent").unwrap();
        let host = l.open(Kind::Provider, "gpu host").unwrap();
        l.mint(t(0), agent, Amount::from_units(50), "issue")
            .unwrap();
        (l, StreamBook::new(), agent, host)
    }

    #[test]
    fn started_periods_are_billed_in_full() {
        let (mut l, mut book, agent, host) = setup();
        // Four GPUs at 0.80 per half hour each.
        let id = book
            .open(
                &mut l,
                t(0),
                agent,
                host,
                Amount::from_cents(320),
                Duration::from_minutes(30),
                Amount::from_units(20),
            )
            .unwrap();
        assert_eq!(book.get(id).unwrap().accrued(t(0)).unwrap(), Amount::ZERO);
        assert_eq!(
            book.get(id).unwrap().accrued(t(1)).unwrap(),
            Amount::from_cents(320)
        );
        assert_eq!(
            book.get(id).unwrap().accrued(t(1800)).unwrap(),
            Amount::from_cents(320)
        );
        assert_eq!(
            book.get(id).unwrap().accrued(t(1801)).unwrap(),
            Amount::from_cents(640)
        );
    }

    #[test]
    fn settle_then_close_conserves_the_deposit() {
        let (mut l, mut book, agent, host) = setup();
        let id = book
            .open(
                &mut l,
                t(0),
                agent,
                host,
                Amount::from_cents(320),
                Duration::from_minutes(30),
                Amount::from_units(20),
            )
            .unwrap();
        assert_eq!(l.balance(agent).unwrap(), Amount::from_units(30));
        assert_eq!(
            book.settle(&mut l, t(3000), id).unwrap(),
            Amount::from_cents(640)
        );
        assert_eq!(book.settle(&mut l, t(3000), id).unwrap(), Amount::ZERO);
        // 6750 s is 3.75 periods: four are billed, 12.80 in total.
        let (paid, refund) = book.close(&mut l, t(6750), id).unwrap();
        assert_eq!(paid, Amount::from_cents(1280));
        assert_eq!(refund, Amount::from_cents(720));
        assert_eq!(l.balance(host).unwrap(), Amount::from_cents(1280));
        assert_eq!(l.balance(agent).unwrap(), Amount::from_cents(3720));
        assert!(book.close(&mut l, t(6751), id).is_err());
        assert_eq!(l.trial_balance(), Amount::ZERO);
        l.verify().unwrap();
    }

    #[test]
    fn accrual_stops_at_the_deposit() {
        let (mut l, mut book, agent, host) = setup();
        let id = book
            .open(
                &mut l,
                t(0),
                agent,
                host,
                Amount::from_units(3),
                Duration::from_minutes(10),
                Amount::from_units(10),
            )
            .unwrap();
        let s = book.get(id).unwrap().clone();
        assert_eq!(s.accrued(t(100_000)).unwrap(), Amount::from_units(10));
        assert_eq!(s.runs_dry().unwrap(), t(1800));
        let (paid, refund) = book.close(&mut l, t(100_000), id).unwrap();
        assert_eq!((paid, refund), (Amount::from_units(10), Amount::ZERO));
    }

    #[test]
    fn a_stream_needs_funds() {
        let (mut l, mut book, agent, host) = setup();
        assert!(book
            .open(
                &mut l,
                t(0),
                agent,
                host,
                Amount::from_units(1),
                Duration::from_minutes(1),
                Amount::from_units(51)
            )
            .is_err());
        assert!(book
            .open(
                &mut l,
                t(0),
                agent,
                host,
                Amount::from_units(2),
                Duration::from_minutes(1),
                Amount::from_units(1)
            )
            .is_err());
    }
}
