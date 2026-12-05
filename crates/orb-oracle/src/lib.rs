//! Price formation from independent reports.
//!
//! The basket needs one price per resource, and no single party should be
//! able to set it. This crate turns a set of reports from independent
//! reporters into one figure:
//!
//! * [`stats`] holds the order statistics: weighted median, trimmed mean and
//!   median absolute deviation, all on integer amounts.
//! * [`feed`] applies them: stale reports are dropped, reports far from the
//!   median are dropped, and the weighted median of what remains is the
//!   price. A quorum is required.
//!
//! The property that matters is bounded influence: reporters holding less
//! than half of the weight cannot move the result outside the range of the
//! other reports. `feed::tests::a_minority_cannot_move_the_price` checks it.

pub mod feed;
pub mod stats;

pub use feed::{aggregate, Aggregate, Config, Report};
pub use stats::{mad, median, trimmed_mean, weighted_median};
