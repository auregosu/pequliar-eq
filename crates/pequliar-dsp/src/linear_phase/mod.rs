// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! An EQ that delays every frequency equally, which is called linear phase.
//!
//! A biquad delays the frequencies around its centre more than others. This one works
//! differently: it is a list of numbers, the impulse response, that is the same forwards and
//! backwards. Each output sample is the sum of all recent input samples, multiplied by these
//! numbers. The delay is then the same for every frequency: half the length of the list.
//!
//! `designer.rs` works out the impulse response, and `convolver.rs` runs it. Both work on
//! blocks of samples. This file decides when they do what.

use std::collections::VecDeque;

use realfft::RealFftPlanner;

use crate::{filter::Shape, state::EqState};
use convolver::{Convolver, Response};
use designer::Designer;

mod convolver;
mod designer;

/// The samples in a block, at normal sample rates.
const BLOCK: usize = 1_024;
/// Settings are used exactly when the sound that they belong to comes out, but never later
/// than this many blocks. Otherwise the user would have to wait too long to hear a change.
const MOST_BLOCKS_TO_WAIT: usize = 8;

/// Runs all bands together.
pub struct LinearPhase {
    sizes: Sizes,
    convolver: Convolver,
    designer: Designer,
    response: Response,
    /// The next response, while `designer` works on it. Otherwise it is unused.
    next: Response,
    /// What it should do now, and at the end of the last few blocks.
    state: EqState,
    history: VecDeque<EqState>,
    /// The block that is being played, for both channels.
    output: [Vec<f64>; 2],
    /// Where in the block it is now.
    position: usize,
}

#[derive(Debug, Clone, Copy)]
struct Sizes {
    sample_rate: f64,
    /// The samples in a block.
    block: usize,
    /// How many blocks the impulse response is long.
    parts: usize,
}

impl Sizes {
    fn new(length: usize, sample_rate: f64) -> Self {
        // Twice the rate takes twice the samples for the same time.
        let times = match sample_rate {
            ..80_000.0 => 1,
            ..160_000.0 => 2,
            _ => 4,
        };
        Self {
            sample_rate,
            block: BLOCK * times,
            parts: length / BLOCK,
        }
    }

    fn length(&self) -> usize {
        self.block * self.parts
    }

    /// The number of frequencies in the spectrum of a block.
    fn bins(&self) -> usize {
        self.block + 1
    }

    fn latency(&self) -> usize {
        self.length() / 2 + self.block
    }

    fn blocks_to_wait(&self) -> usize {
        (self.parts / 2).min(MOST_BLOCKS_TO_WAIT)
    }
}

impl LinearPhase {
    /// `length` is the number of samples in the impulse response at 44.1 or 48 kHz: a power
    /// of two, and at least 4096. Higher rates need more samples. A longer one is more exact
    /// at low frequencies and for narrow bands.
    ///
    /// This allocates memory, but nothing else does.
    pub fn new(length: usize, sample_rate: f64) -> Self {
        let sizes = Sizes::new(length, sample_rate);
        let mut planner = RealFftPlanner::new();
        let mut linear = Self {
            sizes,
            convolver: Convolver::new(sizes, &mut planner),
            designer: Designer::new(sizes, &mut planner),
            response: Response::new(sizes),
            next: Response::new(sizes),
            state: EqState::default(),
            history: vec![EqState::default(); sizes.blocks_to_wait()].into(),
            output: std::array::from_fn(|_| vec![0.0; sizes.block]),
            position: 0,
        };
        linear.reset();
        linear
    }

    /// How many samples the output is behind the input.
    pub fn latency(&self) -> usize {
        self.sizes.latency()
    }

    /// The length that [`Self::new`] would choose for the impulse response.
    pub fn length_of(length: usize, sample_rate: f64) -> usize {
        Sizes::new(length, sample_rate).length()
    }

    /// The latency that [`Self::new`] would give.
    pub fn latency_of(length: usize, sample_rate: f64) -> usize {
        Sizes::new(length, sample_rate).latency()
    }

    /// How many samples it takes until a change of the bands can be heard. This is less than
    /// the latency for very long impulse responses.
    pub fn reaction_time(&self) -> usize {
        (self.sizes.blocks_to_wait() + 1) * self.sizes.block
    }

    /// Changes the bands. The sound changes gradually, over one block.
    pub fn set_state(&mut self, state: &EqState) {
        self.state.clone_from(state);
        // Changing only the phase is just what this EQ can't do.
        let changes_level = |shape| shape != Shape::AllPass;
        self.state
            .bands
            .retain(|band| changes_level(band.settings.filter.shape));
    }

    /// What can be heard now, or what the sound is fading to. This is later than
    /// [`Self::set_state`].
    pub fn heard_state(&self) -> &EqState {
        &self.response.state
    }

    /// How many samples [`Self::heard_state`] certainly stays the same for.
    pub fn rest_of_block(&self) -> usize {
        self.sizes.block - self.position
    }

    /// Forgets all past audio and jumps straight to the current bands.
    pub fn reset(&mut self) {
        self.convolver.reset();
        self.output.iter_mut().for_each(|output| output.fill(0.0));
        self.position = 0;
        for state in &mut self.history {
            state.clone_from(&self.state);
        }
        self.designer.start(&mut self.response, &self.state);
        while !self.designer.take_done() {
            self.designer.step(&mut self.response);
        }
    }

    /// Filters one left and right sample.
    #[inline]
    pub fn process(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let position = self.position;
        let output = [self.output[0][position], self.output[1][position]];
        self.convolver.set_input(position, frame);
        self.position += 1;
        if self
            .position
            .is_multiple_of(self.sizes.block / designer::STEPS)
        {
            self.designer.step(&mut self.next);
        }
        if self.position == self.sizes.block {
            self.position = 0;
            self.next_block();
        }
        output
    }

    /// Turns the block that has just arrived into the one to play next.
    fn next_block(&mut self) {
        self.convolver.transform_input();
        let is_new = self.designer.take_done();
        for (channel, output) in self.output.iter_mut().enumerate() {
            output.copy_from_slice(self.convolver.convolve(&self.response, channel));
            if is_new {
                // Fade from the old response to the new one.
                let new = self.convolver.convolve(&self.next, channel);
                for (index, (output, new)) in output.iter_mut().zip(new).enumerate() {
                    let amount = (index + 1) as f64 / self.sizes.block as f64;
                    *output += (new - *output) * amount;
                }
            }
        }
        if is_new {
            std::mem::swap(&mut self.response, &mut self.next);
        }

        self.history.pop_front();
        self.history.push_back(self.state.clone());
        // Half of the impulse response lies before its middle. So the sound that comes out
        // once the next response is done was here some blocks ago, and needs the settings of
        // that time.
        let state = &self.history[self.designer.blocks() - 1];
        if !self.designer.is_busy() && *state != self.response.state {
            self.designer.start(&mut self.next, state);
        }
    }
}
