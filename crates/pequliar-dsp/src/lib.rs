// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The audio processing for Pequliar. This crate knows nothing about plugins.
//!
//! A [`FilterSettings`] describes one filter the way a user thinks about it.
//! [`FilterSettings::design`] turns it into a [`Cascade`] of biquads, and a
//! [`Band`] runs that cascade on stereo audio.

mod analog;
mod band;
mod biquad;
mod filter;
mod matched;
mod meter;
mod range;

pub use band::{Band, Placement};
pub use biquad::{Biquad, Coefficients};
pub use filter::{Cascade, FilterSettings, MAX_SECTIONS, Shape, Slope};
pub use meter::{Meter, Readings, SILENCE_DB};
pub use range::FrequencyRange;
