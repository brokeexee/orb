//! Shared primitives for the Orb reference model.
//!
//! Everything monetary in this workspace is computed with integers. An
//! [`Amount`] is a signed count of micro-units of the Orb unit (∅), a
//! [`Ratio`] is a reduced fraction of two `i128`, and every division names
//! its [`Rounding`] rule. No floating point value ever decides a balance.
//!
//! The crate has no dependencies, including for hashing: [`hash`] carries a
//! small SHA-256 used to chain journal entries and to commit to meter series.

pub mod amount;
pub mod error;
pub mod hash;
pub mod id;
pub mod ratio;
pub mod time;

pub use amount::Amount;
pub use error::{OrbError, Result};
pub use hash::{sha256, Digest, Hasher};
pub use id::{AccountId, CommitmentId, JobId, MeterId, Resource, StreamId};
pub use ratio::{div_round, Ratio, Rounding};
pub use time::{Duration, Instant};

/// The unit sign, U+2205.
pub const UNIT: &str = "\u{2205}";
