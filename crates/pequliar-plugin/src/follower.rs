// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Moves the gain of a band along with the sound.

use std::sync::atomic::Ordering;

use nice_plug::prelude::AtomicF32;
use pequliar_dsp::{Dynamics, DynamicsSettings};

use crate::shared::Activity;

/// How long the gain takes to return when the dynamics are turned off, in
/// seconds.
const RETURN_TIME: f64 = 0.02;
/// Closer than this, the gain counts as returned, in dB.
const RETURNED: f64 = 0.001;

#[derive(Default)]
pub struct Follower {
    sample_rate: f64,
    dynamics: Dynamics,
    /// How far the gain has moved, in dB.
    shift: f64,
    is_listening: bool,
}

impl Follower {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate;
        self.dynamics.set_sample_rate(sample_rate);
        self.shift = 0.0;
    }

    pub fn reset(&mut self) {
        self.set_sample_rate(self.sample_rate);
    }

    /// Listens to `sound`, and returns how far the gain moves after it, in dB.
    /// Without `settings`, the gain returns to where it belongs.
    pub fn follow(&mut self, settings: Option<&DynamicsSettings>, sound: &[[f64; 2]]) -> f64 {
        self.is_listening = settings.is_some();
        match settings {
            Some(settings) => self.shift = self.dynamics.process(settings, sound),
            None if self.shift != 0.0 => {
                let seconds = sound.len() as f64 / self.sample_rate;
                self.shift *= (-seconds / RETURN_TIME).exp();
                if self.shift.abs() < RETURNED {
                    self.reset();
                }
            }
            None => {}
        }
        self.shift
    }

    pub fn show(&self, activity: &Activity) {
        let show = |shown: &AtomicF32, value: f64| shown.store(value as f32, Ordering::Relaxed);
        show(&activity.shift, self.shift);
        if self.is_listening {
            show(&activity.level, self.dynamics.level_db());
            let thresholds = self.dynamics.thresholds_db();
            for (shown, threshold) in activity.thresholds.iter().zip(thresholds) {
                show(shown, threshold);
            }
        }
    }
}
