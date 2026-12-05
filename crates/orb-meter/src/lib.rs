//! Measurement: meter readings, billing arithmetic and agreement statistics.
//!
//! Payment for a resource follows a measurement of its delivery. This crate
//! covers the three steps between a raw counter and a number that can be
//! invoiced:
//!
//! * [`reading`] validates a series of cumulative counter readings and
//!   commits to it with a digest.
//! * [`billing`] turns usage into charges: energy from power and time, rent
//!   from started billing periods.
//! * [`agreement`] measures how far two independent checkers agree beyond
//!   chance (Cohen's kappa), in exact fractions.

pub mod agreement;
pub mod billing;
pub mod reading;

pub use agreement::Confusion;
pub use billing::{energy_charge, longest_hold_within, rent_charge, RentBill};
pub use reading::{Gap, Reading, Series};
