//! Verification economics: how much checking is enough?
//!
//! Delivery of a resource cannot always be re-measured in full, and work
//! cannot always be reviewed twice. This crate computes, exactly, what
//! partial checking buys:
//!
//! * [`sampling`]: if `k` of `N` delivered items are inspected, how likely is
//!   it that a batch with `d` bad items passes? How large must `k` be?
//! * [`replication`]: if `r` independent checkers each judge correctly with
//!   probability `q`, how likely is the majority to be right?
//! * [`deterrence`]: given a detection probability, how large a penalty
//!   makes cheating unprofitable in expectation?
//!
//! All probabilities are exact fractions.

pub mod deterrence;
pub mod replication;
pub mod sampling;

pub use deterrence::{expected_gain, min_penalty};
pub use replication::{majority_correct, min_replicas};
pub use sampling::{
    binomial, detection_probability, min_sample, miss_probability, miss_probability_approx,
};
