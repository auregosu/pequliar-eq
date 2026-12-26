// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Linear phase, together with everything else that has to wait for it.

use std::collections::VecDeque;

use pequliar_dsp::{EqState, LinearPhase};

/// Dynamic bands need a new impulse response many times per second. With longer ones than
/// this, the gain would lag behind the sound.
pub const LONGEST_WITH_DYNAMICS: usize = 16_384;

/// Runs the bands with linear phase, and delays everything else just as long.
pub struct LinearMode {
    length: usize,
    sample_rate: f64,
    bands: LinearPhase,
    /// The latest moments, from the oldest one that is still needed to now.
    past: VecDeque<Moment>,
}

/// Everything that has to be delayed for one sample.
#[derive(Debug, Clone, Copy, Default)]
struct Moment {
    /// The sound before the EQ.
    input: [f64; 2],
    mix: Mix,
}

/// How to put the sound before and after the bands together for one sample.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mix {
    /// What to multiply the sound after the bands with.
    pub gain: f64,
    /// How much of the EQ to hear, from 0 (bypassed) to 1.
    pub amount: f64,
}

impl LinearMode {
    /// `length` is the length of the impulse response, as in [`LinearPhase::new`]. This
    /// allocates memory and takes a while, so keep it away from the audio thread.
    pub fn new(length: usize, sample_rate: f64) -> Self {
        let bands = LinearPhase::new(length, sample_rate);
        Self {
            length,
            sample_rate,
            past: vec![Moment::default(); bands.latency() + 1].into(),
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

    pub fn set_state(&mut self, state: &EqState) {
        self.bands.set_state(state);
    }

    /// See [`LinearPhase::heard_state`].
    pub fn heard_state(&self) -> &EqState {
        self.bands.heard_state()
    }

    /// See [`LinearPhase::rest_of_block`].
    pub fn rest_of_block(&self) -> usize {
        self.bands.rest_of_block()
    }

    /// Forgets all past audio and jumps straight to the current bands.
    pub fn reset(&mut self) {
        self.bands.reset();
        self.past.make_contiguous().fill(Moment::default());
    }

    /// Runs the bands on `input`, which goes to `output`. Replaces `input` and `mixes` with
    /// the earlier ones that belong to that.
    pub fn process(&mut self, input: &mut [[f64; 2]], output: &mut [[f64; 2]], mixes: &mut [Mix]) {
        // The knobs react faster than the sound if it is delayed very long.
        let last_mix = self.bands.latency() - self.bands.reaction_time();
        for ((input, output), mix) in input.iter_mut().zip(output).zip(mixes) {
            *output = self.bands.process(*input);
            self.past.pop_front();
            self.past.push_back(Moment {
                input: *input,
                mix: *mix,
            });
            *input = self.past[0].input;
            *mix = self.past[last_mix].mix;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_waits_for_the_bands() {
        let mut linear = LinearMode::new(4_096, 48_000.0);
        let latency = linear.latency();
        for n in 0..3 * latency {
            let (mut input, mut output) = ([[n as f64, -(n as f64)]], [[0.0; 2]]);
            let mix = |n: f64| Mix {
                gain: n,
                amount: -n,
            };
            let mut mixes = [mix(n as f64)];
            linear.process(&mut input, &mut output, &mut mixes);
            let expected = n.saturating_sub(latency) as f64;
            assert_eq!(input, [[expected, -expected]]);
            assert_eq!(mixes, [mix(expected)]);
            assert!((output[0][0] - expected).abs() < 1e-6);
        }
    }
}
