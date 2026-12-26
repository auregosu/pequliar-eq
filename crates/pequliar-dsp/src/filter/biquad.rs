// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The small filter that all others are made of: a biquad in direct form I.
//!
//! Julius O. Smith explains both words, and what poles and zeros are, in "Introduction to
//! Digital Filters with Audio Applications": <https://ccrma.stanford.edu/~jos/filters/>

use std::f64::consts::TAU;

/// The five numbers that decide what a biquad filter does.
///
/// They are kept apart from the filter's memory ([`Biquad`]), because they are
/// worked out anew whenever a knob moves, while the memory has to stay.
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

    /// The filter that undoes this one, by swapping input and feedback terms. It is only
    /// stable if all zeros of this one are inside the unit circle.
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

    /// Something between this (an `amount` of 0) and `other` (1).
    #[inline]
    fn blend(&self, other: &Self, amount: f64) -> Self {
        let blend = |from: f64, to: f64| from + (to - from) * amount;
        Self {
            b0: blend(self.b0, other.b0),
            b1: blend(self.b1, other.b1),
            b2: blend(self.b2, other.b2),
            a1: blend(self.a1, other.a1),
            a2: blend(self.a2, other.a2),
        }
    }

    /// The square of the gain at the frequency with this [`phi1`]. This is a fraction,
    /// as its numerator and denominator.
    ///
    /// The formula is explained in `matched.rs`. Unlike the usual one with cosines, it
    /// stays accurate at very low frequencies.
    #[inline]
    pub(crate) fn squared_gain(&self, phi1: f64) -> (f64, f64) {
        let phi0 = 1.0 - phi1;
        let square = |c0: f64, c1: f64, c2: f64| {
            let (low, high) = (c0 + c1 + c2, c0 - c1 + c2);
            low * low * phi0 + high * high * phi1 - 16.0 * c0 * c2 * phi0 * phi1
        };
        (
            square(self.b0, self.b1, self.b2).max(0.0),
            square(1.0, self.a1, self.a2),
        )
    }

    /// How far this turns the phase at `frequency`, in radians.
    ///
    /// An angle usually starts again after a full turn. This one doesn't, but goes on
    /// smoothly. It only jumps where nothing is left of the sound, by half a turn.
    pub(crate) fn phase_at(&self, sample_rate: f64, frequency: f64) -> f64 {
        let angle = TAU * frequency / sample_rate;
        let input = [self.b0, self.b1, self.b2];
        phase(input, angle) - phase([1.0, self.a1, self.a2], angle)
    }
}

/// The phase of a sum of a wave and its two last samples, each multiplied by one of the
/// `terms`. The wave turns by `angle` per sample.
fn phase(terms: [f64; 3], angle: f64) -> f64 {
    let turns = |[now, last, penultimate]: [f64; 3]| {
        let real = now + last * angle.cos() + penultimate * (2.0 * angle).cos();
        let imaginary = -last * angle.sin() - penultimate * (2.0 * angle).sin();
        // As long as the first term is the strongest one, `real` is above zero wherever
        // `imaginary` is zero, so `atan2` never jumps.
        imaginary.atan2(real)
    };
    // The same terms in reverse order turn the other way, on top of their delay.
    match terms {
        [first, last, 0.0] if last.abs() > first.abs() => -angle - turns([last, first, 0.0]),
        [first, _, last] if last.abs() > first.abs() => {
            let [first, middle, last] = terms;
            -2.0 * angle - turns([last, middle, first])
        }
        _ => turns(terms),
    }
}

/// `sin²(ω/2)`, for a frequency ω in radians per sample. It grows from 0 at 0 Hz to 1 at
/// half the sample rate. Martin Vicanek calls it φ1: see `matched.rs`.
pub(crate) fn phi1(frequency: f64) -> f64 {
    (frequency / 2.0).sin().powi(2)
}

/// Anything quieter than this, about -600 dB, counts as silence.
const SILENCE: f64 = 1e-30;

/// The memory of one biquad filter, for a left and a right channel.
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    /// Last input
    x1: [f64; 2],
    /// Penultimate input
    x2: [f64; 2],
    /// Last output
    y1: [f64; 2],
    /// Penultimate output
    y2: [f64; 2],
}

impl Biquad {
    /// Filters some samples.
    pub fn process(&mut self, coefficients: &Coefficients, frames: &mut [[f64; 2]]) {
        self.run(frames, || *coefficients);
    }

    /// Filters some samples while the filter changes evenly from one set of
    /// coefficients to another. It arrives there with the last sample.
    ///
    /// This never gets unstable on the way: all pairs of `a1` and `a2` that are
    /// stable form a triangle, and a straight line between two points in a triangle
    /// stays inside.
    pub fn glide(&mut self, from: &Coefficients, to: &Coefficients, frames: &mut [[f64; 2]]) {
        let step = 1.0 / frames.len() as f64;
        let mut amount = 0.0;
        self.run(frames, || {
            amount += step;
            from.blend(to, amount)
        });
    }

    /// `next` gives the coefficients for each sample.
    #[inline(always)]
    fn run(&mut self, frames: &mut [[f64; 2]], mut next: impl FnMut() -> Coefficients) {
        // The compiler keeps local variables in registers. That is much faster than
        // going through memory for every sample.
        let Self {
            mut x1,
            mut x2,
            mut y1,
            mut y2,
        } = *self;
        for frame in frames {
            let Coefficients { b0, b1, b2, a1, a2 } = next();
            let x0 = *frame;
            for channel in 0..2 {
                // `y1` has only just been worked out, so the processor has to wait
                // for it. Everything else can be ready by then if `y1` comes last.
                let early =
                    b0 * x0[channel] + b1 * x1[channel] + b2 * x2[channel] - a2 * y2[channel];
                frame[channel] = early - a1 * y1[channel];
            }
            (x2, x1) = (x1, x0);
            (y2, y1) = (y1, *frame);
        }
        // After the music stops, a filter's output shrinks forever without reaching
        // zero. Processors are very slow with such tiny numbers.
        for y in y1.iter_mut().chain(&mut y2) {
            if y.abs() < SILENCE {
                *y = 0.0;
            }
        }
        *self = Self { x1, x2, y1, y2 };
    }
}
