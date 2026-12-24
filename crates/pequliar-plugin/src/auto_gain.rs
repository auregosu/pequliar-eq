// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Keeps the EQ as loud as the original sound, if the user wants that.

use pequliar_dsp::{AutoGain, DynamicsSettings, MovedBand};

use crate::{params::BAND_COUNT, ramp::Ramp, shared::Tap};

/// How long the gain takes to get most of the way, in seconds. It falls fast,
/// because the sound gets too loud otherwise when a cut is turned off.
const FALL_TIME: f64 = 0.003;
const RISE_TIME: f64 = 0.03;
/// How soon to look at a version of the EQ that was never heard before, in
/// seconds. Until then, the gain is only a guess.
const FIRST_LOOK: f64 = 0.02;
/// Closer than this, the gain counts as arrived, in dB.
const ARRIVED: f64 = 0.001;

/// `None` for each band that isn't dynamic.
pub type AllDynamics = [Option<DynamicsSettings>; BAND_COUNT];

/// What the user wants from the auto gain.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Wanted {
    pub is_on: bool,
    /// Whether this is for version B of the EQ, and not for A.
    pub is_b: bool,
}

pub struct Leveler {
    sample_rate: f64,
    auto: AutoGain,
    /// What it does now.
    now: Wanted,
    /// Whether it listens to the sound. It goes on with that while it is off,
    /// because it may only be off in one of the two versions. Then it is right at
    /// once when the user goes back to the other one.
    is_listening: bool,
    dynamics: AllDynamics,
    /// The same for the other version.
    other_dynamics: AllDynamics,
    /// How many samples until the next look at the sound.
    wait: usize,
    gain_db: f64,
    /// The same as `gain_db`, but as a multiplier for each sample.
    gain: Ramp,
}

impl Leveler {
    /// This allocates memory, but nothing else does.
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            auto: AutoGain::new(sample_rate, BAND_COUNT),
            now: Wanted::default(),
            is_listening: false,
            dynamics: [None; BAND_COUNT],
            other_dynamics: [None; BAND_COUNT],
            wait: 0,
            gain_db: 0.0,
            gain: Ramp::at(1.0),
        }
    }

    /// Keeps what it knows about the sound if the rate stays the same.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        if sample_rate != self.sample_rate {
            *self = Self::new(sample_rate);
        }
    }

    /// The user has replaced the other version with this one.
    pub fn copy_version(&mut self) {
        self.auto.copy_version();
        self.other_dynamics = self.dynamics;
    }

    /// Gets ready for the next `samples`. These come from the given bands, and
    /// `input` holds the sound before them. `dynamics` is `None` while they belong
    /// to a version that can't be heard yet.
    pub fn follow<'a>(
        &mut self,
        wanted: Wanted,
        bands: impl Iterator<Item = &'a MovedBand>,
        dynamics: Option<&AllDynamics>,
        input: &Tap,
        samples: usize,
    ) {
        if wanted.is_b != self.now.is_b {
            std::mem::swap(&mut self.dynamics, &mut self.other_dynamics);
            if self.auto.switch_version() {
                self.dynamics = self.other_dynamics;
            }
        }
        self.now = wanted;
        self.is_listening |= wanted.is_on;
        if wanted.is_on {
            self.auto.set_bands(bands.map(|band| band.settings));
            if let Some(dynamics) = dynamics {
                self.follow_dynamics(dynamics);
            }
        }
        if self.is_listening {
            self.look(input, samples);
        }
        self.move_gain(samples);
    }

    fn move_gain(&mut self, samples: usize) {
        let target = self.target_db();
        let distance = target - self.gain_db;
        if distance.abs() < ARRIVED {
            self.gain_db = target;
        } else {
            let time = if distance < 0.0 { FALL_TIME } else { RISE_TIME };
            let seconds = samples as f64 / self.sample_rate;
            self.gain_db += distance * (1.0 - (-seconds / time).exp());
        }
        self.gain.glide(10f64.powf(self.gain_db / 20.0), samples);
    }

    fn target_db(&mut self) -> f64 {
        if self.now.is_on {
            self.auto.gain_db()
        } else {
            0.0
        }
    }

    fn follow_dynamics(&mut self, dynamics: &AllDynamics) {
        self.auto
            .set_measuring(dynamics.iter().any(Option::is_some));
        if *dynamics != self.dynamics {
            self.dynamics = *dynamics;
            self.auto.doubt_measurements();
            if self.auto.is_guessing() {
                let first_look = (FIRST_LOOK * self.sample_rate) as usize;
                self.wait = self.wait.min(first_look);
            }
        }
    }

    fn look(&mut self, input: &Tap, samples: usize) {
        match self.wait.checked_sub(samples) {
            Some(left) => self.wait = left,
            None => {
                self.wait = self.auto.interval();
                self.auto
                    .listen(|channel, samples| input.read(channel, samples));
            }
        }
    }

    /// The gain for the next sample, as a multiplier.
    #[inline]
    pub fn next(&mut self) -> f64 {
        self.gain.next()
    }

    /// Takes note of one sample before and after the bands.
    #[inline]
    pub fn measure(&mut self, before: [f64; 2], after: [f64; 2]) {
        if self.now.is_on {
            self.auto.measure(before, after);
        }
    }

    /// Jumps straight to the gain that it was moving to.
    pub fn finish(&mut self) {
        self.gain_db = self.target_db();
        self.gain = Ramp::at(10f64.powf(self.gain_db / 20.0));
    }

    /// The gain now. `None` if it is turned off.
    pub fn shown(&self) -> Option<f64> {
        self.now.is_on.then_some(self.gain_db)
    }
}
