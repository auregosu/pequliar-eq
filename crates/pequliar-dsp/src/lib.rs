//! The audio processing for the EQ. This crate knows nothing about plugins.

mod biquad;

pub use biquad::{Biquad, Coefficients};
