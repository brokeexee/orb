//! Settlement of commissioned work, and batch price formation.
//!
//! * [`job`] defines a job's terms and its states.
//! * [`engine`] moves a job through those states against the ledger: funds
//!   go into escrow, and leave it only by acceptance, a dispute ruling, or a
//!   timeout. The timeouts are what make the process finish even when one
//!   side stops answering.
//! * [`batch`] clears a batch of bids and offers for a resource at one
//!   uniform price.

pub mod batch;
pub mod engine;
pub mod job;

pub use batch::{clear, Clearing, Fill, Order, Side};
pub use engine::{Engine, Event};
pub use job::{Job, State, Terms};
