// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs an impulse response that is thousands of samples long.
//!
//! Multiplying every input sample with every number of the response would take far too long.
//! After a Fourier transform, it takes only one multiplication per frequency. The input
//! arrives in blocks, and so the response is cut into parts that are as long as a block.
//! This is called uniformly partitioned convolution, with overlap-save: every transform
//! covers two blocks, and only the second half of the result is used. See Wefers and
//! Vorländer, "Optimal Filter Partitions for Real-Time FIR Filtering Using Uniformly-
//! Partitioned FFT-Based Convolution in the Frequency-Domain", DAFx-11 (2011):
//! <https://www.dafx.de/paper-archive/2011/Papers/74_e.pdf>

use std::sync::Arc;

use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex};

use super::Sizes;
use crate::{
    band::Placement,
    state::{BandState, EqState},
};

pub(super) struct Convolver {
    sizes: Sizes,
    forward: Arc<dyn RealToComplex<f64>>,
    backward: Arc<dyn ComplexToReal<f64>>,
    scratch: Vec<Complex<f64>>,
    /// The last block and the one that is arriving, for both channels.
    input: [Vec<f64>; 2],
    /// The spectra of the latest blocks. This is a ring, so the oldest one makes place for
    /// the newest one.
    spectra: [Vec<Complex<f64>>; 2],
    newest: usize,
    sum: Vec<Complex<f64>>,
    time: Vec<f64>,
}

impl Convolver {
    pub fn new(sizes: Sizes, planner: &mut RealFftPlanner<f64>) -> Self {
        let forward = planner.plan_fft_forward(2 * sizes.block);
        let backward = planner.plan_fft_inverse(2 * sizes.block);
        let silence = Complex::default();
        let scratch = forward.get_scratch_len().max(backward.get_scratch_len());
        Self {
            sizes,
            forward,
            backward,
            scratch: vec![silence; scratch],
            input: std::array::from_fn(|_| vec![0.0; 2 * sizes.block]),
            spectra: std::array::from_fn(|_| vec![silence; sizes.parts * sizes.bins()]),
            newest: 0,
            sum: vec![silence; sizes.bins()],
            time: vec![0.0; 2 * sizes.block],
        }
    }

    /// Forgets all past audio.
    pub fn reset(&mut self) {
        for (input, spectra) in self.input.iter_mut().zip(&mut self.spectra) {
            input.fill(0.0);
            spectra.fill(Complex::default());
        }
    }

    /// Sets a left and right sample of the block that is arriving.
    #[inline]
    pub fn set_input(&mut self, position: usize, frame: [f64; 2]) {
        for (input, sample) in self.input.iter_mut().zip(frame) {
            input[self.sizes.block + position] = sample;
        }
    }

    /// Call this once a block has arrived.
    pub fn transform_input(&mut self) {
        let bins = self.sizes.bins();
        self.newest = (self.newest + 1) % self.sizes.parts;
        for (input, spectra) in self.input.iter_mut().zip(&mut self.spectra) {
            self.time.copy_from_slice(input);
            input.copy_within(self.sizes.block.., 0);
            let spectrum = &mut spectra[self.newest * bins..][..bins];
            // The lengths always fit.
            let _ = self
                .forward
                .process_with_scratch(&mut self.time, spectrum, &mut self.scratch);
        }
    }

    /// Works out a block for one channel of the output.
    pub fn convolve(&mut self, response: &Response, channel: usize) -> &[f64] {
        let Sizes { block, parts, .. } = self.sizes;
        let bins = self.sizes.bins();
        self.sum.fill(Complex::default());
        for (path, from) in response.paths.leading_to(channel) {
            // The newest block goes with the first part of the response.
            for (age, part) in response.spectra[path].chunks_exact(bins).enumerate() {
                let place = (self.newest + parts - age) % parts;
                let spectrum = &self.spectra[from][place * bins..][..bins];
                for ((sum, x), h) in self.sum.iter_mut().zip(spectrum).zip(part) {
                    *sum += x * h;
                }
            }
        }
        // These are real by definition, but not after rounding.
        self.sum[0].im = 0.0;
        self.sum[block].im = 0.0;
        // The lengths always fit.
        let _ =
            self.backward
                .process_with_scratch(&mut self.sum, &mut self.time, &mut self.scratch);
        &self.time[block..]
    }
}

/// An impulse response for each path from an input to an output, ready to use.
pub(super) struct Response {
    /// What it was made for.
    pub state: EqState,
    pub paths: Paths,
    /// The spectrum of each part of the response of each path.
    pub spectra: [Vec<Complex<f64>>; 4],
}

impl Response {
    pub fn new(sizes: Sizes) -> Self {
        let silence = vec![Complex::default(); sizes.parts * sizes.bins()];
        Self {
            state: EqState::default(),
            paths: Paths::Same,
            spectra: std::array::from_fn(|_| silence.clone()),
        }
    }
}

/// Which ways the sound takes from the inputs to the outputs. Fewer paths take less time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Paths {
    /// Both channels go through the same filter.
    Same,
    /// Each channel goes through its own.
    Separate,
    /// Bands on mid or side also send some of each channel to the other.
    Mixed,
}

// The paths by number. `Same` has only the first, and `Separate` two.
pub(super) const LEFT: usize = 0;
pub(super) const RIGHT: usize = 1;
const RIGHT_TO_LEFT: usize = 2;
const LEFT_TO_RIGHT: usize = 3;

impl Paths {
    pub fn of(bands: &[BandState]) -> Self {
        let any = |one: Placement, other: Placement| {
            bands
                .iter()
                .any(|band| [one, other].contains(&band.settings.placement))
        };
        if any(Placement::Mid, Placement::Side) {
            Self::Mixed
        } else if any(Placement::Left, Placement::Right) {
            Self::Separate
        } else {
            Self::Same
        }
    }

    pub fn count(self) -> usize {
        match self {
            Self::Same => 1,
            Self::Separate => 2,
            Self::Mixed => 4,
        }
    }

    /// The paths to an output channel, each with the channel that it comes from.
    fn leading_to(self, channel: usize) -> impl Iterator<Item = (usize, usize)> {
        let straight = match self {
            Self::Same => LEFT,
            Self::Separate | Self::Mixed => [LEFT, RIGHT][channel],
        };
        let across = [RIGHT_TO_LEFT, LEFT_TO_RIGHT][channel];
        let across = (self == Self::Mixed).then_some((across, 1 - channel));
        std::iter::once((straight, channel)).chain(across)
    }
}
