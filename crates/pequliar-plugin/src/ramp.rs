// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Changes a number without a sudden jump, which could be heard as a click.

use pequliar_dsp::db_to_gain;

/// Moves to a new value in a straight line.
#[derive(Default)]
pub struct Ramp {
    value: f64,
    target: f64,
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

    /// Reaches `target` after this many samples.
    fn glide(&mut self, target: f64, samples: usize) {
        self.set_target(target, (target - self.value).abs() / samples.max(1) as f64);
    }

    /// Multiplies each of these by the next value.
    pub fn apply(&mut self, samples: &mut [f64]) {
        if self.is_at(1.0) {
            return;
        }
        for sample in samples {
            *sample *= self.next();
        }
    }

    pub fn next(&mut self) -> f64 {
        let distance = self.target - self.value;
        self.value += distance.clamp(-self.step, self.step);
        self.value
    }

    pub fn finish(&mut self) {
        self.value = self.target;
    }
}

/// Moves to a new gain in decibels.
#[derive(Default)]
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

    pub fn db(&self) -> f64 {
        self.db
    }

    /// Reaches a gain after this many samples.
    pub fn glide(&mut self, db: f64, samples: usize) {
        if db != self.db {
            self.db = db;
            self.multiplier.glide(db_to_gain(db), samples);
        }
    }

    /// Multiplies each of these by the gain at that moment.
    pub fn apply(&mut self, samples: &mut [f64]) {
        self.multiplier.apply(samples);
    }
}
