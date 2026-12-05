//! The journal: balanced entries in a hash chain.

use crate::account::{Account, Kind};
use crate::policy::SpendPolicy;
use orb_core::{AccountId, Amount, Digest, Hasher, Instant, OrbError, Result};
use std::collections::BTreeMap;

/// One side of an entry: a signed change to one account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Posting {
    pub account: AccountId,
    /// Positive credits the account, negative debits it.
    pub delta: Amount,
}

/// A committed journal entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub seq: u64,
    pub at: Instant,
    pub memo: String,
    pub postings: Vec<Posting>,
    /// Digest of the previous entry, or [`Digest::GENESIS`] for the first.
    pub prev: Digest,
    pub digest: Digest,
}

impl Entry {
    /// The digest this entry should carry given its contents and `prev`.
    pub fn compute_digest(
        seq: u64,
        at: Instant,
        memo: &str,
        postings: &[Posting],
        prev: &Digest,
    ) -> Digest {
        let mut h = Hasher::new();
        h.update(b"orb/journal/v1");
        h.update(prev.as_bytes());
        h.u64(seq);
        h.u64(at.secs());
        h.field(memo.as_bytes());
        h.u64(postings.len() as u64);
        for p in postings {
            h.u64(p.account.raw());
            h.i128(p.delta.micro());
        }
        h.finish()
    }

    /// Sum of the positive postings: the amount the entry moves.
    pub fn volume(&self) -> Amount {
        self.postings
            .iter()
            .filter(|p| p.delta.is_positive())
            .map(|p| p.delta)
            .sum()
    }
}

/// Accounts plus the journal that explains every balance.
#[derive(Debug, Clone)]
pub struct Ledger {
    accounts: BTreeMap<AccountId, Account>,
    journal: Vec<Entry>,
    issuance: AccountId,
    next_account: u64,
}

impl Default for Ledger {
    fn default() -> Self {
        Ledger::new()
    }
}

impl Ledger {
    /// An empty ledger with its issuance account already open.
    pub fn new() -> Ledger {
        let issuance = AccountId(0);
        let mut accounts = BTreeMap::new();
        accounts.insert(issuance, Account::new(issuance, Kind::Issuance, "issuance"));
        Ledger {
            accounts,
            journal: Vec::new(),
            issuance,
            next_account: 1,
        }
    }

    pub fn issuance_account(&self) -> AccountId {
        self.issuance
    }

    /// Opens an account. The issuance account is unique and cannot be opened.
    pub fn open(&mut self, kind: Kind, label: &str) -> Result<AccountId> {
        if kind == Kind::Issuance {
            return Err(OrbError::Invalid("there is one issuance account".into()));
        }
        let id = AccountId(self.next_account);
        self.next_account += 1;
        self.accounts.insert(id, Account::new(id, kind, label));
        Ok(id)
    }

    pub fn account(&self, id: AccountId) -> Result<&Account> {
        self.accounts.get(&id).ok_or(OrbError::Unknown {
            kind: "account",
            id: id.raw(),
        })
    }

    pub fn accounts(&self) -> impl Iterator<Item = &Account> {
        self.accounts.values()
    }

    pub fn balance(&self, id: AccountId) -> Result<Amount> {
        Ok(self.account(id)?.balance)
    }

    pub fn set_policy(&mut self, id: AccountId, policy: SpendPolicy) -> Result<()> {
        let acct = self.accounts.get_mut(&id).ok_or(OrbError::Unknown {
            kind: "account",
            id: id.raw(),
        })?;
        acct.policy = Some(policy);
        Ok(())
    }

    pub fn journal(&self) -> &[Entry] {
        &self.journal
    }

    /// Digest of the latest entry.
    pub fn head(&self) -> Digest {
        self.journal
            .last()
            .map(|e| e.digest)
            .unwrap_or(Digest::GENESIS)
    }

    /// Units in issue: minus the balance of the issuance account.
    pub fn supply(&self) -> Amount {
        -self.accounts[&self.issuance].balance
    }

    /// Sum of all balances. Zero by construction; exposed so tests and
    /// audits can assert it.
    pub fn trial_balance(&self) -> Amount {
        self.accounts.values().map(|a| a.balance).sum()
    }

    /// Commits an entry or changes nothing.
    ///
    /// The entry is rejected if it does not balance, names an unknown
    /// account, would overdraw a non-issuance account, or breaks the
    /// spending policy of an account it debits. Several postings to the same
    /// account are netted before the checks.
    pub fn post(&mut self, at: Instant, memo: &str, postings: &[Posting]) -> Result<u64> {
        if postings.is_empty() {
            return Err(OrbError::Invalid("entry has no postings".into()));
        }
        if let Some(last) = self.journal.last() {
            if at < last.at {
                return Err(OrbError::Invalid(format!(
                    "entry at {at} precedes the journal head at {}",
                    last.at
                )));
            }
        }
        let mut net: BTreeMap<AccountId, Amount> = BTreeMap::new();
        let mut residue = Amount::ZERO;
        for p in postings {
            self.account(p.account)?;
            let slot = net.entry(p.account).or_insert(Amount::ZERO);
            *slot = slot.checked_add(p.delta)?;
            residue = residue.checked_add(p.delta)?;
        }
        if !residue.is_zero() {
            return Err(OrbError::Unbalanced {
                residue_micro: residue.micro(),
            });
        }
        let payees: Vec<AccountId> = net
            .iter()
            .filter(|(_, d)| d.is_positive())
            .map(|(id, _)| *id)
            .collect();
        for (id, delta) in &net {
            if !delta.is_negative() {
                continue;
            }
            let acct = &self.accounts[id];
            let after = acct.balance.checked_add(*delta)?;
            if after.is_negative() && !acct.kind.may_overdraw() {
                return Err(OrbError::InsufficientFunds {
                    account: id.raw(),
                    needed_micro: delta.abs().micro(),
                    available_micro: acct.balance.micro(),
                });
            }
            if let Some(policy) = &acct.policy {
                policy.check(at, delta.abs(), &payees)?;
            }
        }
        // Every check has passed; apply.
        for (id, delta) in &net {
            let acct = self.accounts.get_mut(id).expect("checked above");
            acct.balance += *delta;
            acct.activity += 1;
            if delta.is_negative() {
                if let Some(policy) = &mut acct.policy {
                    policy.record(at, delta.abs());
                }
            }
        }
        let seq = self.journal.len() as u64;
        let prev = self.head();
        let digest = Entry::compute_digest(seq, at, memo, postings, &prev);
        self.journal.push(Entry {
            seq,
            at,
            memo: memo.to_string(),
            postings: postings.to_vec(),
            prev,
            digest,
        });
        Ok(seq)
    }

    /// Moves `amount` from one account to another.
    pub fn transfer(
        &mut self,
        at: Instant,
        from: AccountId,
        to: AccountId,
        amount: Amount,
        memo: &str,
    ) -> Result<u64> {
        if !amount.is_positive() {
            return Err(OrbError::Invalid("transfer must be positive".into()));
        }
        if from == to {
            return Err(OrbError::Invalid("transfer to the same account".into()));
        }
        self.post(
            at,
            memo,
            &[
                Posting {
                    account: from,
                    delta: -amount,
                },
                Posting {
                    account: to,
                    delta: amount,
                },
            ],
        )
    }

    /// Creates units in `to`. The caller is responsible for having checked
    /// the issuance limits (see `orb-reserve`).
    pub fn mint(&mut self, at: Instant, to: AccountId, amount: Amount, memo: &str) -> Result<u64> {
        self.transfer(at, self.issuance, to, amount, memo)
    }

    /// Destroys units held in `from`.
    pub fn burn(
        &mut self,
        at: Instant,
        from: AccountId,
        amount: Amount,
        memo: &str,
    ) -> Result<u64> {
        self.transfer(at, from, self.issuance, amount, memo)
    }

    /// Re-derives every digest and every balance from the journal and
    /// compares them with what is stored.
    pub fn verify(&self) -> Result<()> {
        let mut prev = Digest::GENESIS;
        let mut balances: BTreeMap<AccountId, Amount> = BTreeMap::new();
        for (i, e) in self.journal.iter().enumerate() {
            if e.seq != i as u64 {
                return Err(OrbError::Corrupt(format!(
                    "entry {i} carries seq {}",
                    e.seq
                )));
            }
            if e.prev != prev {
                return Err(OrbError::Corrupt(format!(
                    "entry {i} does not link to its parent"
                )));
            }
            let want = Entry::compute_digest(e.seq, e.at, &e.memo, &e.postings, &e.prev);
            if want != e.digest {
                return Err(OrbError::Corrupt(format!("entry {i} has been altered")));
            }
            for p in &e.postings {
                let slot = balances.entry(p.account).or_insert(Amount::ZERO);
                *slot = slot.checked_add(p.delta)?;
            }
            prev = e.digest;
        }
        for a in self.accounts.values() {
            let replayed = balances.get(&a.id).copied().unwrap_or(Amount::ZERO);
            if replayed != a.balance {
                return Err(OrbError::Corrupt(format!(
                    "{} holds {} but the journal explains {replayed}",
                    a.id, a.balance
                )));
            }
        }
        Ok(())
    }

    /// Test and audit hook: gives mutable access to a stored entry so that
    /// tamper detection can be exercised.
    #[doc(hidden)]
    pub fn entry_mut_for_audit_tests(&mut self, seq: usize) -> Option<&mut Entry> {
        self.journal.get_mut(seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: u64) -> Instant {
        Instant::from_secs(s)
    }

    fn funded() -> (Ledger, AccountId, AccountId) {
        let mut l = Ledger::new();
        let a = l.open(Kind::Human, "alice").unwrap();
        let b = l.open(Kind::Business, "shop").unwrap();
        l.mint(t(0), a, Amount::from_units(100), "issue").unwrap();
        (l, a, b)
    }

    #[test]
    fn supply_tracks_issuance() {
        let (mut l, a, b) = funded();
        assert_eq!(l.supply(), Amount::from_units(100));
        l.transfer(t(1), a, b, Amount::from_units(30), "purchase")
            .unwrap();
        assert_eq!(l.supply(), Amount::from_units(100));
        l.burn(t(2), b, Amount::from_units(10), "redeem").unwrap();
        assert_eq!(l.supply(), Amount::from_units(90));
        assert_eq!(l.trial_balance(), Amount::ZERO);
        l.verify().unwrap();
    }

    #[test]
    fn rejected_entries_change_nothing() {
        let (mut l, a, b) = funded();
        let head = l.head();
        assert!(matches!(
            l.transfer(t(1), a, b, Amount::from_units(101), "too much"),
            Err(OrbError::InsufficientFunds { .. })
        ));
        let lopsided = [
            Posting {
                account: a,
                delta: -Amount::from_units(5),
            },
            Posting {
                account: b,
                delta: Amount::from_units(4),
            },
        ];
        assert!(matches!(
            l.post(t(1), "bad", &lopsided),
            Err(OrbError::Unbalanced { .. })
        ));
        assert!(l
            .transfer(t(1), a, AccountId(99), Amount::from_units(1), "nobody")
            .is_err());
        assert_eq!(l.head(), head);
        assert_eq!(l.balance(a).unwrap(), Amount::from_units(100));
        assert_eq!(l.journal().len(), 1);
    }

    #[test]
    fn time_does_not_run_backwards() {
        let (mut l, a, b) = funded();
        l.transfer(t(10), a, b, Amount::from_units(1), "one")
            .unwrap();
        assert!(l
            .transfer(t(9), a, b, Amount::from_units(1), "two")
            .is_err());
    }

    #[test]
    fn tampering_is_detected() {
        let (mut l, a, b) = funded();
        l.transfer(t(1), a, b, Amount::from_units(30), "purchase")
            .unwrap();
        l.transfer(t(2), b, a, Amount::from_units(5), "refund")
            .unwrap();
        l.verify().unwrap();
        l.entry_mut_for_audit_tests(1).unwrap().postings[1].delta = Amount::from_units(31);
        let err = l.verify().unwrap_err();
        assert!(err.to_string().contains("entry 1"), "{err}");
    }

    #[test]
    fn policies_are_enforced_on_debits() {
        let (mut l, a, b) = funded();
        let agent = l.open(Kind::Agent, "agent").unwrap();
        l.transfer(t(1), a, agent, Amount::from_units(50), "fund agent")
            .unwrap();
        l.set_policy(
            agent,
            SpendPolicy::new()
                .per_payment(Amount::from_units(10))
                .allow([b]),
        )
        .unwrap();
        assert!(matches!(
            l.transfer(t(2), agent, b, Amount::from_units(11), "big"),
            Err(OrbError::PolicyViolation(_))
        ));
        assert!(matches!(
            l.transfer(t(2), agent, a, Amount::from_units(1), "stranger"),
            Err(OrbError::PolicyViolation(_))
        ));
        l.transfer(t(2), agent, b, Amount::from_units(10), "ok")
            .unwrap();
        // Credits are never subject to the payee's policy.
        l.transfer(t(3), a, agent, Amount::from_units(40), "top up")
            .unwrap();
        l.verify().unwrap();
    }

    #[test]
    fn digests_depend_on_every_field() {
        let p = [Posting {
            account: AccountId(1),
            delta: Amount::from_units(1),
        }];
        let base = Entry::compute_digest(0, t(0), "m", &p, &Digest::GENESIS);
        assert_ne!(
            base,
            Entry::compute_digest(1, t(0), "m", &p, &Digest::GENESIS)
        );
        assert_ne!(
            base,
            Entry::compute_digest(0, t(1), "m", &p, &Digest::GENESIS)
        );
        assert_ne!(
            base,
            Entry::compute_digest(0, t(0), "n", &p, &Digest::GENESIS)
        );
        assert_ne!(base, Entry::compute_digest(0, t(0), "m", &p, &base));
    }
}
