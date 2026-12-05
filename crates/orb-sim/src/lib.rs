//! Worked scenarios that tie the other crates together.
//!
//! * [`cluster`] is a closed-form scheduling model: one research job with a
//!   fixed price, and the question of how many GPUs to rent for it.
//! * [`scenario`] plays the same job through the real machinery: commitments
//!   are registered and verified, units are issued within the limits, the
//!   customer funds an escrow, the agent pays for compute through a usage
//!   stream, and the job settles. The agent's result on the ledger must equal
//!   the closed-form figure to the micro-unit.
//! * [`config`] reads a contract from a `key = value` text file.
//! * [`report`] renders both as plain text or CSV.
//!
//! The figures are a worked example with stated assumptions. They are not
//! measurements of any running system.

pub mod cluster;
pub mod config;
pub mod report;
pub mod scenario;

pub use cluster::{Contract, Row};
pub use scenario::{run, Outcome};
