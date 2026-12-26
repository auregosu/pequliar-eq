// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Measures what dynamic bands do to the loudness, beyond what their curves explain.

use arrayvec::ArrayVec;

use super::{Count, prediction::QUIETEST, ratio_db};
use crate::{
    MAX_BANDS,
    dynamics::DynamicsSettings,
    loudness::{KWeighting, loudness, power},
    state::BandState,
};

/// After a change of the dynamics, what was measured before counts only as much as this many
/// new measurements.
const KEPT_MEASUREMENTS: u32 = 4;

/// The first measurements of a new version may still contain the change to it.
const FIRST_IMPRESSIONS: u32 = 3;

/// What was measured for one version of the EQ.
#[derive(Clone, Default)]
pub(super) struct Correction {
    /// The dynamics of all dynamic bands, each with the scale of its band.
    dynamics: ArrayVec<(DynamicsSettings, f64), MAX_BANDS>,
    /// The average power after the bands.
    measured: f64,
    /// What that would be without the dynamics.
    expected: f64,
    count: Count,
    /// How many of the next measurements are only a first impression.
    first_impressions: u32,
}

impl Correction {
    /// A guess for a version that was never measured. At first, both versions are the same.
    pub fn for_new_version(&self) -> Self {
        Self {
            first_impressions: FIRST_IMPRESSIONS,
            ..self.clone()
        }
    }

    /// Whether to measure as soon as possible, because this isn't much more than a guess.
    pub fn is_urgent(&self) -> bool {
        self.is_needed() && self.first_impressions > 0
    }

    pub fn is_unknown(&self) -> bool {
        self.count.0 == 0
    }

    /// Without dynamics, there is nothing to correct.
    pub fn is_needed(&self) -> bool {
        !self.dynamics.is_empty()
    }

    /// How much louder the dynamics make the sound, in dB.
    pub fn db(&self) -> f64 {
        ratio_db(self.measured, self.expected)
    }

    pub fn set_bands(&mut self, bands: &[BandState]) {
        let dynamics: ArrayVec<_, MAX_BANDS> = bands
            .iter()
            .filter_map(|band| Some((band.dynamics?, band.settings.filter.scale)))
            .collect();
        if dynamics == self.dynamics {
            return;
        }
        if dynamics.is_empty() {
            *self = Self::default();
        } else {
            // What was measured before says little about the new dynamics.
            self.count.0 = self.count.0.min(KEPT_MEASUREMENTS);
            self.dynamics = dynamics;
        }
    }

    /// Adds a measurement to the average. `curves_db` is what the curves explain, and `most`
    /// says how many measurements count.
    pub fn add(&mut self, [before, after]: [f64; 2], curves_db: f64, most: u32) {
        if self.first_impressions > 0 {
            // This one replaces everything before it.
            self.first_impressions -= 1;
            self.count = Count::default();
        }
        let weight = self.count.next(most);
        let expected = before * 10f64.powf(curves_db / 10.0);
        self.expected += (expected - self.expected) * weight;
        self.measured += (after - self.measured) * weight;
    }
}

/// Adds up the power of the sound before and after the bands.
pub(super) struct LoudnessChange {
    weighting: [KWeighting; 2],
    sums: [f64; 2],
    samples: usize,
}

impl LoudnessChange {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            weighting: std::array::from_fn(|_| KWeighting::new(sample_rate)),
            sums: [0.0; 2],
            samples: 0,
        }
    }

    pub fn add(&mut self, before: &[[f64; 2]], after: &[[f64; 2]]) {
        let sums = self.weighting.iter_mut().zip(&mut self.sums);
        for ((weighting, sum), frames) in sums.zip([before, after]) {
            for frames in frames.chunks(KWeighting::CHUNK) {
                *sum += weighting
                    .process(frames)
                    .into_iter()
                    .map(power)
                    .sum::<f64>();
            }
        }
        self.samples += before.len();
    }

    /// Starts over, and returns both sums. `None` if there was only a pause.
    pub fn take(&mut self) -> Option<[f64; 2]> {
        let (sums, samples) = (self.sums, self.samples);
        self.restart();
        (samples > 0 && loudness(sums[0] / samples as f64) >= QUIETEST).then_some(sums)
    }

    pub fn restart(&mut self) {
        self.sums = [0.0; 2];
        self.samples = 0;
    }
}
