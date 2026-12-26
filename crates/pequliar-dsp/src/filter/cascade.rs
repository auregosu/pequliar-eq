// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Biquads that run one after another.

use std::f64::consts::TAU;

use arrayvec::ArrayVec;

use super::{
    MAX_SECTIONS,
    biquad::{Coefficients, phi1},
};

/// A whole filter. Without any sections, it leaves the sound unchanged.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cascade {
    sections: ArrayVec<Coefficients, MAX_SECTIONS>,
}

impl FromIterator<Coefficients> for Cascade {
    fn from_iter<T: IntoIterator<Item = Coefficients>>(sections: T) -> Self {
        Self {
            sections: sections.into_iter().collect(),
        }
    }
}

impl Cascade {
    pub fn sections(&self) -> &[Coefficients] {
        &self.sections
    }

    /// The gain at `frequency`, in dB.
    pub fn gain_db_at(&self, sample_rate: f64, frequency: f64) -> f64 {
        let squared_gain = self.squared_gain(phi1(TAU * frequency / sample_rate));
        10.0 * squared_gain.max(1e-30).log10()
    }

    /// How far this turns the phase at `frequency`, in degrees. It goes on past 360 or -360
    /// if there is more than one full turn. Where a notch or a cut leaves nothing of the
    /// sound, it jumps by half a turn.
    pub fn phase_at(&self, sample_rate: f64, frequency: f64) -> f64 {
        let phase = |section: &Coefficients| section.phase_at(sample_rate, frequency);
        self.sections.iter().map(phase).sum::<f64>().to_degrees()
    }

    /// The square of the gain at the frequency with this [`phi1`].
    #[inline]
    pub(crate) fn squared_gain(&self, phi1: f64) -> f64 {
        // Dividing is slow, so do it only once.
        let (above, below) = self
            .sections
            .iter()
            .map(|section| section.squared_gain(phi1))
            .fold((1.0, 1.0), |all, one| (all.0 * one.0, all.1 * one.1));
        above / below
    }

    /// Changes the overall level so that the gain at `frequency`, in radians per sample, is
    /// 0 dB.
    pub(super) fn level_at(&mut self, frequency: f64) {
        let gain = self.squared_gain(phi1(frequency)).sqrt();
        if let Some(first) = self.sections.first_mut() {
            *first = first.scaled(1.0 / gain);
        }
    }
}
