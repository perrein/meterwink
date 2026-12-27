//! Turns what the models see into a meter value.
//!
//! 1. [`Decoder`] reads the raw outputs of a model as the position of one digit or needle.
//! 2. [`Meter::read`] combines the positions into a number, settles digits that are
//!    between two values, and checks the number against the previous one.
//!
//! No hardware, clock or storage access here: everything is given by the caller.

#![no_std]

extern crate alloc;

mod decode;
mod meter;
mod transition;
mod vote;

pub use decode::{Decoder, Kind, Position};
pub use meter::{Meter, Previous, RateLimit, Reading, Settings, Status, Unreadable};
pub use vote::{Vote, unanimous, vote};
