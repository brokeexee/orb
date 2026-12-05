//! The double-entry ledger.
//!
//! * [`account`] holds accounts for people, businesses, autonomous agents and
//!   the system's own books.
//! * [`journal`] records balanced entries and chains them by hash, so that a
//!   rewritten entry is detected by [`Ledger::verify`].
//! * [`policy`] attaches spending rules to an account. This is what makes an
//!   agent's account programmable: per-payment caps, rolling budgets and an
//!   allow-list of counterparties.
//! * [`stream`] implements usage-based payment: a payer funds a deposit and
//!   the payee earns from it one billing period at a time.

pub mod account;
pub mod journal;
pub mod policy;
pub mod stream;

pub use account::{Account, Kind};
pub use journal::{Entry, Ledger, Posting};
pub use policy::SpendPolicy;
pub use stream::{Stream, StreamBook};
