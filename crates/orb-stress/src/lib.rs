//! Stress tests for the reserve.
//!
//! The reserve rules in `orb-reserve` say what happens in one event. This
//! crate asks what happens across a range of events, without changing the
//! state it is given:
//!
//! * [`redemption`]: holders ask to redeem a growing share of supply. At
//!   what share does the ladder leave its first rung, what does the draw
//!   cost, and where does the fill drop below one?
//! * [`default`]: each provider fails in turn. How much supply is left
//!   without collateral?
//!
//! Every function works on clones, so a stress run never touches the book.

pub mod default;
pub mod redemption;

pub use default::{provider_defaults, worst_default, DefaultResult};
pub use redemption::{first_shortfall, sweep, ShockResult};
