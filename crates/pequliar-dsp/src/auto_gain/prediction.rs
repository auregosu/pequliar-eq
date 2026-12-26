// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Works out what the curves of the bands do to the loudness of the sound.

use std::{f32::consts::TAU, ops::Range, sync::Arc};

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};

use super::{Count, ratio_db};
use crate::{
    MAX_BANDS,
    band::{BandSettings, Placement},
    filter::phi1,
    loudness::{k_weighting, loudness},
    state::BandState,
};

/// Pauses don't count, so the gain stays the same in them. In LUFS.
pub(super) const QUIETEST: f64 = -70.0;
/// How much of the past counts, in seconds. With less, the gain would move along with the
/// music. With more, it would take long to get used to a new part.
const MEMORY: f64 = 5.0;
/// Neighboring frequencies are added up in groups that are this wide, in octaves.
const GROUP_WIDTH: f64 = 1.0 / 24.0;

/// Finds the average spectrum with Welch's method: it transforms pieces of the sound that
/// overlap by half, and averages the power of each frequency.
pub(super) struct Prediction {
    sample_rate: f64,
    fft: Arc<dyn RealToComplex<f32>>,
    /// Fades both ends of a piece out before the transform.
    window: Vec<f32>,
    /// The latest sound of both channels, as a ring.
    recent: [Vec<f32>; 2],
    /// The place of the oldest sample in `recent`.
    oldest: usize,
    samples: Vec<f32>,
    scratch: Vec<Complex<f32>>,
    spectra: [Vec<Complex<f32>>; 2],
    groups: Vec<Group>,
    curves: Vec<Curve>,
    /// How many pieces have been analyzed.
    count: Count,
    /// What the curves do to the loudness, in dB. `None` if that has to be worked out again.
    change_db: Option<f64>,
}

/// Frequencies next to each other.
struct Group {
    bins: Range<usize>,
    /// See [`phi1`].
    phi1: f64,
    /// How well ears hear these frequencies.
    weight: f64,
    now: Power,
    average: Power,
}

/// What a band does at the frequency of each group.
struct Curve {
    settings: Option<BandSettings>,
    gains: Vec<f64>,
}

impl Prediction {
    /// This allocates memory, but nothing else does.
    pub fn new(sample_rate: f64) -> Self {
        // This tells low notes 6 Hz apart.
        let length = if sample_rate < 80_000.0 {
            8_192
        } else {
            16_384
        };
        let fft = RealFftPlanner::new().plan_fft_forward(length);
        let hann = |n| 0.5 - 0.5 * (TAU * n as f32 / length as f32).cos();
        let groups = groups(length, sample_rate);
        let curve = || Curve {
            settings: None,
            gains: vec![1.0; groups.len()],
        };
        Self {
            sample_rate,
            window: (0..length).map(hann).collect(),
            recent: [vec![0.0; length], vec![0.0; length]],
            oldest: 0,
            samples: fft.make_input_vec(),
            scratch: fft.make_scratch_vec(),
            spectra: [fft.make_output_vec(), fft.make_output_vec()],
            curves: std::iter::repeat_with(curve).take(MAX_BANDS).collect(),
            groups,
            count: Count::default(),
            change_db: None,
            fft,
        }
    }

    /// How many samples to record between two calls of [`Self::analyze`].
    pub fn interval(&self) -> usize {
        self.window.len() / 2
    }

    /// How many calls of [`Self::analyze`] count for the average.
    pub fn memory(&self) -> u32 {
        (MEMORY * self.sample_rate / self.interval() as f64) as u32
    }

    pub fn set_bands(&mut self, bands: &[BandState]) {
        let settings = bands.iter().map(|band| Some(band.settings));
        let settings = settings.chain(std::iter::repeat(None));
        for (curve, settings) in self.curves.iter_mut().zip(settings) {
            if curve.settings == settings {
                continue;
            }
            let [old, new] = [curve.settings, settings].map(|band| band.map(|band| band.filter));
            if let Some(filter) = new
                && new != old
            {
                let cascade = filter.design(self.sample_rate);
                for (gain, group) in curve.gains.iter_mut().zip(&self.groups) {
                    *gain = cascade.squared_gain(group.phi1).sqrt();
                }
            }
            curve.settings = settings;
            self.change_db = None;
        }
    }

    /// Remembers some samples from before the bands.
    pub fn record(&mut self, frames: &[[f64; 2]]) {
        // The end of the ring can lie in the middle of them.
        let space = self.window.len() - self.oldest;
        let (first, rest) = frames.split_at(frames.len().min(space));
        for frames in [first, rest] {
            for (channel, recent) in self.recent.iter_mut().enumerate() {
                for (recent, frame) in recent[self.oldest..].iter_mut().zip(frames) {
                    *recent = frame[channel] as f32;
                }
            }
            self.oldest = (self.oldest + frames.len()) % self.window.len();
        }
    }

    /// Adds the latest sound to the average spectrum.
    pub fn analyze(&mut self) {
        for (recent, spectrum) in self.recent.iter().zip(&mut self.spectra) {
            // Puts them in the right order, with the oldest first.
            let (new, old) = recent.split_at(self.oldest);
            self.samples[..old.len()].copy_from_slice(old);
            self.samples[old.len()..].copy_from_slice(new);
            for (sample, window) in self.samples.iter_mut().zip(&self.window) {
                *sample *= window;
            }
            // The lengths always fit.
            let _ = self
                .fft
                .process_with_scratch(&mut self.samples, spectrum, &mut self.scratch);
        }
        let [left, right] = &self.spectra;
        let mut heard = 0.0;
        for group in &mut self.groups {
            let bins = group.bins.clone();
            group.now = Power::default();
            for (left, right) in left[bins.clone()].iter().zip(&right[bins]) {
                group.now.left += f64::from(left.norm_sqr());
                group.now.right += f64::from(right.norm_sqr());
                group.now.common += f64::from((left * right.conj()).re);
            }
            heard += group.weight * group.now.total();
        }
        // The window leaves 3/8 of the power, and half of that is in the mirror image.
        let length = self.window.len() as f64;
        let heard = heard * 2.0 / (length * length * 0.375);
        if loudness(heard) >= QUIETEST {
            let weight = self.count.next(self.memory());
            for group in &mut self.groups {
                group.average.move_towards(group.now, weight);
            }
            self.change_db = None;
        }
    }

    /// What the curves do to the loudness of the sound, in dB.
    pub fn change_db(&mut self) -> f64 {
        *self
            .change_db
            .get_or_insert_with(|| change_db(&self.groups, &self.curves))
    }
}

fn change_db(groups: &[Group], curves: &[Curve]) -> f64 {
    let (mut before, mut after) = (0.0, 0.0);
    for (index, group) in groups.iter().enumerate() {
        let mut power = group.average;
        before += group.weight * power.total();
        for curve in curves {
            if let Some(settings) = curve.settings {
                power = power.after(curve.gains[index], settings.placement);
            }
        }
        after += group.weight * power.total();
    }
    ratio_db(after, before)
}

/// Splits the spectrum into groups. Until there is a sound, they are equally strong in
/// every octave (pink noise), like a typical mix.
fn groups(length: usize, sample_rate: f64) -> Vec<Group> {
    let last = length / 2;
    let weighting = k_weighting(sample_rate);
    let mut groups = Vec::new();
    let mut start = 1;
    while start < last {
        let end = (start as f64 * GROUP_WIDTH.exp2()) as usize;
        let end = end.clamp(start + 1, last);
        let middle = (start + end - 1) as f64 / 2.0;
        let phi1 = phi1(std::f64::consts::TAU * middle / length as f64);
        let octaves = (end as f64 / start as f64).log2();
        groups.push(Group {
            bins: start..end,
            phi1,
            weight: weighting.squared_gain(phi1),
            now: Power::default(),
            average: Power {
                left: octaves,
                right: octaves,
                common: octaves / 2.0,
            },
        });
        start = end;
    }
    groups
}

/// How strong a stereo sound is.
#[derive(Debug, Clone, Copy, Default)]
struct Power {
    left: f64,
    right: f64,
    /// What both channels have in common (their correlation). This tells mid from side: it
    /// is as large as `left` and `right` if they are equal, and negative if one of them is
    /// upside down.
    common: f64,
}

impl Power {
    fn total(&self) -> f64 {
        self.left + self.right
    }

    /// The power after a band that has this gain, as a multiplier.
    fn after(self, gain: f64, placement: Placement) -> Self {
        let Self {
            left,
            right,
            common,
        } = self;
        // Every output channel is a sum of both input channels. See `Placement::matrix`.
        let [[a, b], [c, d]] = placement.matrix(gain);
        Self {
            left: a * a * left + 2.0 * a * b * common + b * b * right,
            right: c * c * left + 2.0 * c * d * common + d * d * right,
            common: a * c * left + (a * d + b * c) * common + b * d * right,
        }
    }

    fn move_towards(&mut self, other: Self, weight: f64) {
        self.left += (other.left - self.left) * weight;
        self.right += (other.right - self.right) * weight;
        self.common += (other.common - self.common) * weight;
    }
}
