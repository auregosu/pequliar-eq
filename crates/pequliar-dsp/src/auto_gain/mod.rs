// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Keeps the EQ as loud as the original sound.
//!
//! How much a band changes the loudness depends on the sound: a boost at 100 Hz makes a
//! bass much louder, but not a cymbal. So `prediction.rs` remembers how strong each
//! frequency was in the last seconds, and works out what the curves of the bands do to
//! that. It doesn't have to hear the result first, so it is right as soon as a setting
//! changes.
//!
//! What dynamic bands do depends on every single moment, and can't be worked out like that.
//! `correction.rs` measures their part, which takes a moment to settle.

use crate::{
    smoothing::{Gain, smoothing},
    state::{EqState, Version},
};
use correction::{Correction, LoudnessChange};
use prediction::Prediction;

mod correction;
mod prediction;

/// Limits the gain in both directions, in dB. If the bands leave almost nothing, more would
/// only raise the noise.
const MAX_GAIN: f64 = 36.0;
/// How long the gain takes to get most of the way, in seconds. It falls fast, because the
/// sound gets too loud otherwise when a cut is turned off.
const FALL_TIME: f64 = 0.003;
const RISE_TIME: f64 = 0.03;
/// Closer than this, the gain counts as arrived, in dB.
const ARRIVED: f64 = 0.001;
/// How long the first measurements of a new version of the EQ take, in seconds. Until then,
/// the correction is only a guess.
const FIRST_MEASUREMENTS: f64 = 0.02;
/// While the gain moves, it changes its speed after this many samples.
const STEP: usize = 16;

pub struct AutoGain {
    sample_rate: f64,
    is_on: bool,
    /// Whether it listens to the sound. It goes on with that while it is off, because it may
    /// only be off in one of the two versions. Then it is right at once when the user goes
    /// back to the other one.
    is_listening: bool,
    /// How many samples until it analyzes the sound again.
    wait: usize,
    prediction: Prediction,
    change: LoudnessChange,
    version: Version,
    /// For version A and B.
    corrections: [Correction; 2],
    gain: Gain,
}

impl AutoGain {
    /// This allocates memory, but nothing else does.
    pub fn new(sample_rate: f64) -> Self {
        let prediction = Prediction::new(sample_rate);
        Self {
            sample_rate,
            is_on: false,
            is_listening: false,
            wait: prediction.interval(),
            prediction,
            change: LoudnessChange::new(sample_rate),
            version: Version::A,
            corrections: Default::default(),
            gain: Gain::at(0.0),
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// The gain now, in dB. `None` while it is off.
    pub fn gain_db(&self) -> Option<f64> {
        self.is_on.then_some(self.gain.db())
    }

    /// The user has replaced the other version with this one.
    pub fn copy_version(&mut self) {
        let [this, other] = [self.version, self.version.other()].map(|version| version as usize);
        self.corrections[other] = self.corrections[this].clone();
    }

    /// Changes what it has to make up for.
    pub fn set_state(&mut self, state: &EqState) {
        self.is_on = state.has_auto_gain;
        self.is_listening |= self.is_on;
        if state.version != self.version {
            self.change.restart();
            let guess = self.corrections[self.version as usize].for_new_version();
            let correction = &mut self.corrections[state.version as usize];
            if correction.is_unknown() {
                *correction = guess;
            }
            self.version = state.version;
        }
        if !self.is_on {
            return;
        }
        self.prediction.set_bands(&state.bands);
        let correction = &mut self.corrections[self.version as usize];
        correction.set_bands(&state.bands);
        if correction.is_urgent() {
            let soon = (FIRST_MEASUREMENTS * self.sample_rate) as usize;
            self.wait = self.wait.min(soon);
        }
    }

    /// Makes up for what the bands have done to some samples. `before` is the sound before
    /// them, and `after` the sound after them.
    pub fn process(&mut self, before: &[[f64; 2]], after: &mut [[f64; 2]]) {
        if self.is_listening {
            self.listen(before, after);
        }
        let target = self.target_db();
        let step = if self.gain.is_at(target) {
            after.len()
        } else {
            STEP
        };
        for frames in after.chunks_mut(step.max(1)) {
            self.move_gain(target, frames.len());
            self.gain.apply_to_frames(frames);
        }
    }

    fn listen(&mut self, before: &[[f64; 2]], after: &[[f64; 2]]) {
        self.prediction.record(before);
        let correction = &mut self.corrections[self.version as usize];
        if self.is_on && correction.is_needed() {
            self.change.add(before, after);
        }
        self.wait = self.wait.saturating_sub(before.len());
        if self.wait == 0 {
            self.wait = self.prediction.interval();
            self.prediction.analyze();
            if let Some(change) = self.change.take() {
                let curves_db = self.prediction.change_db();
                correction.add(change, curves_db, self.prediction.memory());
            }
        }
    }

    fn move_gain(&mut self, target: f64, samples: usize) {
        let distance = target - self.gain.db();
        let next = if distance.abs() < ARRIVED {
            target
        } else {
            let time = if distance < 0.0 { FALL_TIME } else { RISE_TIME };
            let seconds = samples as f64 / self.sample_rate;
            self.gain.db() + distance * smoothing(seconds, time)
        };
        self.gain.move_to(next, samples);
    }

    fn target_db(&mut self) -> f64 {
        if !self.is_on {
            return 0.0;
        }
        let correction = &self.corrections[self.version as usize];
        let change_db = self.prediction.change_db() + correction.db();
        // Not just a minus sign, which would turn 0 into -0.
        0.0 - change_db.clamp(-MAX_GAIN, MAX_GAIN)
    }

    /// Jumps straight to the gain that it was moving to.
    pub fn finish(&mut self) {
        self.gain = Gain::at(self.target_db());
    }
}

/// An average that starts exact, and later forgets the oldest values.
#[derive(Debug, Clone, Copy, Default)]
struct Count(u32);

impl Count {
    /// Counts one more value, but not further than `most`. Returns the weight of that value
    /// in the average.
    fn next(&mut self, most: u32) -> f64 {
        self.0 = (self.0 + 1).min(most);
        1.0 / f64::from(self.0)
    }
}

/// How much louder `power` is than `reference`, in dB.
fn ratio_db(power: f64, reference: f64) -> f64 {
    let ratio = power / reference;
    if ratio.is_finite() {
        10.0 * ratio.max(1e-20).log10()
    } else {
        0.0
    }
}
