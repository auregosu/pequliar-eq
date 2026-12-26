// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Works out the impulse response for some bands.
//!
//! This is the frequency sampling method, a common way to design FIR filters: take the
//! wanted gain at many frequencies, turn that into an impulse response with an inverse
//! Fourier transform, and fade out both ends of it.

use std::{f64::consts::FRAC_PI_2, sync::Arc};

use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex};

use super::{
    Sizes,
    convolver::{LEFT, Paths, RIGHT, Response},
};
use crate::{band::BandSettings, filter::phi1, state::EqState};

/// Working out an impulse response is spread over this many steps per block. Doing it all
/// at once could take longer than the DAW allows.
pub(super) const STEPS: usize = 64;
/// How much of an impulse response, in blocks, can be worked out during one block. For
/// longer ones, changes take effect less often.
const PARTS_PER_BLOCK: usize = 16;
/// How many frequencies to work out in one go.
const CHUNK: usize = 512;

/// A small piece of the work.
enum Job {
    /// Works out what a band does, for one [`CHUNK`] of the frequencies.
    Gains { band: usize, chunk: usize },
    /// Turns the gains of a path into an impulse response.
    ImpulseResponse { path: usize },
    /// Gets one part of that ready for the convolver.
    Part { path: usize, part: usize },
}

/// Works out a [`Response`] in small steps.
pub(super) struct Designer {
    sizes: Sizes,
    /// Makes a whole impulse response.
    backward: Arc<dyn ComplexToReal<f64>>,
    /// Transforms one part of it.
    forward: Arc<dyn RealToComplex<f64>>,
    scratch: Vec<Complex<f64>>,
    /// See [`phi1`], for every frequency.
    phi1: Vec<f64>,
    /// Fades out both ends of the impulse response.
    window: Vec<f64>,
    /// The gain of each path at every frequency.
    gains: [Vec<f64>; 4],
    spectrum: Vec<Complex<f64>>,
    impulse_response: Vec<f64>,
    part: Vec<f64>,

    jobs_done: usize,
    jobs: usize,
    /// `None` while there is nothing to work on.
    steps_left: Option<usize>,
}

impl Designer {
    pub fn new(sizes: Sizes, planner: &mut RealFftPlanner<f64>) -> Self {
        let length = sizes.length();
        let backward = planner.plan_fft_inverse(length);
        let forward = planner.plan_fft_forward(2 * sizes.block);
        let scratch = forward.get_scratch_len().max(backward.get_scratch_len());
        let bins = length / 2 + 1;
        let phi1 = |bin| phi1(std::f64::consts::TAU * bin as f64 / length as f64);
        Self {
            sizes,
            backward,
            forward,
            scratch: vec![Complex::default(); scratch],
            phi1: (0..bins).map(phi1).collect(),
            window: (0..length)
                .map(|n| tukey(n as f64 / length as f64))
                .collect(),
            gains: std::array::from_fn(|_| vec![0.0; bins]),
            spectrum: vec![Complex::default(); bins],
            impulse_response: vec![0.0; length],
            part: vec![0.0; 2 * sizes.block],
            jobs_done: 0,
            jobs: 0,
            steps_left: None,
        }
    }

    /// How many blocks it takes to work out an impulse response.
    pub fn blocks(&self) -> usize {
        self.sizes.parts.div_ceil(PARTS_PER_BLOCK)
    }

    pub fn is_busy(&self) -> bool {
        self.steps_left.is_some()
    }

    /// Starts to work on `response`. The next steps have to get the same one.
    pub fn start(&mut self, response: &mut Response, state: &EqState) {
        response.state.clone_from(state);
        response.paths = Paths::of(&state.bands);
        let paths = response.paths.count();
        for path in 0..paths {
            let is_straight = path == LEFT || path == RIGHT;
            self.gains[path].fill(if is_straight { 1.0 } else { 0.0 });
        }
        self.jobs = state.bands.len() * self.chunks() + paths * (1 + self.sizes.parts);
        self.jobs_done = 0;
        self.steps_left = Some(STEPS * self.blocks());
    }

    /// Does an equal amount of the work each time, if there is any.
    pub fn step(&mut self, response: &mut Response) {
        let Some(steps) = self.steps_left.filter(|steps| *steps > 0) else {
            return;
        };
        for _ in 0..(self.jobs - self.jobs_done).div_ceil(steps) {
            match self.job(self.jobs_done, response) {
                Job::Gains { band, chunk } => {
                    let settings = response.state.bands[band].with_dynamics();
                    self.add_band(&settings, response.paths, chunk);
                }
                Job::ImpulseResponse { path } => self.make_impulse_response(path),
                Job::Part { path, part } => {
                    let bins = self.sizes.bins();
                    let spectrum = &mut response.spectra[path][part * bins..][..bins];
                    self.transform_part(part, spectrum);
                }
            }
            self.jobs_done += 1;
        }
        self.steps_left = Some(steps - 1);
    }

    /// Returns whether the response is done. The next call returns `false` again.
    pub fn take_done(&mut self) -> bool {
        self.steps_left.take_if(|steps| *steps == 0).is_some()
    }

    fn chunks(&self) -> usize {
        self.phi1.len().div_ceil(CHUNK)
    }

    /// First come all bands, then one path after another.
    fn job(&self, number: usize, response: &Response) -> Job {
        let chunks = self.chunks();
        let Some(number) = number.checked_sub(response.state.bands.len() * chunks) else {
            return Job::Gains {
                band: number / chunks,
                chunk: number % chunks,
            };
        };
        let jobs_per_path = 1 + self.sizes.parts;
        let path = number / jobs_per_path;
        match number % jobs_per_path {
            0 => Job::ImpulseResponse { path },
            part => Job::Part {
                path,
                part: part - 1,
            },
        }
    }

    /// Lets the sound of all paths also go through this band.
    fn add_band(&mut self, settings: &BandSettings, paths: Paths, chunk: usize) {
        let bins = chunk * CHUNK..((chunk + 1) * CHUNK).min(self.phi1.len());
        let cascade = settings.filter.design(self.sizes.sample_rate);
        let matrix = |phi1: &f64| {
            let gain = cascade.squared_gain(*phi1).sqrt();
            settings.placement.matrix(gain)
        };
        let matrices = self.phi1[bins.clone()].iter().map(matrix);
        let [left, right, right_to_left, left_to_right] =
            self.gains.each_mut().map(|gains| &mut gains[bins.clone()]);
        match paths {
            Paths::Same => {
                for ([[gain, _], _], left) in matrices.zip(left) {
                    *left *= gain;
                }
            }
            Paths::Separate => {
                for (([[to_left, _], [_, to_right]], left), right) in matrices.zip(left).zip(right)
                {
                    *left *= to_left;
                    *right *= to_right;
                }
            }
            Paths::Mixed => {
                let from_left = left.iter_mut().zip(left_to_right);
                let from_right = right_to_left.iter_mut().zip(right);
                for ((matrix, from_left), from_right) in matrices.zip(from_left).zip(from_right) {
                    for (to_left, to_right) in [from_left, from_right] {
                        let [new_left, new_right] =
                            matrix.map(|[left, right]| left * *to_left + right * *to_right);
                        (*to_left, *to_right) = (new_left, new_right);
                    }
                }
            }
        }
    }

    fn make_impulse_response(&mut self, path: usize) {
        let length = self.sizes.length();
        for (bin, gain) in self.spectrum.iter_mut().zip(&self.gains[path]) {
            // No imaginary part means no change of phase.
            *bin = Complex::new(gain / length as f64, 0.0);
        }
        // The lengths always fit.
        let _ = self.backward.process_with_scratch(
            &mut self.spectrum,
            &mut self.impulse_response,
            &mut self.scratch,
        );
        // The transform puts the middle at the start, and what comes before it at the end.
        self.impulse_response.rotate_left(length / 2);
        for (sample, window) in self.impulse_response.iter_mut().zip(&self.window) {
            *sample *= window;
        }
    }

    fn transform_part(&mut self, part: usize, spectrum: &mut [Complex<f64>]) {
        let block = self.sizes.block;
        // The transforms of the audio multiply everything by their length.
        let scale = 1.0 / (2 * block) as f64;
        let samples = &self.impulse_response[part * block..][..block];
        for (place, sample) in self.part.iter_mut().zip(samples) {
            *place = sample * scale;
        }
        self.part[block..].fill(0.0);
        // The lengths always fit.
        let _ = self
            .forward
            .process_with_scratch(&mut self.part, spectrum, &mut self.scratch);
    }
}

/// A Tukey window, for a point between 0 and 1. The middle half stays as it is, and the ends
/// fade out. A sudden end would add ripples to the curve, but fading out more would flatten
/// narrow bands.
fn tukey(at: f64) -> f64 {
    let from_middle = (2.0 * at - 1.0).abs();
    let faded = (2.0 * from_middle - 1.0).max(0.0);
    (faded * FRAC_PI_2).cos().powi(2)
}
