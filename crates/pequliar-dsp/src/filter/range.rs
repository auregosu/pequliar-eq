// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The part of the spectrum that a filter changes, or that something listens to.

use super::{FilterSettings, Shape, Slope};

/// The part of the spectrum between two frequencies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrequencyRange {
    /// In Hz. Zero if the range has no lower end.
    pub low: f64,
    /// In Hz. Infinite if the range has no upper end.
    pub high: f64,
}

impl FrequencyRange {
    pub const FULL: Self = Self {
        low: 0.0,
        high: f64::INFINITY,
    };

    /// Beyond these, an end lets everything through that anyone can hear.
    const LOWEST: f64 = 10.0;
    const HIGHEST: f64 = 20_000.0;

    /// A range with `center` in the middle, `octaves` wide.
    pub fn around(center: f64, octaves: f64) -> Self {
        let ratio = (octaves / 2.0).exp2();
        Self {
            low: center / ratio,
            high: center * ratio,
        }
    }

    /// Moves both ends away from `center`, to `times` the distance in octaves.
    pub fn stretched(&self, center: f64, times: f64) -> Self {
        let stretch = |end: f64| center * (end / center).powf(times);
        Self {
            low: stretch(self.low),
            high: stretch(self.high),
        }
    }

    /// The frequency in the middle of what can be heard of this range.
    pub(crate) fn center(&self) -> f64 {
        (self.low.max(20.0) * self.high.min(20_000.0)).sqrt()
    }

    /// The filter that lets only this range through, or `None` if that is everything.
    pub fn filter(&self, sample_rate: f64, slope: Slope) -> Option<FilterSettings> {
        let has_low_end = self.low > Self::LOWEST;
        let has_high_end = self.high < Self::HIGHEST.min(sample_rate * 0.45);
        let center = (self.low * self.high).sqrt();
        // These make the filter 3 dB down at each end of the range.
        let (shape, frequency, q) = match (has_low_end, has_high_end) {
            (true, true) => (Shape::BandPass, center, center / (self.high - self.low)),
            (true, false) => (Shape::LowCut, self.low, 1.0),
            (false, true) => (Shape::HighCut, self.high, 1.0),
            (false, false) => return None,
        };
        Some(FilterSettings {
            shape,
            slope,
            frequency,
            gain_db: 0.0,
            q,
            scale: 1.0,
        })
    }
}

impl FilterSettings {
    /// The frequencies that this filter mainly changes.
    ///
    /// A bell reaches half its gain at both ends, and a notch or a band pass is
    /// 3 dB down there. A shelf or a cut changes everything on one side, and a
    /// lower Q lets it reach further past its corner.
    pub fn range(&self) -> FrequencyRange {
        let half = 0.5 / self.q;
        let ratio = half + (half * half + 1.0).sqrt();
        let low = self.frequency / ratio;
        let high = self.frequency * ratio;
        let (low, high) = match self.shape {
            Shape::Bell | Shape::Notch | Shape::BandPass | Shape::AllPass => (low, high),
            Shape::LowShelf | Shape::LowCut => (0.0, high),
            Shape::HighShelf | Shape::HighCut => (low, f64::INFINITY),
            Shape::TiltShelf | Shape::FlatTilt => (0.0, f64::INFINITY),
        };
        FrequencyRange { low, high }
    }
}
