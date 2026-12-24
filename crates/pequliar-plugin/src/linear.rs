// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Linear phase, together with everything else that has to wait for it.

use std::sync::Mutex;

use pequliar_dsp::{LinearPhase, MovedBand};

use crate::{auto_gain::Wanted, params::BAND_COUNT, shared::lock};

/// Dynamic bands need a new impulse response many times per second. With longer
/// ones than this, the gain would lag behind the sound.
pub const LONGEST_WITH_DYNAMICS: usize = 16_384;

/// Everything that has to be delayed for one sample.
#[derive(Debug, Clone, Copy, Default)]
struct Moment {
    /// The sound before the EQ.
    input: [f64; 2],
    mix: Mix,
    /// `None` before the first sound.
    auto_gain: Option<Wanted>,
}

/// How to put the sound before and after the bands together for one sample.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mix {
    /// What to multiply the sound after the bands with.
    pub gain: f64,
    /// How much of the EQ to hear, from 0 (bypassed) to 1.
    pub amount: f64,
}

/// Runs the bands with linear phase, and delays everything else just as long.
pub struct Linear {
    length: usize,
    sample_rate: f64,
    bands: LinearPhase,
    /// A ring of the latest moments.
    past: Vec<Moment>,
    position: usize,
}

impl Linear {
    /// `length` is the length of the impulse response, as in
    /// [`LinearPhase::new`]. This allocates memory, so keep it away from the
    /// audio thread.
    pub fn new(length: usize, sample_rate: f64) -> Self {
        let bands = LinearPhase::new(length, sample_rate, BAND_COUNT);
        Self {
            length,
            sample_rate,
            past: vec![Moment::default(); bands.latency() + 1],
            position: 0,
            bands,
        }
    }

    pub fn length(&self) -> usize {
        self.length
    }

    pub fn is_for(&self, length: usize, sample_rate: f64) -> bool {
        self.length == length && self.sample_rate == sample_rate
    }

    pub fn latency(&self) -> usize {
        self.bands.latency()
    }

    pub fn set_bands(&mut self, bands: impl IntoIterator<Item = MovedBand>) {
        self.bands.set_bands(bands);
    }

    /// See [`LinearPhase::heard_bands`].
    pub fn heard_bands(&self) -> impl Iterator<Item = &MovedBand> {
        self.bands.heard_bands()
    }

    /// Forgets all past audio and jumps straight to the current bands.
    pub fn reset(&mut self) {
        self.bands.reset();
        self.past.fill(Moment::default());
    }

    /// The auto gain that belongs to what can be heard now. `None` before the first
    /// sound.
    pub fn heard_auto_gain(&self) -> Option<Wanted> {
        self.heard().auto_gain
    }

    /// The moment with the settings that can be heard now. The knobs react faster
    /// than the sound if it is delayed very long.
    fn heard(&self) -> Moment {
        self.ago(self.bands.reaction_time())
    }

    fn ago(&self, samples: usize) -> Moment {
        let position = self.position + self.past.len() - samples;
        self.past[position % self.past.len()]
    }

    /// Runs the bands on `input`, which goes to `wet`. Replaces `input` and `mixes`
    /// with the earlier ones that belong to that.
    pub fn process(
        &mut self,
        input: &mut [[f64; 2]],
        wet: &mut [[f64; 2]],
        mixes: &mut [Mix],
        auto_gain: Wanted,
    ) {
        for ((input, wet), mix) in input.iter_mut().zip(wet).zip(mixes) {
            self.past[self.position] = Moment {
                input: *input,
                mix: *mix,
                auto_gain: Some(auto_gain),
            };
            *wet = self.bands.process(*input);
            *input = self.ago(self.bands.latency()).input;
            *mix = self.heard().mix;
            self.position = (self.position + 1) % self.past.len();
        }
    }
}

/// Passes [`Linear`]s between the audio thread, which may not allocate memory,
/// and a background thread, which may.
#[derive(Default)]
pub struct Workshop {
    ready: Mutex<Option<Box<Linear>>>,
    old: Mutex<Option<Box<Linear>>>,
}

/// What the audio thread can ask for.
#[derive(Debug, Clone, Copy)]
pub enum Task {
    Build { length: usize, sample_rate: f64 },
    CleanUp,
}

impl Workshop {
    /// Only for the background thread.
    pub fn run(&self, task: Task) {
        match task {
            Task::Build {
                length,
                sample_rate,
            } => {
                let linear = Box::new(Linear::new(length, sample_rate));
                *lock(&self.ready) = Some(linear);
            }
            Task::CleanUp => drop(lock(&self.old).take()),
        }
    }

    /// Never waits. If the background thread is just putting something here, the
    /// audio thread gets it next time.
    pub fn take(&self, length: usize, sample_rate: f64) -> Option<Box<Linear>> {
        let mut ready = self.ready.try_lock().ok()?;
        ready.take_if(|linear| linear.is_for(length, sample_rate))
    }

    /// Never waits. Gives `old` back if there is no place for it now.
    pub fn give_back(&self, old: Box<Linear>) -> Option<Box<Linear>> {
        match self.old.try_lock() {
            Ok(mut place) if place.is_none() => {
                *place = Some(old);
                None
            }
            _ => Some(old),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unprocessed_sound_waits_for_the_bands() {
        let mut linear = Linear::new(4_096, 48_000.0);
        let latency = linear.latency();
        for n in 0..3 * latency {
            let (mut input, mut wet) = ([[n as f64, -(n as f64)]], [[0.0; 2]]);
            let mix = |n: f64| Mix {
                gain: n,
                amount: -n,
            };
            let mut mixes = [mix(n as f64)];
            linear.process(&mut input, &mut wet, &mut mixes, Wanted::default());
            let expected = n.saturating_sub(latency) as f64;
            assert_eq!(input, [[expected, -expected]]);
            assert_eq!(mixes, [mix(expected)]);
            assert!((wet[0][0] - expected).abs() < 1e-6);
        }
    }
}
