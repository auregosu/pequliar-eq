// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The audio processing for Pequliar. This crate knows nothing about plugins.
//!
//! - `filter/`: [`FilterSettings`] describes a filter the way a user thinks about it, and
//!   [`FilterSettings::design`] turns that into a [`Cascade`] of biquads.
//! - `band.rs`: a [`Band`] runs a filter on stereo audio.
//! - `state.rs`: an [`EqState`] is what the whole EQ does at one moment.
//! - `linear_phase/`: [`LinearPhase`] runs all bands together without changing the phase, but
//!   with a delay.
//! - `dynamics.rs`: [`Dynamics`] lets the gain of a band follow the sound.
//! - `auto_gain/`: [`AutoGain`] makes up for what all bands do to the loudness.
//! - `meter.rs`: a [`Meter`] measures how loud the result is.
//!
//! All audio is a slice of frames: `[left, right]` for every sample.

mod auto_gain;
mod band;
mod dynamics;
mod filter;
mod linear_phase;
mod loudness;
mod meter;
mod smoothing;
mod state;

pub use auto_gain::AutoGain;
pub use band::{Band, BandSettings, Placement};
pub use dynamics::{Curve, Dynamics, DynamicsSettings};
pub use filter::{
    Biquad, Cascade, Coefficients, FilterSettings, FrequencyRange, MAX_SECTIONS, Shape, Slope,
};
pub use linear_phase::LinearPhase;
pub use loudness::SILENCE_DB;
pub use meter::{Meter, Readings};
pub use smoothing::{Gain, Ramp, smoothing};
pub use state::{BandState, EqState, Version};

/// The most bands that an EQ can have. Knowing this in advance means that the audio thread
/// never has to allocate memory.
pub const MAX_BANDS: usize = 24;

/// What to multiply the samples with for a change of this many dB.
pub fn db_to_gain(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}
