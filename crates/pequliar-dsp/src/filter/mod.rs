// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! All shapes of filters, described the way a user thinks about them.
//!
//! [`FilterSettings::design`] turns such a description into biquads, in two steps:
//! `analog.rs` (or `scaled.rs`) finds the analog filter with the right curve, and
//! `matched.rs` makes digital biquads out of its sections.

use std::f64::consts::TAU;

use crate::db_to_gain;
use analog::Sections;

mod analog;
mod biquad;
mod cascade;
mod matched;
mod range;
mod scaled;

pub(crate) use biquad::phi1;
pub use biquad::{Biquad, Coefficients};
pub use cascade::Cascade;
pub use range::FrequencyRange;

/// The most biquads that one filter can need.
pub const MAX_SECTIONS: usize = 8;

/// The range over which a flat tilt reaches its full gain, in Hz.
const TILT_RANGE: (f64, f64) = (20.0, 20_000.0);
/// Filters can't get closer to half the sample rate than this, as a part of the rate.
const HIGHEST: f64 = 0.49;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Bell,
    LowShelf,
    LowCut,
    HighShelf,
    HighCut,
    Notch,
    BandPass,
    /// Lowers one side of the centre and raises the other by half the gain.
    TiltShelf,
    /// A straight slope through the centre. The gain is the difference between
    /// 20 Hz and 20 kHz.
    FlatTilt,
    /// Changes only the phase.
    AllPass,
}

impl Shape {
    pub fn uses_gain(self) -> bool {
        matches!(
            self,
            Self::Bell | Self::LowShelf | Self::HighShelf | Self::TiltShelf | Self::FlatTilt
        )
    }

    pub fn uses_q(self) -> bool {
        self != Self::FlatTilt
    }

    pub fn uses_slope(self) -> bool {
        self != Self::FlatTilt
    }
}

/// How steep a filter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slope {
    Db6,
    Db12,
    Db24,
    Db36,
    Db48,
    Db72,
    Db96,
}

impl Slope {
    pub fn db_per_octave(self) -> usize {
        match self {
            Self::Db6 => 6,
            Self::Db12 => 12,
            Self::Db24 => 24,
            Self::Db36 => 36,
            Self::Db48 => 48,
            Self::Db72 => 72,
            Self::Db96 => 96,
        }
    }

    /// The number of poles for shapes that have a slope on one side, such as shelves.
    /// Every pole gives 6 dB per octave.
    fn order(self) -> usize {
        self.db_per_octave() / 6
    }

    /// The number of poles for each side of shapes that have two, such as bells. At least
    /// one, so the gentlest slope of these is 12 dB per octave.
    fn two_sided_order(self) -> usize {
        (self.db_per_octave() / 12).max(1)
    }
}

/// One filter, described the way a user thinks about it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilterSettings {
    pub shape: Shape,
    /// Bells, notches and band passes are at least 12 dB per octave.
    pub slope: Slope,
    /// In Hz. Above zero, and limited to just below half the sample rate.
    pub frequency: f64,
    /// Ignored by shapes that don't use it. See [`Shape::uses_gain`].
    pub gain_db: f64,
    /// Above zero. 1 is a normal width for a bell, and the flattest possible corner for a
    /// cut or a shelf.
    pub q: f64,
    /// How strong the whole filter is: 1 normally, 0 for no filter at all and 2 for twice
    /// the gain. Shapes without a gain get a steeper or gentler slope instead, and an
    /// all-pass turns a wider or narrower range.
    pub scale: f64,
}

impl FilterSettings {
    /// Whether the biquads of `other` have the same roles as those of this filter. If so,
    /// the filter can turn into the other one without a click.
    pub(crate) fn is_like(&self, other: &Self) -> bool {
        // `design` makes no biquads at all if the scale is 0, and others than usual if it
        // isn't 1.
        let kind = |settings: &Self| (settings.scale == 0.0, settings.scale == 1.0);
        let layout = |settings: &Self| match settings.shape {
            Shape::Notch if settings.q < 0.5 => {
                scaled::complex_pairs(settings.slope.two_sided_order(), settings.scale)
            }
            _ => 0,
        };
        self.shape == other.shape
            && self.slope == other.slope
            && kind(self) == kind(other)
            && layout(self) == layout(other)
    }

    /// Works out the biquads. This never allocates, so the audio thread can use it.
    pub fn design(&self, sample_rate: f64) -> Cascade {
        if self.scale == 0.0 {
            return Cascade::default();
        }
        let frequency = self.frequency.min(HIGHEST * sample_rate);
        let center = TAU * frequency / sample_rate;
        if self.shape == Shape::AllPass {
            return self.all_pass(center);
        }
        let sections = self.analog(frequency, HIGHEST * sample_rate);
        let digital = sections
            .iter()
            .map(|section| matched::digital(section, center));
        let mut cascade: Cascade = digital.collect();
        if matches!(self.shape, Shape::TiltShelf | Shape::FlatTilt) {
            cascade.level_at(center);
        }
        cascade
    }

    /// The analog filter with these settings, for a center at `frequency`. No part of it
    /// goes higher than `highest`.
    fn analog(&self, frequency: f64, highest: f64) -> Sections {
        let Self { q, scale, .. } = *self;
        let gain = db_to_gain(self.gain_db * scale);
        let order = self.slope.order();
        let two_sided_order = self.slope.two_sided_order();
        let is_scaled = scale != 1.0;
        match self.shape {
            Shape::Bell => analog::bell(two_sided_order, gain, q),
            Shape::LowShelf => analog::low_shelf(order, gain, q),
            Shape::HighShelf | Shape::TiltShelf => analog::high_shelf(order, gain, q),
            Shape::FlatTilt => {
                let (low, high) = TILT_RANGE;
                let ends = (low / frequency, high / frequency);
                analog::flat_tilt(gain, ends, highest / frequency)
            }
            Shape::LowCut if is_scaled => scaled::low_cut(order, scale, q),
            Shape::HighCut if is_scaled => scaled::high_cut(order, scale, q),
            Shape::Notch if is_scaled => scaled::notch(two_sided_order, scale, q),
            Shape::BandPass if is_scaled => scaled::band_pass(two_sided_order, scale, q),
            Shape::LowCut => analog::low_cut(order, q),
            Shape::HighCut => analog::high_cut(order, q),
            Shape::Notch => analog::notch(two_sided_order, q),
            Shape::BandPass => analog::band_pass(two_sided_order, q),
            // This has no analog version here. See `all_pass`.
            Shape::AllPass => Sections::new(),
        }
    }

    /// Turns the phase by half the full amount at `center`. Far away from it, the phase is
    /// proportional to the scale.
    ///
    /// The formulas come from Robert Bristow-Johnson's "Audio EQ Cookbook":
    /// <https://www.w3.org/TR/audio-eq-cookbook/>
    fn all_pass(&self, center: f64) -> Cascade {
        if self.slope.order() == 1 {
            // This one turns everything above its centre, so that has to move.
            let t = (center / 2.0).tan() / self.scale;
            let a1 = (t - 1.0) / (t + 1.0);
            let section = Coefficients {
                b0: a1,
                b1: 1.0,
                b2: 0.0,
                a1,
                a2: 0.0,
            };
            return Cascade::from_iter([section]);
        }
        let alpha = center.sin() * self.scale / (2.0 * self.q);
        let a1 = -2.0 * center.cos() / (1.0 + alpha);
        let a2 = (1.0 - alpha) / (1.0 + alpha);
        // The same numbers in reverse order cancel every change in level.
        let section = Coefficients {
            b0: a2,
            b1: a1,
            b2: 1.0,
            a1,
            a2,
        };
        std::iter::repeat_n(section, self.slope.two_sided_order()).collect()
    }
}
