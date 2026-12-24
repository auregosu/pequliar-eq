// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! An EQ that delays every frequency equally, which is called linear phase.
//!
//! A biquad delays the frequencies around its centre more than others. This one
//! works differently: it is a list of numbers, the impulse response, that is the
//! same forwards and backwards. Each output sample is the sum of all recent
//! input samples, multiplied by these numbers. The delay is then the same for
//! every frequency: half the length of the list.
//!
//! The list is thousands of numbers long, so doing that directly would take far
//! too long. After a Fourier transform, it takes only one multiplication per
//! frequency. The input arrives in blocks, and so the list is cut into parts
//! that are as long as a block.

use std::{collections::VecDeque, f64::consts::FRAC_PI_2, sync::Arc};

use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex};

use crate::{
    band::{BandSettings, MovedBand, Placement},
    biquad::half_sine,
    filter::Shape,
};

/// The samples in a block, at normal sample rates.
const BLOCK: usize = 1_024;
/// Working out a new impulse response is spread over this many steps per block.
/// Doing it all at once could take longer than the DAW allows.
const STEPS: usize = 64;
/// How much of an impulse response, in blocks, can be worked out during one
/// block. For longer ones, changes take effect less often.
const PARTS_PER_BLOCK: usize = 16;
/// Settings are used exactly when the sound that they belong to comes out, but
/// never later than this many blocks. Otherwise the user would have to wait too
/// long to hear a change.
const MOST_BLOCKS_TO_WAIT: usize = 8;
/// How many frequencies to work out in one go.
const CHUNK: usize = 512;

/// Runs all bands together.
pub struct LinearPhase {
    sizes: Sizes,
    forward: Arc<dyn RealToComplex<f64>>,
    backward: Arc<dyn ComplexToReal<f64>>,
    scratch: Vec<Complex<f64>>,
    /// The last block and the one that is arriving, for both channels.
    input: [Vec<f64>; 2],
    /// The block that is being played.
    output: [Vec<f64>; 2],
    /// Where in the block it is now.
    position: usize,
    /// The spectra of the latest blocks. This is a ring, so the oldest one makes
    /// place for the newest one.
    spectra: [Vec<Complex<f64>>; 2],
    newest: usize,
    sum: Vec<Complex<f64>>,
    time: Vec<f64>,

    filter: Filter,
    /// The next filter, while `designer` works on it. Otherwise it is unused.
    next: Filter,
    designer: Designer,
    /// The bands now, and at the end of the last few blocks.
    bands: Vec<MovedBand>,
    history: VecDeque<Vec<MovedBand>>,
}

#[derive(Debug, Clone, Copy)]
struct Sizes {
    sample_rate: f64,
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

    /// How many blocks it takes to work out an impulse response.
    fn blocks_to_design(&self) -> usize {
        self.parts.div_ceil(PARTS_PER_BLOCK)
    }
}

impl LinearPhase {
    /// `length` is the number of samples in the impulse response at 44.1 or 48
    /// kHz: a power of two, and at least 4096. Higher rates need more samples. A
    /// longer one is more exact at low frequencies and for narrow bands.
    ///
    /// This allocates memory, but nothing else does.
    pub fn new(length: usize, sample_rate: f64, most_bands: usize) -> Self {
        let sizes = Sizes::new(length, sample_rate);
        let mut planner = RealFftPlanner::new();
        let forward = planner.plan_fft_forward(2 * sizes.block);
        let backward = planner.plan_fft_inverse(2 * sizes.block);
        let silence = Complex::default();
        let scratch = forward.get_scratch_len().max(backward.get_scratch_len());
        let spectrum = || vec![silence; sizes.parts * sizes.bins()];
        let mut linear = Self {
            sizes,
            scratch: vec![silence; scratch],
            input: std::array::from_fn(|_| vec![0.0; 2 * sizes.block]),
            output: std::array::from_fn(|_| vec![0.0; sizes.block]),
            position: 0,
            spectra: [spectrum(), spectrum()],
            newest: 0,
            sum: vec![silence; sizes.bins()],
            time: vec![0.0; 2 * sizes.block],
            filter: Filter::new(&sizes, most_bands),
            next: Filter::new(&sizes, most_bands),
            designer: Designer::new(sizes, &mut planner, forward.clone()),
            bands: Vec::with_capacity(most_bands),
            history: (0..sizes.blocks_to_wait())
                .map(|_| Vec::with_capacity(most_bands))
                .collect(),
            forward,
            backward,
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

    /// How many samples it takes until a change of the bands can be heard. This
    /// is less than the latency for very long impulse responses.
    pub fn reaction_time(&self) -> usize {
        (self.sizes.blocks_to_wait() + 1) * self.sizes.block
    }

    /// Changes the bands. The sound changes gradually, over one block.
    pub fn set_bands(&mut self, bands: impl IntoIterator<Item = MovedBand>) {
        self.bands.clear();
        // Changing only the phase is just what this EQ can't do.
        let bands = bands
            .into_iter()
            .filter(|band| band.settings.0.shape != Shape::AllPass);
        self.bands.extend(bands);
    }

    /// The bands that can be heard now, or that the sound is fading to. This is
    /// later than [`Self::set_bands`].
    pub fn heard_bands(&self) -> impl Iterator<Item = &MovedBand> {
        self.filter.bands.iter()
    }

    /// Forgets all past audio and jumps straight to the current bands.
    pub fn reset(&mut self) {
        for channel in 0..2 {
            self.input[channel].fill(0.0);
            self.output[channel].fill(0.0);
            self.spectra[channel].fill(Complex::default());
        }
        self.position = 0;
        for bands in &mut self.history {
            bands.clone_from(&self.bands);
        }
        self.designer.start(&mut self.filter, &self.bands);
        while !self.designer.take_done() {
            self.designer.step(&mut self.filter);
        }
    }

    /// Filters one left and right sample.
    #[inline]
    pub fn process(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let position = self.position;
        let output = [self.output[0][position], self.output[1][position]];
        for (input, sample) in self.input.iter_mut().zip(frame) {
            input[self.sizes.block + position] = sample;
        }
        self.position += 1;
        if self.position.is_multiple_of(self.sizes.block / STEPS) {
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
        self.add_spectra();
        let is_new = self.designer.take_done();
        for channel in 0..2 {
            self.run(channel, false);
            let block = self.sizes.block;
            self.output[channel].copy_from_slice(&self.time[block..]);
            if is_new {
                // Fade from the old filter to the new one.
                self.run(channel, true);
                let new = self.time[block..].iter().enumerate();
                for (output, (index, new)) in self.output[channel].iter_mut().zip(new) {
                    let amount = (index + 1) as f64 / block as f64;
                    *output += (new - *output) * amount;
                }
            }
        }
        if is_new {
            std::mem::swap(&mut self.filter, &mut self.next);
        }

        if let Some(mut oldest) = self.history.pop_front() {
            oldest.clone_from(&self.bands);
            self.history.push_back(oldest);
        }
        // Half of the impulse response lies before its middle. So the sound that
        // comes out once the next filter is done was here some blocks ago, and
        // needs the settings of that time.
        let bands = &self.history[self.sizes.blocks_to_design() - 1];
        if self.designer.steps_left.is_none() && *bands != self.filter.bands {
            self.designer.start(&mut self.next, bands);
        }
    }

    fn add_spectra(&mut self) {
        let Sizes { block, parts, .. } = self.sizes;
        let bins = self.sizes.bins();
        self.newest = (self.newest + 1) % parts;
        for (input, spectra) in self.input.iter_mut().zip(&mut self.spectra) {
            self.time.copy_from_slice(input);
            input.copy_within(block.., 0);
            let spectrum = &mut spectra[self.newest * bins..][..bins];
            // The lengths always fit.
            let _ = self
                .forward
                .process_with_scratch(&mut self.time, spectrum, &mut self.scratch);
        }
    }

    /// Works out one channel of the output with one of the filters. The result
    /// is the second half of `self.time`.
    fn run(&mut self, channel: usize, with_next: bool) {
        let filter = if with_next { &self.next } else { &self.filter };
        self.sum.fill(Complex::default());
        for (path, from) in filter.paths.leading_to(channel) {
            let response = filter.responses[path].chunks_exact(self.sizes.bins());
            // The newest block goes with the first part of the response.
            for (age, response) in response.enumerate() {
                let place = (self.newest + self.sizes.parts - age) % self.sizes.parts;
                let spectrum = self.spectra[from]
                    .chunks_exact(self.sizes.bins())
                    .nth(place)
                    .unwrap_or_default();
                for ((sum, x), h) in self.sum.iter_mut().zip(spectrum).zip(response) {
                    *sum += x * h;
                }
            }
        }
        // These are real by definition, but not after rounding.
        self.sum[0].im = 0.0;
        self.sum[self.sizes.block].im = 0.0;
        let _ =
            self.backward
                .process_with_scratch(&mut self.sum, &mut self.time, &mut self.scratch);
    }
}

/// Which ways the sound takes from the inputs to the outputs.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Paths {
    /// Both channels go through the same filter.
    Same,
    /// Each channel goes through its own.
    Separate,
    /// Bands on mid or side also send some of each channel to the other.
    Mixed,
}

/// The paths by number. `Same` has only the first, and `Separate` two.
const LEFT: usize = 0;
const RIGHT: usize = 1;
const RIGHT_TO_LEFT: usize = 2;
const LEFT_TO_RIGHT: usize = 3;

impl Paths {
    fn of(bands: &[MovedBand]) -> Self {
        let any = |wanted: &[Placement]| bands.iter().any(|band| wanted.contains(&band.settings.1));
        if any(&[Placement::Mid, Placement::Side]) {
            Self::Mixed
        } else if any(&[Placement::Left, Placement::Right]) {
            Self::Separate
        } else {
            Self::Same
        }
    }

    fn count(self) -> usize {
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

/// An impulse response for each path, ready to use.
struct Filter {
    /// What it was made for.
    bands: Vec<MovedBand>,
    paths: Paths,
    /// The spectrum of each part of each response.
    responses: [Vec<Complex<f64>>; 4],
}

impl Filter {
    fn new(sizes: &Sizes, most_bands: usize) -> Self {
        let response = |_| vec![Complex::default(); sizes.parts * sizes.bins()];
        Self {
            bands: Vec::with_capacity(most_bands),
            paths: Paths::Same,
            responses: std::array::from_fn(response),
        }
    }
}

/// Works out a [`Filter`] in small steps.
struct Designer {
    sizes: Sizes,
    /// Cuts an impulse response into parts, so this has the size of two blocks.
    forward: Arc<dyn RealToComplex<f64>>,
    /// Makes a whole impulse response.
    backward: Arc<dyn ComplexToReal<f64>>,
    scratch: Vec<Complex<f64>>,
    /// See [`half_sine`], for every frequency.
    half_sines: Vec<f64>,
    /// Fades out both ends of the impulse response.
    window: Vec<f64>,
    /// The gain of each path at every frequency.
    gains: [Vec<f64>; 4],
    spectrum: Vec<Complex<f64>>,
    response: Vec<f64>,
    part: Vec<f64>,

    tasks_done: usize,
    tasks: usize,
    /// `None` while there is no filter to work on.
    steps_left: Option<usize>,
}

impl Designer {
    fn new(
        sizes: Sizes,
        planner: &mut RealFftPlanner<f64>,
        forward: Arc<dyn RealToComplex<f64>>,
    ) -> Self {
        let length = sizes.length();
        let backward = planner.plan_fft_inverse(length);
        let scratch = forward.get_scratch_len().max(backward.get_scratch_len());
        let bins = length / 2 + 1;
        let half_sines = (0..bins).map(|bin| half_sine(bin as f64 / length as f64));
        Self {
            sizes,
            forward,
            backward,
            scratch: vec![Complex::default(); scratch],
            half_sines: half_sines.collect(),
            window: (0..length)
                .map(|n| window(n as f64 / length as f64))
                .collect(),
            gains: std::array::from_fn(|_| vec![0.0; bins]),
            spectrum: vec![Complex::default(); bins],
            response: vec![0.0; length],
            part: vec![0.0; 2 * sizes.block],
            tasks_done: 0,
            tasks: 0,
            steps_left: None,
        }
    }

    fn start(&mut self, filter: &mut Filter, bands: &[MovedBand]) {
        filter.bands.clear();
        filter.bands.extend_from_slice(bands);
        filter.paths = Paths::of(bands);
        for path in 0..filter.paths.count() {
            let is_straight = path == LEFT || path == RIGHT;
            self.gains[path].fill(if is_straight { 1.0 } else { 0.0 });
        }
        self.tasks = bands.len() * self.chunks() + filter.paths.count() * self.tasks_per_path();
        self.tasks_done = 0;
        self.steps_left = Some(STEPS * self.sizes.blocks_to_design());
    }

    /// Does an equal share of the work, if there is any.
    fn step(&mut self, filter: &mut Filter) {
        let Some(steps) = self.steps_left.filter(|steps| *steps > 0) else {
            return;
        };
        for _ in 0..(self.tasks - self.tasks_done).div_ceil(steps) {
            self.task(filter);
        }
        self.steps_left = Some(steps - 1);
    }

    /// Returns whether the filter is done. The next call returns `false` again.
    fn take_done(&mut self) -> bool {
        self.steps_left.take_if(|steps| *steps == 0).is_some()
    }

    fn chunks(&self) -> usize {
        self.half_sines.len().div_ceil(CHUNK)
    }

    /// First the whole impulse response, then one part of it at a time.
    fn tasks_per_path(&self) -> usize {
        1 + self.sizes.parts
    }

    fn task(&mut self, filter: &mut Filter) {
        let number = self.tasks_done;
        self.tasks_done += 1;
        let for_bands = filter.bands.len() * self.chunks();
        if number < for_bands {
            let band = filter.bands[number / self.chunks()].now();
            self.add_band(band, filter.paths, number % self.chunks());
            return;
        }
        let number = number - for_bands;
        let path = number / self.tasks_per_path();
        match number % self.tasks_per_path() {
            0 => self.make_response(path),
            part => self.make_part(filter, path, part - 1),
        }
    }

    /// Lets the sound of all paths also go through this band, for one chunk of the
    /// frequencies.
    fn add_band(&mut self, (settings, placement): BandSettings, paths: Paths, chunk: usize) {
        let start = chunk * CHUNK;
        let cascade = settings.design(self.sizes.sample_rate);
        let mut gains = self.gains.each_mut().map(|gains| {
            let end = (start + CHUNK).min(gains.len());
            gains[start..end].iter_mut()
        });
        for half_sine in self.half_sines.iter().skip(start).take(CHUNK) {
            let gain = cascade.squared_gain(*half_sine).sqrt();
            let [
                Some(left),
                Some(right),
                Some(right_to_left),
                Some(left_to_right),
            ] = gains.each_mut().map(Iterator::next)
            else {
                return;
            };
            match placement {
                Placement::Stereo => {
                    *left *= gain;
                    if paths != Paths::Same {
                        *right *= gain;
                        *right_to_left *= gain;
                        *left_to_right *= gain;
                    }
                }
                Placement::Left => {
                    *left *= gain;
                    *right_to_left *= gain;
                }
                Placement::Right => {
                    *right *= gain;
                    *left_to_right *= gain;
                }
                Placement::Mid | Placement::Side => {
                    // A change of the mid or side is a change of each channel
                    // plus some of the other one.
                    let own = (gain + 1.0) / 2.0;
                    let other = if placement == Placement::Mid {
                        gain - own
                    } else {
                        own - gain
                    };
                    let mix = |to_left: &mut f64, to_right: &mut f64| {
                        (*to_left, *to_right) = (
                            own * *to_left + other * *to_right,
                            other * *to_left + own * *to_right,
                        );
                    };
                    mix(left, left_to_right);
                    mix(right_to_left, right);
                }
            }
        }
    }

    /// Turns the gains of a path into an impulse response.
    fn make_response(&mut self, path: usize) {
        let length = self.sizes.length();
        for (bin, gain) in self.spectrum.iter_mut().zip(&self.gains[path]) {
            // No imaginary part means no change of phase.
            *bin = Complex::new(gain / length as f64, 0.0);
        }
        // The lengths always fit.
        let _ = self.backward.process_with_scratch(
            &mut self.spectrum,
            &mut self.response,
            &mut self.scratch,
        );
        // The transform puts the middle at the start, and what comes before it at
        // the end.
        self.response.rotate_left(length / 2);
        for (sample, window) in self.response.iter_mut().zip(&self.window) {
            *sample *= window;
        }
    }

    /// Gets one part of the impulse response ready.
    fn make_part(&mut self, filter: &mut Filter, path: usize, part: usize) {
        let block = self.sizes.block;
        let bins = self.sizes.bins();
        // The transforms of the audio multiply everything by their length.
        let scale = 1.0 / (2 * block) as f64;
        let samples = &self.response[part * block..][..block];
        for (place, sample) in self.part.iter_mut().zip(samples) {
            *place = sample * scale;
        }
        self.part[block..].fill(0.0);
        let spectrum = &mut filter.responses[path][part * bins..][..bins];
        let _ = self
            .forward
            .process_with_scratch(&mut self.part, spectrum, &mut self.scratch);
    }
}

/// How much of the impulse response to keep at a point between 0 and 1.
///
/// The middle half stays as it is, and the ends fade out. A sudden end would add
/// ripples to the curve, but fading out more would flatten narrow bands.
fn window(at: f64) -> f64 {
    let from_middle = (2.0 * at - 1.0).abs();
    let faded = (2.0 * from_middle - 1.0).max(0.0);
    (faded * FRAC_PI_2).cos().powi(2)
}
