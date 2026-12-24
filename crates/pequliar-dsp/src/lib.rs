// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The audio processing for Pequliar. This crate knows nothing about plugins.
//!
//! A [`FilterSettings`] describes one filter the way a user thinks about it.
//! [`FilterSettings::design`] turns it into a [`Cascade`] of biquads, and a
//! [`Band`] runs that cascade on stereo audio. [`LinearPhase`] runs all bands
//! together without changing the phase, but with a delay. [`Dynamics`] lets the
//! gain of a band follow the sound, and [`AutoGain`] makes up for what all bands
//! do to the loudness.

mod analog;
mod auto_gain;
mod band;
mod biquad;
mod dynamics;
mod filter;
mod linear;
mod matched;
mod meter;
mod range;
mod scaled;

pub use auto_gain::AutoGain;
pub use band::{Band, BandSettings, MovedBand, Placement};
pub use biquad::{Biquad, Coefficients};
pub use dynamics::{Curve, Dynamics, DynamicsSettings};
pub use filter::{Cascade, FilterSettings, MAX_SECTIONS, Shape, Slope};
pub use linear::LinearPhase;
pub use meter::{Meter, Readings, SILENCE_DB};
pub use range::FrequencyRange;

/// What to multiply the samples with for a change of this many dB.
pub fn db_to_gain(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}
