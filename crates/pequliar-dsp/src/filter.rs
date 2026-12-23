// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

use std::f64::consts::TAU;

use crate::{
    analog::{self, Section},
    biquad::{Coefficients, half_sine},
    matched,
};

/// The most biquads that one filter can need.
pub const MAX_SECTIONS: usize = 8;

/// How many gentle shelves make up a flat tilt.
const TILT_STEPS: usize = 8;
/// The range over which a flat tilt reaches its full gain, in Hz.
const TILT_RANGE: (f64, f64) = (20.0, 20_000.0);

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
    /// Above zero. 1 is a normal width for a bell, and the flattest possible
    /// corner for a cut or a shelf.
    pub q: f64,
}

impl FilterSettings {
    /// Works out the biquads. This never allocates, so the audio thread can use
    /// it.
    pub fn design(&self, sample_rate: f64) -> Cascade {
        let frequency = self.frequency.min(sample_rate * 0.49);
        let center = TAU * frequency / sample_rate;
        let gain = 10f64.powf(self.gain_db / 20.0);
        let q = self.q;
        // A pair of poles gives 12 dB per octave on one side. Shapes with two
        // sides need twice as many for the same slope.
        let order = self.slope.db_per_octave() / 6;
        let two_sided_order = (order / 2).max(1);

        let mut cascade = Cascade::default();
        let mut add = |section: Section| cascade.push(matched::digital(&section, center));
        match self.shape {
            Shape::Bell => analog::bell(two_sided_order, gain, q, add),
            Shape::LowShelf => analog::low_shelf(order, gain, q, add),
            Shape::HighShelf => analog::high_shelf(order, gain, q, add),
            Shape::LowCut => analog::low_cut(order, q, add),
            Shape::HighCut => analog::high_cut(order, q, add),
            Shape::Notch => analog::notch(two_sided_order, q, add),
            Shape::BandPass => analog::band_pass(two_sided_order, q, add),
            Shape::TiltShelf => {
                analog::high_shelf(order, gain, q, &mut add);
                cascade.scale(gain.sqrt().recip());
            }
            Shape::FlatTilt => {
                // Many small shelves, evenly spread, add up to a straight line.
                let (low, high) = TILT_RANGE;
                let step_gain = gain.powf(1.0 / TILT_STEPS as f64);
                for step in 0..TILT_STEPS {
                    let position = (step as f64 + 0.5) / TILT_STEPS as f64;
                    let step_frequency =
                        (low * (high / low).powf(position)).min(sample_rate * 0.49);
                    let step_center = TAU * step_frequency / sample_rate;
                    analog::high_shelf(1, step_gain, 1.0, |section| {
                        cascade.push(matched::digital(&section, step_center));
                    });
                }
                cascade.scale(
                    cascade
                        .squared_gain_at(sample_rate, frequency)
                        .sqrt()
                        .recip(),
                );
            }
            Shape::AllPass => {
                let count = if order == 1 { 1 } else { two_sided_order };
                for _ in 0..count {
                    cascade.push(all_pass(order == 1, center, q));
                }
            }
        }
        cascade
    }
}

/// Turns the phase by half the full amount at the centre.
fn all_pass(first_order: bool, center: f64, q: f64) -> Coefficients {
    let (a1, a2) = if first_order {
        let t = (center / 2.0).tan();
        ((t - 1.0) / (t + 1.0), 0.0)
    } else {
        let alpha = center.sin() / (2.0 * q);
        (
            -2.0 * center.cos() / (1.0 + alpha),
            (1.0 - alpha) / (1.0 + alpha),
        )
    };
    // The same numbers in reverse order cancel every change in level.
    let (b0, b1, b2) = if first_order {
        (a1, 1.0, 0.0)
    } else {
        (a2, a1, 1.0)
    };
    Coefficients { b0, b1, b2, a1, a2 }
}

/// Biquads that run one after another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cascade {
    sections: [Coefficients; MAX_SECTIONS],
    len: usize,
}

/// Leaves the signal unchanged.
impl Default for Cascade {
    fn default() -> Self {
        Self {
            sections: [Coefficients::IDENTITY; MAX_SECTIONS],
            len: 0,
        }
    }
}

impl Cascade {
    pub fn sections(&self) -> &[Coefficients] {
        &self.sections[..self.len]
    }

    /// The gain at `frequency`, in dB.
    pub fn gain_db_at(&self, sample_rate: f64, frequency: f64) -> f64 {
        10.0 * self
            .squared_gain_at(sample_rate, frequency)
            .max(1e-30)
            .log10()
    }

    /// How far an all-pass turns the phase at `frequency`, in degrees. It goes
    /// down from 0, past -360 if there is more than one full turn. This means
    /// nothing for other shapes.
    pub fn all_pass_phase_at(&self, sample_rate: f64, frequency: f64) -> f64 {
        let phase = |section: &Coefficients| section.all_pass_phase_at(sample_rate, frequency);
        self.sections().iter().map(phase).sum::<f64>().to_degrees()
    }

    fn squared_gain_at(&self, sample_rate: f64, frequency: f64) -> f64 {
        self.squared_gain(half_sine(frequency / sample_rate))
    }

    /// The square of the gain, for the frequency with this [`half_sine`].
    #[inline]
    pub(crate) fn squared_gain(&self, half_sine: f64) -> f64 {
        // Dividing is slow, so do it only once.
        let (above, below) = self
            .sections()
            .iter()
            .map(|section| section.squared_gain(half_sine))
            .fold((1.0, 1.0), |all, one| (all.0 * one.0, all.1 * one.1));
        above / below
    }

    fn push(&mut self, section: Coefficients) {
        self.sections[self.len] = section;
        self.len += 1;
    }

    fn scale(&mut self, gain: f64) {
        if self.len > 0 {
            self.sections[0] = self.sections[0].scaled(gain);
        }
    }
}
