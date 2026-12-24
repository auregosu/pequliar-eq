// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The small filter that all others are made of.

use std::f64::consts::TAU;

/// The five numbers that decide what a biquad filter does.
///
/// They are kept apart from the filter's memory ([`Biquad`]) so that the left
/// and right channels can share one set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coefficients {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Coefficients {
    /// Leaves the signal unchanged.
    pub const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    /// The filter that undoes this one, by swapping input and feedback terms.
    ///
    /// This is only stable if the filter has all its zeros inside the unit
    /// circle.
    pub(crate) fn inverse(&self) -> Self {
        Self {
            b0: 1.0 / self.b0,
            b1: self.a1 / self.b0,
            b2: self.a2 / self.b0,
            a1: self.b1 / self.b0,
            a2: self.b2 / self.b0,
        }
    }

    /// The same filter with its output multiplied by `gain`.
    pub(crate) fn scaled(&self, gain: f64) -> Self {
        Self {
            b0: self.b0 * gain,
            b1: self.b1 * gain,
            b2: self.b2 * gain,
            ..*self
        }
    }

    /// The square of the gain, as a fraction, for the frequency with this
    /// [`half_sine`].
    #[inline]
    pub(crate) fn squared_gain(&self, half_sine: f64) -> (f64, f64) {
        // At 0 Hz and at half the sample rate a biquad is a simple sum, and in
        // between its squared gain is a blend of three terms. Written this way
        // it stays accurate at very low frequencies.
        let p1 = half_sine;
        let p0 = 1.0 - p1;
        let blend = |c0: f64, c1: f64, c2: f64| {
            let (low, high) = (c0 + c1 + c2, c0 - c1 + c2);
            low * low * p0 + high * high * p1 - 16.0 * c0 * c2 * p0 * p1
        };
        (
            blend(self.b0, self.b1, self.b2).max(0.0),
            blend(1.0, self.a1, self.a2),
        )
    }

    /// How far an all-pass turns the phase at `frequency`, in radians. Only for
    /// all-passes.
    ///
    /// An angle usually starts again after a full turn. This one doesn't, but
    /// goes down smoothly from 0.
    pub(crate) fn all_pass_phase_at(&self, sample_rate: f64, frequency: f64) -> f64 {
        let angle = TAU * frequency / sample_rate;
        let order = if self.b2 == 0.0 { 1.0 } else { 2.0 };
        // The input terms are the feedback terms in reverse order. So they turn
        // the phase just as far as the feedback does, on top of their delay.
        let real = 1.0 + self.a1 * angle.cos() + self.a2 * (2.0 * angle).cos();
        let imaginary = -self.a1 * angle.sin() - self.a2 * (2.0 * angle).sin();
        // For a stable filter, `real` is above zero wherever `imaginary` is
        // zero, so `atan2` never jumps.
        -order * angle - 2.0 * imaginary.atan2(real)
    }
}

/// The square of the sine of half the angle that a wave turns per sample.
/// `frequency` is relative to the sample rate.
pub(crate) fn half_sine(frequency: f64) -> f64 {
    (TAU * frequency / 2.0).sin().powi(2)
}

/// Anything quieter than this, about -600 dB, counts as silence.
const SILENCE: f64 = 1e-30;

/// One biquad filter's memory. Each audio channel needs its own.
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    /// Last input
    x1: f64,
    /// Penultimate input
    x2: f64,
    /// Last output
    y1: f64,
    /// Penultimate output
    y2: f64,
}

impl Biquad {
    /// Filters one sample.
    #[inline]
    pub fn process(&mut self, coefficients: &Coefficients, input: f64) -> f64 {
        // Calculate next output
        let output =
            coefficients.b0 * input + coefficients.b1 * self.x1 + coefficients.b2 * self.x2
                - coefficients.a1 * self.y1
                - coefficients.a2 * self.y2;
        // After the music stops, a filter's output shrinks forever without
        // reaching zero. Processors are very slow with such tiny numbers.
        let output = if output.abs() < SILENCE { 0.0 } else { output };
        // Update values of previous samples for future calculations
        self.x2 = self.x1;
        self.x1 = input;
        self.y2 = self.y1;
        self.y1 = output;
        output
    }
}
