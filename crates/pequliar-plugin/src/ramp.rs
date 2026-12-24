// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Changes a number without a sudden jump, which could be heard as a click.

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
    pub fn glide(&mut self, target: f64, samples: usize) {
        self.set_target(target, (target - self.value).abs() / samples.max(1) as f64);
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
