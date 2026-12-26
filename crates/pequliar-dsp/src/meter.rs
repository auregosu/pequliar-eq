// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Measures how loud stereo audio is, in the ways that mixing engineers use.
//!
//! - RMS is the average power.
//! - VU imitates the needle of an analog meter, as in IEC 60268-17.
//! - LUFS follows ITU-R BS.1770 and EBU R 128. See `loudness.rs`.

use std::f64::consts::TAU;

use crate::loudness::{KWeighting, SILENCE_DB, loudness, power, power_to_db};

/// RMS and VU readings are renewed this many times per second.
const FAST_RATE: f64 = 100.0;
/// RMS looks at this many of those steps: 300 ms.
const RMS_STEPS: usize = 30;

/// LUFS readings are renewed this many times per second.
const SLOW_RATE: f64 = 10.0;
/// Momentary loudness looks at this many of those steps: 400 ms.
const MOMENTARY_STEPS: usize = 4;
/// Short-term loudness looks at this many: 3 s.
const SHORT_TERM_STEPS: usize = 30;

/// 0 VU is a sine whose peaks reach this level, in dBFS.
const VU_REFERENCE: f64 = -18.0;
/// These make the needle reach 99% of a new level after 300 ms and overshoot by about 1%,
/// as the standard asks.
const VU_SPEED: f64 = 13.5;
const VU_DAMPING: f64 = 0.813;

/// All in dB, or units of the same size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Readings {
    /// Left and right.
    pub rms: [f64; 2],
    /// Left and right.
    pub vu: [f64; 2],
    /// LUFS over the last 400 ms.
    pub momentary: f64,
    /// LUFS over the last 3 s.
    pub short_term: f64,
    /// LUFS since the start, without the quiet parts.
    pub integrated: f64,
}

impl Default for Readings {
    fn default() -> Self {
        Self {
            rms: [SILENCE_DB; 2],
            vu: [SILENCE_DB; 2],
            momentary: SILENCE_DB,
            short_term: SILENCE_DB,
            integrated: SILENCE_DB,
        }
    }
}

pub struct Meter {
    needles: [Needle; 2],
    needle_step: f64,
    weighting: KWeighting,
    fast: Steps<RMS_STEPS, 2>,
    slow: Steps<SHORT_TERM_STEPS, 1>,
    /// How many of the latest slow steps in a row may count as part of the mix.
    steps_that_count: usize,
    step_counts: bool,
    program: Program,
    readings: Readings,
}

impl Meter {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            needles: Default::default(),
            needle_step: 1.0 / sample_rate,
            weighting: KWeighting::new(sample_rate),
            fast: Steps::new(sample_rate / FAST_RATE),
            slow: Steps::new(sample_rate / SLOW_RATE),
            steps_that_count: 0,
            step_counts: true,
            program: Program::default(),
            readings: Readings::default(),
        }
    }

    pub fn readings(&self) -> &Readings {
        &self.readings
    }

    /// Starts the integrated loudness again from nothing.
    pub fn restart_integrated(&mut self) {
        self.program.clear();
        self.steps_that_count = 0;
        self.readings.integrated = SILENCE_DB;
    }

    /// Forgets all past audio, without allocating memory.
    pub fn reset(&mut self) {
        self.needles = Default::default();
        self.weighting.reset();
        self.fast.clear();
        self.slow.clear();
        self.readings = Readings::default();
        self.restart_integrated();
    }

    /// Measures some left and right samples. This never allocates.
    ///
    /// `counts` says whether the sound belongs to the mix. If not, it is left
    /// out of the integrated loudness.
    pub fn process(&mut self, frames: &[[f64; 2]], counts: bool) {
        for frames in frames.chunks(KWeighting::CHUNK) {
            let weighted = self.weighting.process(frames);
            for (frame, weighted) in frames.iter().zip(&weighted) {
                self.add(*frame, power(*weighted), counts);
            }
        }
    }

    /// `weighted` is the power of the sample after the [`KWeighting`].
    fn add(&mut self, frame: [f64; 2], weighted: f64, counts: bool) {
        self.step_counts &= counts;
        for (needle, sample) in self.needles.iter_mut().zip(frame) {
            needle.follow(sample.abs(), self.needle_step);
        }

        if self.fast.add(frame.map(|sample| sample * sample)) {
            self.readings.rms = self.fast.mean(RMS_STEPS).map(power_to_db);
            self.readings.vu = self.needles.each_ref().map(Needle::vu);
        }
        if self.slow.add([weighted]) {
            let [momentary] = self.slow.mean(MOMENTARY_STEPS);
            let [short_term] = self.slow.mean(SHORT_TERM_STEPS);
            self.readings.momentary = loudness(momentary);
            self.readings.short_term = loudness(short_term);

            self.steps_that_count = if self.step_counts {
                self.steps_that_count + 1
            } else {
                0
            };
            self.step_counts = true;
            if self.steps_that_count >= MOMENTARY_STEPS {
                self.program.add(momentary);
                self.readings.integrated = self.program.loudness();
            }
        }
    }
}

/// Averages over a sliding window that moves in steps.
struct Steps<const STEPS: usize, const VALUES: usize> {
    /// The average of each finished step.
    finished: [[f64; VALUES]; STEPS],
    next: usize,
    sum: [f64; VALUES],
    samples: u32,
    samples_per_step: u32,
}

impl<const STEPS: usize, const VALUES: usize> Steps<STEPS, VALUES> {
    fn new(samples_per_step: f64) -> Self {
        Self {
            finished: [[0.0; VALUES]; STEPS],
            next: 0,
            sum: [0.0; VALUES],
            samples: 0,
            samples_per_step: (samples_per_step.round() as u32).max(1),
        }
    }

    fn clear(&mut self) {
        self.finished = [[0.0; VALUES]; STEPS];
        self.sum = [0.0; VALUES];
        self.samples = 0;
    }

    /// Returns whether this finished a step.
    fn add(&mut self, values: [f64; VALUES]) -> bool {
        for (sum, value) in self.sum.iter_mut().zip(values) {
            *sum += value;
        }
        self.samples += 1;
        if self.samples < self.samples_per_step {
            return false;
        }
        let samples = f64::from(self.samples);
        self.finished[self.next] = self.sum.map(|sum| sum / samples);
        self.next = (self.next + 1) % STEPS;
        self.sum = [0.0; VALUES];
        self.samples = 0;
        true
    }

    /// The average of the latest `count` steps.
    fn mean(&self, count: usize) -> [f64; VALUES] {
        let mut mean = [0.0; VALUES];
        for back in 1..=count {
            let step = self.finished[(self.next + STEPS - back) % STEPS];
            for (mean, value) in mean.iter_mut().zip(step) {
                *mean += value / count as f64;
            }
        }
        mean
    }
}

/// Moves like the needle of a VU meter: a weight on a spring, or in other words, a damped
/// harmonic oscillator.
#[derive(Default)]
struct Needle {
    position: f64,
    speed: f64,
}

impl Needle {
    fn follow(&mut self, target: f64, seconds: f64) {
        let pull = VU_SPEED * VU_SPEED * (target - self.position);
        let friction = 2.0 * VU_DAMPING * VU_SPEED * self.speed;
        self.speed += (pull - friction) * seconds;
        self.position += self.speed * seconds;
        // Numbers this small would only make the processor slow.
        if self.position.abs() < 1e-30 && self.speed.abs() < 1e-30 {
            *self = Self::default();
        }
    }

    fn vu(&self) -> f64 {
        // The average height of a sine is this much lower than its peak.
        let peak = self.position.max(0.0) * TAU / 4.0;
        power_to_db(peak * peak / 10f64.powf(VU_REFERENCE / 10.0))
    }
}

/// Everything heard so far, sorted by loudness.
///
/// The integrated loudness leaves out whatever is much quieter than the rest,
/// and what "the rest" is only becomes clear later. Counting how often each
/// loudness occurs, in a histogram, takes the same memory for a second as for a day.
/// libebur128 offers this too, as `EBUR128_MODE_HISTOGRAM`.
struct Program {
    levels: Box<[Level]>,
}

#[derive(Clone, Default)]
struct Level {
    count: u32,
    power: f64,
}

impl Program {
    /// Anything quieter than this never counts, in LUFS.
    const QUIETEST: f64 = -70.0;
    const LOUDEST: f64 = 10.0;
    const LEVELS_PER_DB: f64 = 10.0;
    /// Neither does what is this much quieter than the average, in LU.
    const GATE: f64 = -10.0;

    fn add(&mut self, power: f64) {
        let loudness = loudness(power);
        if loudness >= Self::QUIETEST {
            let level = &mut self.levels[Self::position(loudness)];
            level.count = level.count.saturating_add(1);
            level.power += power;
        }
    }

    fn position(loudness: f64) -> usize {
        let last = (Self::LOUDEST - Self::QUIETEST) * Self::LEVELS_PER_DB - 1.0;
        ((loudness - Self::QUIETEST) * Self::LEVELS_PER_DB).clamp(0.0, last) as usize
    }

    fn loudness(&self) -> f64 {
        let average = |levels: &[Level]| {
            let count: f64 = levels.iter().map(|level| f64::from(level.count)).sum();
            let power: f64 = levels.iter().map(|level| level.power).sum();
            loudness(if count > 0.0 { power / count } else { 0.0 })
        };
        let gate = average(&self.levels) + Self::GATE;
        average(&self.levels[Self::position(gate)..])
    }

    fn clear(&mut self) {
        self.levels.fill(Level::default());
    }
}

impl Default for Program {
    fn default() -> Self {
        let count = (Self::LOUDEST - Self::QUIETEST) * Self::LEVELS_PER_DB;
        Self {
            levels: vec![Level::default(); count as usize].into(),
        }
    }
}
