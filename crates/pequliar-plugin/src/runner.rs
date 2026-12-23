// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Keeps a band up to date with settings that change while it runs.

use pequliar_dsp::{Band, FilterSettings, Placement};

pub type BandSettings = (FilterSettings, Placement);

#[derive(Default)]
pub struct Runner {
    band: Band,
    /// What the band is running now, or `None` if it does nothing.
    applied: Option<BandSettings>,
}

impl Runner {
    /// Also forgets everything else.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        *self = Self::default();
        self.band.set_sample_rate(sample_rate);
    }

    pub fn applied(&self) -> Option<BandSettings> {
        self.applied
    }

    /// `None` makes the band do nothing.
    pub fn follow(&mut self, wanted: Option<BandSettings>, sample_rate: f64) {
        if wanted == self.applied {
            return;
        }
        let same_kind = matches!(
            (&wanted, &self.applied),
            (Some((new, _)), Some((old, _))) if new.shape == old.shape && new.slope == old.slope
        );
        let (cascade, placement) = wanted
            .map(|(filter, placement)| (filter.design(sample_rate), placement))
            .unwrap_or_default();
        self.band.set_filter(cascade, placement, same_kind);
        self.applied = wanted;
    }

    /// Like [`Self::follow`], but always fades. Settings that belong to another
    /// band can be far away from the current ones, however similar the filter.
    pub fn switch(&mut self, wanted: BandSettings, sample_rate: f64) {
        self.applied = None;
        self.follow(Some(wanted), sample_rate);
    }

    /// Whether [`Self::process`] would leave the sound unchanged.
    pub fn is_idle(&self) -> bool {
        self.band.is_idle()
    }

    #[inline]
    pub fn process(&mut self, frame: [f64; 2]) -> [f64; 2] {
        self.band.process(frame)
    }

    /// Forgets all past audio and finishes any fade.
    pub fn reset(&mut self) {
        self.band.reset();
    }
}
