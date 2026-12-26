// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Changes numbers without a sudden jump, which could be heard as a click.

use crate::db_to_gain;

/// How much of the way to its target a value covers in `seconds`, if it needs `time` for
/// 63 % of it. This is a one-pole filter, the usual way to smooth something.
pub fn smoothing(seconds: f64, time: f64) -> f64 {
    1.0 - (-seconds / time).exp()
}

/// Moves to a new value in a straight line.
pub struct Ramp {
    value: f64,
    target: f64,
    /// How far it moves per sample.
    step: f64,
}

impl Ramp {
    pub fn at(value: f64) -> Self {
        Self {
            value,
            target: value,
            step: 0.0,
        }
    }

    /// Whether it rests at `value`.
    pub fn is_at(&self, value: f64) -> bool {
        self.value == value && self.target == value
    }

    pub fn set_target(&mut self, target: f64, step: f64) {
        self.target = target;
        self.step = step;
    }

    /// The value for the next sample.
    pub fn next_value(&mut self) -> f64 {
        let distance = self.target - self.value;
        self.value += distance.clamp(-self.step, self.step);
        self.value
    }

    /// Multiplies each of these by the next value.
    pub fn apply(&mut self, samples: &mut [f64]) {
        if self.is_at(1.0) {
            return;
        }
        for sample in samples {
            *sample *= self.next_value();
        }
    }

    /// Jumps to the target.
    pub fn finish(&mut self) {
        self.value = self.target;
    }
}

/// Moves to a new gain in decibels.
pub struct Gain {
    db: f64,
    multiplier: Ramp,
}

impl Gain {
    pub fn at(db: f64) -> Self {
        Self {
            db,
            multiplier: Ramp::at(db_to_gain(db)),
        }
    }

    /// The gain that it has or is moving to.
    pub fn db(&self) -> f64 {
        self.db
    }

    /// Whether it rests at a gain.
    pub fn is_at(&self, db: f64) -> bool {
        self.db == db && self.multiplier.value == self.multiplier.target
    }

    /// Reaches a gain after this many samples.
    pub fn move_to(&mut self, db: f64, samples: usize) {
        if db != self.db {
            self.db = db;
            let target = db_to_gain(db);
            let distance = (target - self.multiplier.value).abs();
            self.multiplier
                .set_target(target, distance / samples.max(1) as f64);
        }
    }

    /// Multiplies each of these by the gain at that moment.
    pub fn apply(&mut self, samples: &mut [f64]) {
        self.multiplier.apply(samples);
    }

    /// The same for left and right samples.
    pub fn apply_to_frames(&mut self, frames: &mut [[f64; 2]]) {
        if self.multiplier.is_at(1.0) {
            return;
        }
        for frame in frames {
            let gain = self.multiplier.next_value();
            *frame = frame.map(|sample| sample * gain);
        }
    }
}
