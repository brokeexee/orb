//! Collateral, issuance limits, the reserve ladder and redemption.
//!
//! New units are issued against verified, collateralised resource
//! commitments, never against resource consumption as such. This crate
//! answers four questions with exact arithmetic:
//!
//! 1. What is a commitment worth as collateral? ([`commitment`])
//! 2. How much may be in issue at once? ([`issuance`])
//! 3. In what order are reserve assets sold to meet a claim, and what do
//!    they fetch? ([`ladder`])
//! 4. What does each holder receive when redemptions arrive together?
//!    ([`redemption`])

pub mod commitment;
pub mod issuance;
pub mod ladder;
pub mod redemption;

pub use commitment::{Commitment, Status};
pub use issuance::{Book, Headroom, Policy};
pub use ladder::{Draw, Ladder, Rung, Sale};
pub use redemption::{Closed, Outcome, Request, Window};
