//! The resource basket and its price index.
//!
//! The Orb unit targets the cost of a fixed bundle of energy, compute and
//! accepted work. This crate holds the bundle ([`Basket`]), the index number
//! formulas that compare two price observations ([`index`]) and the chained
//! index that stays continuous when the bundle is reweighted ([`chain`]).
//!
//! All index levels are exact [`orb_core::Ratio`] values. The only place a
//! float appears is the Fisher index, which needs a square root and is
//! therefore offered for reports only.

pub mod basket;
pub mod chain;
pub mod index;

pub use basket::{Basket, Component, Prices};
pub use chain::{ChainIndex, Link};
pub use index::{contributions, fisher, laspeyres, paasche, Contribution};
